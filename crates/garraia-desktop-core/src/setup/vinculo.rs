//! Vinculo autorizado do canal, persistido pelo proprio Setup (#2092, item 1
//! da revisao da #2199).
//!
//! # Por que existe
//!
//! O teste de conversa precisa comparar o chat da evidencia com o chat que o
//! Setup autorizou. Esse valor **nao** pode vir da tela: enquanto ele era um
//! parametro do comando, a webview podia informar o chat de qualquer conversa
//! e a recusa [`crate::setup::conversa::Recusa::ChatDiferente`] nunca fechava.
//! Aqui fica o arquivo que a casca grava **depois** do fato que autoriza o
//! chat — o `done` do pareamento do WhatsApp ou o `/start` do dono do
//! Telegram —, e o teste de conversa le esse arquivo.
//!
//! # Forma
//!
//! Puro quanto ao conteudo (validacao antes de qualquer escrita, como
//! [`super::escolhas`]) e com o mesmo I/O atomico do checkpoint. O documento
//! nao tem onde guardar segredo: so versao, canal e o identificador opaco do
//! chat, e a leitura recusa campo desconhecido — um token colado a mao no
//! arquivo nao passa por vinculo.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::Canal;

/// Nome do arquivo do vinculo dentro do diretorio de configuracao do app.
pub const ARQUIVO_VINCULO: &str = "setup-vinculo.json";

/// Versao do formato persistido do vinculo. Sobe quando o formato muda de
/// forma incompativel; a leitura recusa qualquer outra.
pub const VERSAO_VINCULO: u32 = 1;

/// Tamanho maximo do identificador de chat. IDs reais (numero do WhatsApp,
/// `chat_id` numerico do Telegram) cabem com folga; o teto existe para um
/// documento adulterado nao entrar em vigor com lixo.
pub const CHAT_MAX_CHARS: usize = 64;

/// Recusa de conteudo de um vinculo: nao depende do disco e e comparavel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ErroVinculo {
    /// So Telegram e WhatsApp tem vinculo proprio; `Nenhum` e `Ambos` nao.
    #[error("o vinculo do Setup so vale para telegram ou whatsapp")]
    CanalInvalido,
    /// Identificador de chat vazio, so espacos, com controle ou acima do teto.
    #[error("o chat do vinculo nao e um identificador valido")]
    ChatVazio,
    /// Documento de outra versao.
    #[error("vinculo do Setup na versao {encontrada}, esperada {VERSAO_VINCULO}")]
    VersaoIncompativel {
        /// Versao lida.
        encontrada: u32,
    },
}

/// Falha ao gravar ou ler o documento do vinculo no disco.
#[derive(Debug, thiserror::Error)]
pub enum ErroVinculoDisco {
    /// O conteudo nao passa na validacao; nada foi escrito.
    #[error("vinculo do Setup invalido: {0}")]
    Invalido(#[from] ErroVinculo),
    /// Erro de sistema.
    #[error(transparent)]
    Io(#[from] std::io::Error),
    /// JSON ilegivel, de outra forma ou com campo desconhecido.
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

/// O vinculo autorizado do canal, como o Setup o persiste.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct VinculoGravado {
    /// Versao do formato ([`VERSAO_VINCULO`]).
    pub versao: u32,
    /// Canal do vinculo: `telegram` ou `whatsapp`.
    pub canal: Canal,
    /// Identificador opaco do chat autorizado (numero pareado ou `chat_id`).
    pub chat: String,
}

impl VinculoGravado {
    /// Monta o vinculo validando o conteudo: canal com vinculo proprio e um
    /// `chat` que seja identificador (sem espacos nas pontas, sem controle,
    /// dentro do teto).
    pub fn novo(canal: Canal, chat: &str) -> Result<Self, ErroVinculo> {
        let vinculo = Self {
            versao: VERSAO_VINCULO,
            canal,
            chat: chat.trim().to_owned(),
        };
        vinculo.validar()?;
        Ok(vinculo)
    }

    /// Valida o documento inteiro. Chamado antes de gravar e depois de ler:
    /// arquivo adulterado a mao nao entra em vigor.
    pub fn validar(&self) -> Result<(), ErroVinculo> {
        if !matches!(self.canal, Canal::Telegram | Canal::Whatsapp) {
            return Err(ErroVinculo::CanalInvalido);
        }
        if self.versao != VERSAO_VINCULO {
            return Err(ErroVinculo::VersaoIncompativel {
                encontrada: self.versao,
            });
        }
        let chat = self.chat.trim();
        if chat.is_empty()
            || chat != self.chat
            || chat.chars().count() > CHAT_MAX_CHARS
            || chat.chars().any(char::is_control)
        {
            return Err(ErroVinculo::ChatVazio);
        }
        Ok(())
    }
}

/// O caminho do documento do vinculo dentro de `config_dir`.
pub fn arquivo_vinculo(config_dir: &Path) -> PathBuf {
    config_dir.join(ARQUIVO_VINCULO)
}

/// Grava o vinculo em `config_dir` com a mesma troca atomica do checkpoint.
///
/// Valida antes de escrever: documento invalido nunca chega ao disco, e o
/// arquivo anterior (se houver) fica intacto.
pub fn gravar_vinculo(config_dir: &Path, vinculo: &VinculoGravado) -> Result<(), ErroVinculoDisco> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    gravar_vinculo_com(config_dir, vinculo, nanos)
}

fn gravar_vinculo_com(
    config_dir: &Path,
    vinculo: &VinculoGravado,
    nanos: u128,
) -> Result<(), ErroVinculoDisco> {
    vinculo.validar()?;
    let bytes = serde_json::to_vec_pretty(vinculo)?;
    super::gravar_bytes_atomico(config_dir, ARQUIVO_VINCULO, &bytes, nanos)?;
    Ok(())
}

/// Le o vinculo de `config_dir`. `Ok(None)` quando ainda nao existe (canal nao
/// pareado) — o teste de conversa entao recusa por falta de vinculo em vez de
/// aceitar um chat informado pela tela.
///
/// Arquivo ilegivel, com campo desconhecido, de outra versao ou com conteudo
/// invalido e erro: a tela pede o pareamento de novo em vez de adivinhar.
pub fn ler_vinculo(config_dir: &Path) -> Result<Option<VinculoGravado>, ErroVinculoDisco> {
    let bytes = match std::fs::read(arquivo_vinculo(config_dir)) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let vinculo: VinculoGravado = serde_json::from_slice(&bytes)?;
    vinculo.validar()?;
    Ok(Some(vinculo))
}
