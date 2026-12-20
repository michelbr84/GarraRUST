//! Sessao de pareamento do Telegram na casca (#2087, S04-u).
//!
//! # Por que existe
//!
//! O contrato tem as pecas soltas: [`pedido_atualizacoes`] +
//! [`ler_atualizacoes`] leem o lote, [`pulsar_lote`] aplica o lote **e** grava
//! o documento, e [`guia_da_associacao`] traduz para a tela. Sem uma sessao que
//! amarre as tres, a casca teria de guardar associacao, token e cursor em
//! campos soltos e refazer a cada botao o que ja e decidido no contrato — e
//! foi assim que o fluxo ficou sem chamador de producao ate aqui.
//!
//! # Regras
//!
//! * O token mora **so em memoria**, dentro da sessao, e nunca sai em `Debug`.
//! * A consulta usa espera `0`: quem pulsa e a tela (botao/intervalo), nao o
//!   long polling; segurar a conexao por 50 s travaria o comando do Tauri.
//! * Falha de leitura **nao** anda o cursor nem grava nada: o proximo pulso
//!   repete o mesmo `offset` e o `/start` do dono ainda pode chegar.
//! * Codigo expirado ou gasto e terminal: a vista vem `encerrada` com motivo
//!   estavel e a tela gera outro codigo, nunca reabre o link.
//! * Fim da sessao (associou, cancelou ou o codigo morreu) **libera o token**:
//!   ele e transitorio, vive so enquanto ha `/start` a esperar. Sessao
//!   encerrada nao consulta o Telegram nem regrava documento.

use std::path::Path;

use super::canais::{
    Bot, ErroAssociacao, ErroAtualizacoes, ErroLeituraAtualizacoes, ErroToken, ResultadoDaPulsacao,
    TransporteTelegram, ler_atualizacoes, pedido_atualizacoes, validar_token_bot,
};
use super::canais_associacao::{Persistencia, pulsar_lote};
use super::canais_vista::{GuiaDaAssociacao, guia_da_associacao};

/// Espera pedida ao Telegram nesta sessao: zero, porque quem controla o ritmo
/// e a tela. O contrato aceita ate [`ESPERA_MAX_S`]; aqui nunca se segura a
/// conexao.
pub const ESPERA_DA_SESSAO_S: u32 = 0;

/// Por que a sessao nao pode comecar.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ErroDeSessao {
    /// Token do bot fora do formato antes de qualquer chamada.
    #[error(transparent)]
    Token(#[from] ErroToken),
    /// Codigo de associacao fora do formato aceito pelo contrato.
    #[error(transparent)]
    Codigo(#[from] ErroAssociacao),
}

/// Uma passada de `getUpdates` e o que a tela mostra depois dela.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PassoDaSessao {
    /// Vista pronta para a webview (link/prazo/motivo).
    pub guia: GuiaDaAssociacao,
    /// Se o documento da associacao foi gravado nesta passada.
    pub persistencia: Persistencia,
    /// Falha de **leitura** do lote (codigo estavel), sem tocar no cursor.
    /// `None` quando o lote foi lido e aplicado.
    pub falha_de_leitura: Option<&'static str>,
}

/// Codigo estavel da falha de leitura do lote, para a tela escolher a
/// mensagem no idioma do assistente. Nunca carrega corpo do Telegram nem URL.
pub fn codigo_de_falha_de_leitura(erro: &ErroLeituraAtualizacoes) -> &'static str {
    match erro {
        ErroLeituraAtualizacoes::Rede(_) => "rede",
        ErroLeituraAtualizacoes::Lote(inner) => codigo_de_falha_do_lote(inner),
    }
}

fn codigo_de_falha_do_lote(erro: &ErroAtualizacoes) -> &'static str {
    match erro {
        ErroAtualizacoes::Status => "status",
        ErroAtualizacoes::Formato => "formato",
        ErroAtualizacoes::Recusa => "recusado",
    }
}

/// Codigo estavel da persistencia nesta passada, para a tela decidir o aviso
/// sem comparar texto de `Debug`.
pub fn codigo_de_persistencia(persistencia: &Persistencia) -> &'static str {
    match persistencia {
        Persistencia::NaoAplicavel => "nao_aplicavel",
        Persistencia::Gravada => "gravada",
        Persistencia::Falhou(_) => "falhou",
    }
}

/// Sessao viva de pareamento: associacao em espera, token e cursor do lote.
///
/// O token e o codigo sao credenciais: `Debug` e escrito a mao e nenhum dos
/// dois sai em log.
pub struct SessaoDePareamento {
    associacao: super::canais::Associacao,
    token: String,
    offset: i64,
    encerrada: bool,
    /// Motivo terminal da espera (`expirado`, `esgotado`, `cancelado`). O
    /// token sai da memoria quando a sessao encerra, mas a tela ainda precisa
    /// dizer **por que** acabou — reconstruir isso do relogio trocaria um
    /// cancelamento por "expirado" minutos depois.
    motivo_do_fim: Option<ErroAssociacao>,
}

impl std::fmt::Debug for SessaoDePareamento {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SessaoDePareamento")
            .field("associacao", &self.associacao)
            .field("token", &"<redigido>")
            .field("offset", &self.offset)
            .finish()
    }
}

