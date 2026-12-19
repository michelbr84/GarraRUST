//! #2091/S24 — persistência da associação verificada do Telegram.
//!
//! O pareamento do bot termina com um dono autorizado ([`Associacao::dono`]).
//! Fechar e abrir o Setup não pode obrigar o usuário a parear de novo **nem
//! reabrir o canal para qualquer um**: o documento gravado aqui carrega só o
//! dono (ids do usuário/chat privado e do bot) — o código de pareamento é
//! credencial consumida e nunca vai para o disco.
//!
//! O arquivo é lido com esquema fechado: versão diferente, campo desconhecido
//! ou ids que não formam um privado válido são recusa explícita
//! ([`ErroAssociacaoDisco`]). A casca decide recomeçar o pareamento; nunca
//! adivinha o conteúdo.

use super::canais::{Associacao, Bot, Dono, usuario_valido};
use crate::setup::gravar_bytes_atomico;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Nome do documento dentro do diretório de configuração do Setup.
pub const ARQUIVO_ASSOCIACAO: &str = "setup-telegram-associacao.json";

/// Versão do esquema gravado. Subir o formato exige versão nova — um leitor
/// antigo recusa em vez de interpretar campos que não conhece.
pub const VERSAO_ASSOCIACAO: u8 = 1;

/// O dono autorizado, como fica no disco. Não tem campo para o código.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocumentoAssociacao {
    pub versao: u8,
    pub bot_id: i64,
    pub bot_usuario: String,
    pub dono_usuario_id: i64,
    pub dono_chat_id: i64,
}

/// Por que o documento não foi gravado/lido.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ErroAssociacaoDisco {
    /// Ainda não há dono: nada a persistir (e o código nunca é gravado).
    #[error("a associacao ainda nao tem dono")]
    SemDono,
    #[error("documento de associacao de outra versao")]
    VersaoDesconhecida,
    #[error("documento de associacao invalido")]
    DocumentoInvalido,
    /// O dono gravado é de outro bot (o token mudou desde o pareamento).
    #[error("a associacao gravada e de outro bot")]
    DeOutroBot,
    #[error("falha de disco ao tratar a associacao: {0}")]
    Io(String),
}

impl From<std::io::Error> for ErroAssociacaoDisco {
    fn from(e: std::io::Error) -> Self {
        ErroAssociacaoDisco::Io(e.to_string())
    }
}

/// `config_dir` que existe e não é diretório é configuração quebrada, não
/// "ainda não pareou".
///
/// O Windows responde `NotFound` ao abrir `arquivo_comum/filho` (o Linux
/// responde `Not a directory`), então a leitura crua viraria `Ok(None)` só
/// naquele SO — a tela mostraria "primeiro pareamento" e esconderia a falha.
/// O erro tem motivo próprio e estável para o mesmo caminho nos dois SOs.
fn conferir_diretorio(config_dir: &Path) -> Result<(), ErroAssociacaoDisco> {
    match std::fs::metadata(config_dir) {
        Ok(meta) if !meta.is_dir() => Err(ErroAssociacaoDisco::Io(
            "o caminho da configuracao do Setup nao e diretorio".to_owned(),
        )),
        _ => Ok(()),
    }
}

/// O documento a gravar, se a associação já tem dono.
pub fn documento_da_associacao(associacao: &Associacao) -> Option<DocumentoAssociacao> {
    associacao.dono().map(|dono| DocumentoAssociacao {
        versao: VERSAO_ASSOCIACAO,
        bot_id: associacao.bot().id,
        bot_usuario: associacao.bot().usuario.clone(),
        dono_usuario_id: dono.usuario_id,
        dono_chat_id: dono.chat_id,
    })
}

