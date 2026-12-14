//! Evidencia do teste de conversa persistida em disco (#2092, S09).
//!
//! # Por que existe
//!
//! O aceite do teste de conversa ([`super::conversa`]) precisa de uma prova
//! **observada pelo canal**: a mensagem entrou, o modelo respondeu e a resposta
//! voltou ao chat certo, ecoando o identificador do teste. Enquanto essa prova
//! chegava como argumento do comando, a webview podia montar
//! `Desfecho::Entregue` com o eco que quisesse e o aceite virava ficcao — o
//! Setup concluia uma conversa que nunca aconteceu.
//!
//! O arquivo que fica aqui e escrito por quem viu a conversa (o canal), e a
//! casca **le**, nunca recebe da tela. Mesmo padrao do vinculo (#2092): o fato
//! e persistido na origem e o julgamento le o fato.
//!
//! # Forma
//!
//! Puro quanto ao conteudo (valida antes de qualquer escrita, como
//! [`super::escolhas`]) e com o mesmo I/O atomico do checkpoint. O documento
//! nao tem onde guardar segredo nem conversa: so identificadores opacos,
//! metadados e o desfecho, e a leitura recusa campo desconhecido — um texto
//! colado a mao no arquivo nao passa por evidencia.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::conversa::{self, Desfecho, EvidenciaConversa};
use super::escolhas::{Backend, Canal};

/// Nome do arquivo da evidencia dentro do diretorio de configuracao do app.
pub const ARQUIVO_EVIDENCIA: &str = "setup-conversa-evidencia.json";

/// Versao do formato persistido da evidencia. Sobe quando o formato muda de
/// forma incompativel; a leitura recusa qualquer outra.
pub const VERSAO_EVIDENCIA: u32 = 1;

/// Tamanho maximo de um identificador de texto (chat, instalacao, revisao,
/// versao). Valores reais cabem com folga; o teto existe para documento
/// adulterado nao entrar em vigor com lixo.
pub const TEXTO_MAX_CHARS: usize = 128;

/// Recusa de conteudo de uma evidencia: nao depende do disco e e comparavel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ErroEvidencia {
    /// So Telegram e WhatsApp produzem evidencia de canal externo; `Nenhum` e
    /// `Ambos` nao.
    #[error("a evidencia do teste de conversa so vale para telegram ou whatsapp")]
    CanalInvalido,
    /// Documento de outra versao.
    #[error("evidencia do Setup na versao {encontrada}, esperada {VERSAO_EVIDENCIA}")]
    VersaoIncompativel {
        /// Versao lida.
        encontrada: u32,
    },
    /// Identificador do teste fora do formato (`garra-setup-` + hex).
    #[error("o identificador do teste nao tem o formato esperado")]
    IdInvalido,
    /// Um dos identificadores de texto vazio, so espacos, com controle ou
    /// acima do teto.
    #[error("o campo {campo} nao e um identificador valido")]
    TextoInvalido {
        /// Campo recusado.
        campo: &'static str,
    },
}