impl SessaoDePareamento {
    /// Abre a espera pelo `/start` do codigo dado. O codigo vem da casca
    /// (aleatorio); o contrato valida formato e prazo.
    pub fn iniciar(token: &str, bot: Bot, codigo: &str, agora: u64) -> Result<Self, ErroDeSessao> {
        let token = token.trim().to_owned();
        validar_token_bot(&token)?;
        Ok(Self {
            associacao: super::canais::Associacao::aguardar(bot, codigo, agora)?,
            token,
            offset: 0,
            encerrada: false,
            motivo_do_fim: None,
        })
    }

    /// Se a sessao foi encerrada (associou, cancelou ou o codigo morreu).
    pub fn encerrada(&self) -> bool {
        self.encerrada
    }

    /// Se o token do bot ainda vive em memoria. Verdadeiro so enquanto ha
    /// `/start` a esperar: o token e transitorio e nao sobrevive ao fim.
    pub fn tem_token(&self) -> bool {
        !self.token.is_empty()
    }

    /// Encerra a sessao e libera o token da memoria. O documento ja gravado
    /// permanece — encerrar nao revoga a associacao do dono.
    ///
    /// Chamar duas vezes nao muda nada.
    pub fn encerrar(&mut self) {
        self.token.clear();
        self.encerrada = true;
    }

    /// Cancela a espera a pedido da pessoa: encerra e guarda o motivo para a
    /// vista seguinte. Encerrar nao revoga o dono ja gravado.
    pub fn cancelar(&mut self) {
        self.motivo_do_fim = Some(ErroAssociacao::Cancelado);
        self.encerrar();
    }

    /// A vista de agora, sem consultar o Telegram.
    pub fn guia(&self, agora: u64) -> GuiaDaAssociacao {
        // Fim com motivo conhecido (cancelado, expirado, esgotado) continua
        // terminal mesmo com o token ja liberado: a tela repinta pelo motivo,
        // nunca reabre o link de um codigo morto.
        if let Some(motivo) = self.motivo_do_fim {
            return super::canais_vista::GuiaDaAssociacao::encerrada(motivo);
        }
        guia_da_associacao(&self.associacao, ResultadoDaPulsacao::Aguardando, agora)
    }

    /// Cursor que o proximo `getUpdates` pede.
    pub fn proximo_offset(&self) -> i64 {
        self.offset
    }

    /// Se o codigo morreu (prazo ou tentativas) ou ja tem dono: pulsar de novo
    /// nao muda nada. A tela usa isto para parar o intervalo.
    pub fn terminada(&self, agora: u64) -> bool {
        self.encerrada || self.associacao.dono().is_some() || agora >= self.associacao.expira_em()
    }

    /// Uma passada: le o lote, aplica, grava quando associa e devolve a vista.
    ///
    /// Idempotente como o contrato: repetir antes do cursor andar regrava o
    /// mesmo documento, sem trocar dono. Falha de leitura nao anda o cursor.
    pub fn pulsar<T: TransporteTelegram>(
        &mut self,
        transporte: &T,
        config_dir: &Path,
        agora: u64,
    ) -> PassoDaSessao {
        // Sessao encerrada (ou token ja liberado) nao fala com o Telegram: o
        // token e transitorio e deixa de existir junto com a espera. O codigo
        // e estavel para a tela parar o intervalo sem reabrir a sessao.
        if self.encerrada || self.token.is_empty() {
            self.encerrada = true;
            return PassoDaSessao {
                guia: self.guia(agora),
                persistencia: Persistencia::NaoAplicavel,
                falha_de_leitura: Some("encerrada"),
            };
        }
        let pedido = match pedido_atualizacoes(&self.token, self.offset, ESPERA_DA_SESSAO_S) {
            Ok(pedido) => pedido,
            // Token validado no inicio; se o formato mudar, nao ha lote a
            // pedir e a tela recebe a mesma falha estavel de token recusado.
            Err(_) => {
                return PassoDaSessao {
                    guia: self.guia(agora),
                    persistencia: Persistencia::NaoAplicavel,
                    falha_de_leitura: Some("status"),
                };
            }
        };
        let lote =
            match ler_atualizacoes(&pedido, self.associacao.bot().usuario.as_str(), transporte) {
                Ok(lote) => lote,
                Err(erro) => {
                    return PassoDaSessao {
                        guia: self.guia(agora),
                        persistencia: Persistencia::NaoAplicavel,
                        falha_de_leitura: Some(codigo_de_falha_de_leitura(&erro)),
                    };
                }
            };
        let pulso = pulsar_lote(config_dir, &mut self.associacao, &lote, self.offset, agora);
        self.offset = pulso.proximo_offset;
        let mut codigo_morreu = false;
        if let ResultadoDaPulsacao::Encerrada(motivo) = pulso.passo.resultado {
            // Guarda o motivo antes de liberar o token: a proxima vista (e a
            // tela) ainda precisa dele para explicar por que a espera acabou.
            self.motivo_do_fim = Some(motivo);
            codigo_morreu = true;
        }
        let guia = guia_da_associacao(&self.associacao, pulso.passo.resultado, agora);
        // Achou dono ou o codigo morreu (prazo ou tentativas): a espera acabou.
        // O token do bot deixa de ser necessario e sai da memoria nesta
        // passada, nao no fim do processo.
        if codigo_morreu || self.terminada(agora) {
            self.encerrar();
        }
        PassoDaSessao {
            guia,
            persistencia: pulso.passo.persistencia,
            falha_de_leitura: None,
        }
    }
}
