//! Selo da instalacao e revisao da configuracao efetiva (#2092, S09).
//!
//! A prova de conversa ([`super::conversa`]) so vale para a instalacao e para a
//! configuracao que a produziram. Este modulo fornece os dois valores estaveis
//! que entram na evidencia:
//!
//! - **identidade da instalacao**: um identificador opaco, gerado uma vez e
//!   persistido em `setup-instalacao.json` ao lado das escolhas. Nao e
//!   segredo, nao e o nome do usuario e nao muda quando o programa atualiza —
//!   e o que distingue "esta instalacao" de uma copia restaurada em outro
//!   lugar.
//! - **revisao da configuracao**: SHA-256 das escolhas efetivas, em hex. Trocar
//!   modelo, canal, identidade ou diretorio muda a revisao, e a evidencia
//!   antiga deixa de descrever a configuracao atual.
//!
//! # Entropia vem de quem chama
//!
//! Como [`super::conversa`], o modulo e puro de politica: nao inventa o id —
//! recebe um candidato de quem tem fonte de entropia (a casca usa UUID v4) e
//! so aceita 32 hexadecimais minusculos. Documento ilegivel e **erro**, nunca
//! motivo para gerar identidade nova: sobrescrever apagaria o vinculo de todas
//! as evidencias anteriores sem ninguem notar.

use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::escolhas::Escolhas;

/// Nome do arquivo do selo no diretorio de configuracao do produto.
pub const ARQUIVO_SELO: &str = "setup-instalacao.json";

/// Versao do formato do selo.
pub const VERSAO_SELO: u32 = 1;

/// Quantidade de caracteres hexadecimais do identificador (128 bits).
pub const ID_HEX: usize = 32;

/// Identidade persistida da instalacao.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Selo {
    /// Versao do formato ([`VERSAO_SELO`]).
    pub versao: u32,
    /// Identificador opaco da instalacao.
    pub id: String,
}

/// Por que o selo nao pode ser lido, criado ou gravado.
#[derive(Debug, thiserror::Error)]
pub enum ErroSelo {
    /// O identificador candidato nao tem 32 hexadecimais minusculos.
    #[error("identidade da instalacao invalida: precisa de 32 hexadecimais minusculos")]
    IdInvalido,
    /// O documento e de outra versao do formato.
    #[error("selo da instalacao de versao {encontrada} (esperado {VERSAO_SELO})")]
    VersaoIncompativel {
        /// Versao encontrada no documento.
        encontrada: u32,
    },
    /// Falha de disco ao ler ou gravar.
    #[error("ler/gravar o selo da instalacao: {0}")]
    Disco(#[from] std::io::Error),
    /// Documento presente mas ilegivel.
    #[error("selo da instalacao ilegivel: {0}")]
    Json(#[from] serde_json::Error),
}

/// O identificador tem o formato aceito ([`ID_HEX`] hexadecimais minusculos)?
pub fn id_valido(id: &str) -> bool {
    id.len() == ID_HEX
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Le o selo de `config_dir`. `Ok(None)` quando ainda nao existe.
///
/// Documento presente com campo desconhecido, versao diferente ou JSON
/// invalido e erro — a casca mostra o problema em vez de recriar identidade.
pub fn ler(config_dir: &Path) -> Result<Option<Selo>, ErroSelo> {
    let bytes = match std::fs::read(config_dir.join(ARQUIVO_SELO)) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let selo: Selo = serde_json::from_slice(&bytes)?;
    if selo.versao != VERSAO_SELO {
        return Err(ErroSelo::VersaoIncompativel {
            encontrada: selo.versao,
        });
    }
    if !id_valido(&selo.id) {
        return Err(ErroSelo::IdInvalido);
    }
    Ok(Some(selo))
}

/// Grava o selo de forma atomica (mesmo mecanismo das escolhas e do checkpoint).
pub fn gravar(config_dir: &Path, selo: &Selo) -> Result<(), ErroSelo> {
    if selo.versao != VERSAO_SELO {
        return Err(ErroSelo::VersaoIncompativel {
            encontrada: selo.versao,
        });
    }
    if !id_valido(&selo.id) {
        return Err(ErroSelo::IdInvalido);
    }
    let bytes = serde_json::to_vec_pretty(selo)?;
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    super::gravar_bytes_atomico(config_dir, ARQUIVO_SELO, &bytes, nanos)?;
    Ok(())
}

/// Devolve a identidade da instalacao, criando-a a partir de `candidato` na
/// primeira vez.
///
/// Instalacao existente **sempre** mantem a identidade gravada: o candidato so
/// vale quando ainda nao ha selo. Depois de gravar, o valor e relido do disco —
/// se outro processo criou o selo primeiro, a identidade que vale e a do disco.
pub fn identidade_com(config_dir: &Path, candidato: &str) -> Result<String, ErroSelo> {
    if let Some(selo) = ler(config_dir)? {
        return Ok(selo.id);
    }
    if !id_valido(candidato) {
        return Err(ErroSelo::IdInvalido);
    }
    gravar(
        config_dir,
        &Selo {
            versao: VERSAO_SELO,
            id: candidato.to_string(),
        },
    )?;
    match ler(config_dir)? {
        Some(selo) => Ok(selo.id),
        None => Err(ErroSelo::Disco(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "selo gravado nao foi encontrado na releitura",
        ))),
    }
}

/// Revisao da configuracao efetiva: SHA-256 das escolhas, em hex (32 chars).
///
/// Estavel para a mesma configuracao e diferente para qualquer campo que a
/// evidencia precisa amarrar (canal, backend/modelo, identidade, destino,
/// intencao, idioma). Trocar o idioma da interface tambem muda a revisao: o
/// prompt efetivo pode mudar junto, e recusar cedo e mais honesto que aceitar
/// uma prova coletada com outra persona.
pub fn revisao_das_escolhas(escolhas: &Escolhas) -> String {
    // As escolhas sao serializaveis por contrato; o `serde_json` aqui nao
    // falha para este tipo (sem mapas com chave nao textual).
    let bytes = serde_json::to_vec(escolhas).unwrap_or_default();
    let digest = Sha256::digest(&bytes);
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    hex[..32].to_string()
}