/// Falha ao gravar ou ler a evidencia no disco.
#[derive(Debug, thiserror::Error)]
pub enum ErroEvidenciaDisco {
    /// O conteudo nao passa na validacao; nada foi escrito.
    #[error("evidencia do Setup invalida: {0}")]
    Invalido(#[from] ErroEvidencia),
    /// Erro de sistema.
    #[error(transparent)]
    Io(#[from] std::io::Error),
    /// JSON ilegivel, de outra forma ou com campo desconhecido.
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

/// A evidencia observada pelo canal, como o Setup a persiste.
///
/// Os campos espelham [`EvidenciaConversa`] e ganham a versao do formato —
/// [`Self::para_conversa`] entrega o tipo que o aceite avalia.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct EvidenciaGravada {
    /// Versao do formato ([`VERSAO_EVIDENCIA`]).
    pub versao: u32,
    /// Identificador unico do teste.
    pub id_teste: String,
    /// Canal em que a mensagem foi enviada.
    pub canal: Canal,
    /// Chat/destino que recebeu a resposta (identificador opaco do canal).
    pub chat: String,
    /// Inteligencia escolhida quando o teste rodou.
    pub backend: Backend,
    /// Versao do programa que executou o teste.
    pub versao_programa: String,
    /// Identidade da instalacao.
    pub instalacao: String,
    /// Revisao da configuracao efetiva no momento do teste.
    pub revisao_config: String,
    /// Quando a evidencia foi coletada (segundos desde a epoch).
    pub coletada_em: u64,
    /// O que o canal observou.
    pub desfecho: Desfecho,
}

fn identificador(campo: &'static str, valor: &str) -> Result<(), ErroEvidencia> {
    let limpo = valor.trim();
    if limpo.is_empty()
        || limpo != valor
        || limpo.chars().count() > TEXTO_MAX_CHARS
        || limpo.chars().any(char::is_control)
    {
        return Err(ErroEvidencia::TextoInvalido { campo });
    }
    Ok(())
}

impl EvidenciaGravada {
    /// Monta a evidencia validando o conteudo: canal com prova propria, id no
    /// formato do teste e identificadores de texto limpos.
    #[allow(clippy::too_many_arguments)]
    pub fn novo(
        id_teste: &str,
        canal: Canal,
        chat: &str,
        backend: &Backend,
        versao_programa: &str,
        instalacao: &str,
        revisao_config: &str,
        coletada_em: u64,
        desfecho: Desfecho,
    ) -> Result<Self, ErroEvidencia> {
        let ev = Self {
            versao: VERSAO_EVIDENCIA,
            id_teste: id_teste.trim().to_owned(),
            canal,
            chat: chat.trim().to_owned(),
            backend: backend.clone(),
            versao_programa: versao_programa.trim().to_owned(),
            instalacao: instalacao.trim().to_owned(),
            revisao_config: revisao_config.trim().to_owned(),
            coletada_em,
            desfecho,
        };
        ev.validar()?;
        Ok(ev)
    }

    /// Valida o documento inteiro. Chamado antes de gravar e depois de ler:
    /// arquivo adulterado a mao nao entra em vigor.
    pub fn validar(&self) -> Result<(), ErroEvidencia> {
        if !matches!(self.canal, Canal::Telegram | Canal::Whatsapp) {
            return Err(ErroEvidencia::CanalInvalido);
        }
        if self.versao != VERSAO_EVIDENCIA {
            return Err(ErroEvidencia::VersaoIncompativel {
                encontrada: self.versao,
            });
        }
        if !self.id_teste.starts_with(conversa::PREFIXO_ID) || !conversa::id_valido(&self.id_teste)
        {
            return Err(ErroEvidencia::IdInvalido);
        }
        identificador("chat", &self.chat)?;
        identificador("versao_programa", &self.versao_programa)?;
        identificador("instalacao", &self.instalacao)?;
        identificador("revisao_config", &self.revisao_config)?;
        Ok(())
    }

    /// Entrega o tipo que o aceite ([`conversa::verificar`]) avalia.
    pub fn para_conversa(self) -> EvidenciaConversa {
        EvidenciaConversa {
            id_teste: self.id_teste,
            canal: self.canal,
            chat: self.chat,
            backend: self.backend,
            versao_programa: self.versao_programa,
            instalacao: self.instalacao,
            revisao_config: self.revisao_config,
            coletada_em: self.coletada_em,
            desfecho: self.desfecho,
        }
    }
}

/// O caminho do documento da evidencia dentro de `config_dir`.
pub fn arquivo_evidencia(config_dir: &Path) -> PathBuf {
    config_dir.join(ARQUIVO_EVIDENCIA)
}

/// Grava a evidencia em `config_dir` com a mesma troca atomica do checkpoint.
///
/// Valida antes de escrever: documento invalido nunca chega ao disco, e o
/// arquivo anterior (se houver) fica intacto.
pub fn gravar_evidencia(
    config_dir: &Path,
    evidencia: &EvidenciaGravada,
) -> Result<(), ErroEvidenciaDisco> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    gravar_evidencia_com(config_dir, evidencia, nanos)
}

fn gravar_evidencia_com(
    config_dir: &Path,
    evidencia: &EvidenciaGravada,
    nanos: u128,
) -> Result<(), ErroEvidenciaDisco> {
    evidencia.validar()?;
    let bytes = serde_json::to_vec_pretty(evidencia)?;
    super::gravar_bytes_atomico(config_dir, ARQUIVO_EVIDENCIA, &bytes, nanos)?;
    Ok(())
}

/// Le a evidencia de `config_dir`. `Ok(None)` quando ainda nao existe (teste
/// nao rodou) — a casca entao recusa por falta de evidencia em vez de aceitar
/// um desfecho informado pela tela.
///
/// Arquivo ilegivel, com campo desconhecido, de outra versao ou com conteudo
/// invalido e erro: a tela pede o teste de novo em vez de adivinhar.
pub fn ler_evidencia(config_dir: &Path) -> Result<Option<EvidenciaGravada>, ErroEvidenciaDisco> {
    let bytes = match std::fs::read(arquivo_evidencia(config_dir)) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let evidencia: EvidenciaGravada = serde_json::from_slice(&bytes)?;
    evidencia.validar()?;
    Ok(Some(evidencia))
}

// ---------------------------------------------------------------------------
// Produtor: o canal observa a resposta e grava
// ---------------------------------------------------------------------------

/// O que o canal viu chegando de volta do teste de conversa.
///
/// E o insumo do produtor: o chat e o canal de onde a resposta chegou, o
/// identificador que ela ecoou e se o texto veio vazio. Nao carrega o texto da
/// conversa nem o desfecho — quem decide o desfecho e
/// [`conversa::desfecho_de_prova`], cruzando a prova de transporte com o eco.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Observacao {
    /// Canal por onde a resposta chegou.
    pub canal: Canal,
    /// Chat que recebeu a resposta (identificador opaco do canal).
    pub chat: String,
    /// Identificador do teste ecoado na resposta, quando veio.
    pub eco_do_id: Option<String>,
    /// O modelo respondeu com texto vazio?
    pub resposta_vazia: bool,
}