/// Reconstrói a associação a partir do documento, validando cada campo.
pub fn associacao_do_documento(
    doc: &DocumentoAssociacao,
) -> Result<Associacao, ErroAssociacaoDisco> {
    if doc.versao != VERSAO_ASSOCIACAO {
        return Err(ErroAssociacaoDisco::VersaoDesconhecida);
    }
    // No privado do Telegram o chat É o usuário; outro par de ids seria grupo
    // (onde o dono não se associa) ou documento forjado.
    if doc.dono_usuario_id <= 0 || doc.dono_chat_id != doc.dono_usuario_id {
        return Err(ErroAssociacaoDisco::DocumentoInvalido);
    }
    if doc.bot_id <= 0 || !usuario_valido(&doc.bot_usuario) {
        return Err(ErroAssociacaoDisco::DocumentoInvalido);
    }
    Ok(Associacao::restaurada(
        Bot {
            id: doc.bot_id,
            usuario: doc.bot_usuario.clone(),
        },
        Dono {
            usuario_id: doc.dono_usuario_id,
            chat_id: doc.dono_chat_id,
        },
    ))
}

/// Grava o documento com troca atômica e permissão `0600`.
///
/// Recusa sem dono **antes** de tocar no disco. `gravar_bytes_atomico` não
/// aplica modo, então o `0600` vem logo depois do `rename`: numa queda entre os
/// dois o arquivo existe com o modo do `umask`, e o conteúdo é só ids de conta
/// — não é credencial. O código de pareamento não está no documento em momento
/// algum.
pub fn gravar_associacao(
    config_dir: &Path,
    associacao: &Associacao,
) -> Result<(), ErroAssociacaoDisco> {
    let doc = documento_da_associacao(associacao).ok_or(ErroAssociacaoDisco::SemDono)?;
    let bytes =
        serde_json::to_vec_pretty(&doc).map_err(|_| ErroAssociacaoDisco::DocumentoInvalido)?;
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    gravar_bytes_atomico(config_dir, ARQUIVO_ASSOCIACAO, &bytes, nanos)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let destino = config_dir.join(ARQUIVO_ASSOCIACAO);
        let permissoes = std::fs::Permissions::from_mode(0o600);
        std::fs::set_permissions(&destino, permissoes)?;
    }
    Ok(())
}

/// Lê a associação de `config_dir`. `Ok(None)` quando o documento ainda não
/// existe (primeiro pareamento). Arquivo ilegível, de outra versão, com campo
/// desconhecido ou com ids inválidos é erro.
pub fn ler_associacao(config_dir: &Path) -> Result<Option<Associacao>, ErroAssociacaoDisco> {
    conferir_diretorio(config_dir)?;
    let bytes = match std::fs::read(config_dir.join(ARQUIVO_ASSOCIACAO)) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let doc: DocumentoAssociacao =
        serde_json::from_slice(&bytes).map_err(|_| ErroAssociacaoDisco::DocumentoInvalido)?;
    associacao_do_documento(&doc).map(Some)
}

/// A associação gravada **se ela for do bot que acabou de ser validado**.
///
/// Trocar o token do bot troca a instalação de bot: reaproveitar o dono do bot
/// anterior mostraria "associado" sem ninguém ter conversado com o bot novo.
/// A identidade é o `bot_id`; o `@usuario` pode mudar (rename) e a associação
/// vale, com o nome atual para o link de reinício.
pub fn associacao_do_bot(
    config_dir: &Path,
    bot_atual: &Bot,
) -> Result<Option<Associacao>, ErroAssociacaoDisco> {
    let Some(gravada) = ler_associacao(config_dir)? else {
        return Ok(None);
    };
    if gravada.bot().id != bot_atual.id {
        return Err(ErroAssociacaoDisco::DeOutroBot);
    }
    // `ler_associacao` so devolve associacao com dono; se um dia nao devolver,
    // e documento invalido, nao panico (regra 4 do CLAUDE.md).
    let Some(dono) = gravada.dono() else {
        return Err(ErroAssociacaoDisco::DocumentoInvalido);
    };
    Ok(Some(Associacao::restaurada(bot_atual.clone(), dono)))
}

#[cfg(test)]
mod testes_de_sanidade {
    use super::*;

    #[test]
    fn versao_publica_e_a_do_esquema() {
        assert_eq!(VERSAO_ASSOCIACAO, 1, "mudar o formato exige versão nova");
    }
}
