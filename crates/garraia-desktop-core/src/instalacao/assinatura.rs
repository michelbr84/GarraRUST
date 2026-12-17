//! Autenticidade do artefato oficial (#2085, S02).
//!
//! O `.sha256` irmão ([`super::artefato`]) prova **integridade**: os bytes
//! chegaram iguais ao que o manifesto anunciou. Não prova **autoria**: quem
//! controla a rede e a resposta da API pode publicar o hash do próprio
//! payload e o Setup executaria um binário de terceiro com o nome do produto.
//!
//! A release assina cada artefato com Minisign — o mesmo formato e a mesma
//! chave que o updater Tauri já usa (`plugins.updater.pubkey` em
//! `tauri.conf.json`). Este módulo é a verificação **antes de executar**:
//! recebe os bytes e o texto do `.sig`, e devolve `Ok(())` só quando a
//! assinatura foi feita pela chave do produto sobre exatamente aqueles bytes.
//!
//! # Regras
//!
//! - **Sem modo legado.** Só assinatura pré-hasheada (`ED`), que é o que o
//!   publicador emite. Aceitar `Ed` reabriria o formato antigo, em que a
//!   assinatura cobre o conteúdo inteiro sem hash — um downgrade silencioso.
//! - **Sem tolerância a lixo.** O `.sig` publicado tem exatamente quatro
//!   linhas; qualquer linha extra é recusada em vez de ignorada.
//! - **Chave diferente é erro nomeado.** Um `key id` que não é o do produto
//!   não é "assinatura inválida" genérica: é outro publicador.
//! - **Somente verificação.** Não há chave secreta, rede nem disco aqui; a
//!   casca baixa os bytes e o `.sig` e chama esta função.
//!
//! A chave pública é a mesma do updater. Se ela mudar no `tauri.conf.json`
//! sem mudar aqui, todo artefato legítimo passa a ser recusado — o teste
//! `a_chave_oficial_e_a_do_updater` fixa esse vínculo.

use minisign_verify::{Error as ErroMinisign, PublicKey, Signature};
use std::path::Path;
use thiserror::Error;

/// Chave pública Minisign do produto (segunda linha do `minisign.pub`,
/// idêntica a `plugins.updater.pubkey` decodificada em `tauri.conf.json`).
pub const CHAVE_PUBLICA_OFICIAL: &str = "RWTngyhIYlltfSc17u71ZL4KZYygmPjHHWOEVuBcZBHVHaqMIr6TDDXF";

/// Falhas de verificação de autenticidade.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ErroAssinatura {
    /// A chave pública configurada não é um `minisign.pub` válido.
    #[error("chave publica Minisign invalida: {detalhe}")]
    ChaveInvalida { detalhe: String },
    /// O arquivo `.sig` não tem as quatro linhas esperadas ou não decodifica.
    #[error("arquivo de assinatura invalido: {detalhe}")]
    Formato { detalhe: String },
    /// A assinatura foi feita por outra chave (key id diferente).
    #[error("assinatura feita por outra chave (key id nao e o do produto)")]
    ChaveDiferente,
    /// Assinatura no formato legado, sem pré-hash.
    #[error("assinatura legada (sem pre-hash) nao e aceita")]
    LegadoNaoAceito,
    /// A assinatura não corresponde a estes bytes.
    #[error("assinatura nao corresponde ao conteudo baixado")]
    NaoConfere,
    /// O artefato não pôde ser lido para a verificação em disco.
    #[error("nao foi possivel ler o artefato para conferir a assinatura: {detalhe}")]
    Io { detalhe: String },
}

/// Chave pública do produto, já decodificada.
#[derive(Debug, Clone)]
pub struct ChavePublica {
    interna: PublicKey,
}

impl ChavePublica {
    /// Decodifica a segunda linha de um `minisign.pub` (base64 de 42 bytes).
    pub fn from_base64(chave_b64: &str) -> Result<Self, ErroAssinatura> {
        let interna = PublicKey::from_base64(chave_b64.trim()).map_err(|e| {
            ErroAssinatura::ChaveInvalida {
                detalhe: e.to_string(),
            }
        })?;
        Ok(Self { interna })
    }

    /// Verifica a assinatura sobre `conteudo` com esta chave.
    pub fn verificar(&self, conteudo: &[u8], assinatura: &str) -> Result<(), ErroAssinatura> {
        let sig = decodificar_assinatura(assinatura)?;
        // `allow_legacy = false`: ver a regra no cabeçalho do módulo.
        self.interna.verify(conteudo, &sig, false).map_err(traduzir)
    }