/// Por que uma observacao do canal nao virou evidencia.
#[derive(Debug, thiserror::Error)]
pub enum ErroObservacao {
    /// A resposta chegou por outro canal que nao o do teste.
    #[error("resposta do canal {recebido:?} com o teste no canal {esperado:?}")]
    CanalDiferente {
        /// Canal autorizado (do contexto do vinculo).
        esperado: Canal,
        /// Canal observado.
        recebido: Canal,
    },
    /// A resposta chegou em outro chat: nao e o chat autorizado.
    #[error("resposta no chat {recebido}, autorizado e {esperado}")]
    ChatDiferente {
        /// Chat autorizado (do vinculo).
        esperado: String,
        /// Chat observado.
        recebido: String,
    },
    /// O documento montado nao passou na validacao ou o disco falhou; nada foi
    /// gravado.
    #[error(transparent)]
    Evidencia(#[from] ErroEvidenciaDisco),
}

/// Grava a evidencia a partir do que o **canal** observou, e devolve o
/// documento persistido.
///
/// Este e o produtor do arquivo: o canal chama depois de ver a resposta de
/// volta, com a prova de transporte do proprio canal e o contexto derivado do
/// vinculo (`conversa::contexto_para_teste_do_vinculo_gravado`). Duas recusas
/// antes de qualquer escrita, para a resposta de outro chat ou de outro canal
/// nao concluir um teste que nao aconteceu:
///
/// - canal observado diferente do contexto → [`ErroObservacao::CanalDiferente`];
/// - chat observado diferente do autorizado → [`ErroObservacao::ChatDiferente`].
///
/// Prova incompleta ou sem eco **e** uma observacao: grava `SemResposta` /
/// `RespostaSemCorrelacao` para o aceite ver que o teste nao concluiu.
pub fn registrar_observacao(
    config_dir: &Path,
    ctx: &conversa::Contexto,
    id_teste: &str,
    prova: &crate::instalacao::canais::Prova,
    observacao: &Observacao,
) -> Result<EvidenciaGravada, ErroObservacao> {
    if observacao.canal != ctx.canal {
        return Err(ErroObservacao::CanalDiferente {
            esperado: ctx.canal,
            recebido: observacao.canal,
        });
    }
    let chat = observacao.chat.trim();
    if chat != ctx.chat.trim() {
        return Err(ErroObservacao::ChatDiferente {
            esperado: ctx.chat.clone(),
            recebido: observacao.chat.clone(),
        });
    }
    let desfecho = conversa::desfecho_de_prova(
        prova,
        observacao.eco_do_id.as_deref(),
        observacao.resposta_vazia,
    );
    let evidencia = EvidenciaGravada::novo(
        id_teste,
        ctx.canal,
        chat,
        &ctx.backend,
        &ctx.versao_programa,
        &ctx.instalacao,
        &ctx.revisao_config,
        ctx.agora,
        desfecho,
    )
    .map_err(ErroEvidenciaDisco::Invalido)?;
    gravar_evidencia(config_dir, &evidencia)?;
    Ok(evidencia)
}