    /// Verifica a assinatura sobre o **arquivo em disco**, sem carregá-lo
    /// inteiro na memória.
    ///
    /// O instalador baixa artefatos de centenas de megabytes; ler tudo para
    /// hashear seria pico de memória desnecessário. A assinatura pré-hasheada
    /// é verificada em streaming (BLAKE2b incremental), com a mesma chave e a
    /// mesma recusa de modo legado da via em memória.
    pub fn verificar_arquivo(
        &self,
        caminho: &Path,
        assinatura: &str,
    ) -> Result<(), ErroAssinatura> {
        use std::io::Read;

        let sig = decodificar_assinatura(assinatura)?;
        let mut verificador = self.interna.verify_stream(&sig).map_err(traduzir)?;
        let arquivo = std::fs::File::open(caminho).map_err(|e| ErroAssinatura::Io {
            detalhe: format!("{}: {e}", caminho.display()),
        })?;
        let mut leitor = std::io::BufReader::with_capacity(64 * 1024, arquivo);
        let mut bloco = [0u8; 64 * 1024];
        loop {
            let lidos = leitor.read(&mut bloco).map_err(|e| ErroAssinatura::Io {
                detalhe: format!("{}: {e}", caminho.display()),
            })?;
            if lidos == 0 {
                break;
            }
            verificador.update(&bloco[..lidos]);
        }
        verificador.finalize().map_err(traduzir)
    }
}

impl Default for ChavePublica {
    fn default() -> Self {
        Self::from_base64(CHAVE_PUBLICA_OFICIAL)
            .expect("CHAVE_PUBLICA_OFICIAL e constante do codigo e tem de decodificar")
    }
}

/// Verifica `assinatura` sobre `conteudo` com a chave pública do **produto**.
///
/// É a porta que a casca deve usar: a chave não é parâmetro, então nenhuma
/// entrada de rede/manifesto pode substituí-la.
pub fn verificar(conteudo: &[u8], assinatura: &str) -> Result<(), ErroAssinatura> {
    ChavePublica::default().verificar(conteudo, assinatura)
}

/// Verifica com uma chave arbitrária. Existe para teste e para o updater
/// (que já recebe a chave do `tauri.conf.json`); o Setup usa [`verificar`].
pub fn verificar_com_chave(
    chave_b64: &str,
    conteudo: &[u8],
    assinatura: &str,
) -> Result<(), ErroAssinatura> {
    ChavePublica::from_base64(chave_b64)?.verificar(conteudo, assinatura)
}

/// Verifica a assinatura de um arquivo em disco com a chave do **produto**.
///
/// É a porta que a casca usa antes de executar ou elevar o artefato.
pub fn verificar_arquivo(caminho: &Path, assinatura: &str) -> Result<(), ErroAssinatura> {
    ChavePublica::default().verificar_arquivo(caminho, assinatura)
}

/// Verifica a assinatura de um arquivo em disco com uma chave arbitrária.
/// Existe para teste; a via de produto é [`verificar_arquivo`].
pub fn verificar_arquivo_com_chave(
    chave_b64: &str,
    caminho: &Path,
    assinatura: &str,
) -> Result<(), ErroAssinatura> {
    ChavePublica::from_base64(chave_b64)?.verificar_arquivo(caminho, assinatura)
}

/// Um `.sig` válido tem exatamente quatro linhas: comentário, base64 da
/// assinatura, comentário confiável e base64 da assinatura global.
fn decodificar_assinatura(assinatura: &str) -> Result<Signature, ErroAssinatura> {
    let linhas: Vec<&str> = assinatura
        .lines()
        .map(str::trim_end)
        .filter(|l| !l.is_empty())
        .collect();
    if linhas.len() != 4 {
        return Err(ErroAssinatura::Formato {
            detalhe: format!("esperadas 4 linhas, encontradas {}", linhas.len()),
        });
    }
    Signature::decode(&linhas.join("\n")).map_err(|e| ErroAssinatura::Formato {
        detalhe: e.to_string(),
    })
}

/// Traduz o erro da crate de verificação num erro com significado de produto.
fn traduzir(e: ErroMinisign) -> ErroAssinatura {
    match e {
        ErroMinisign::UnexpectedKeyId => ErroAssinatura::ChaveDiferente,
        ErroMinisign::UnexpectedAlgorithm | ErroMinisign::UnsupportedLegacyMode => {
            ErroAssinatura::LegadoNaoAceito
        }
        ErroMinisign::InvalidSignature => ErroAssinatura::NaoConfere,
        outro => ErroAssinatura::Formato {
            detalhe: outro.to_string(),
        },
    }
}
