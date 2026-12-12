//! Resolve o **pedido de download** a partir do manifesto da release
//! (#2085, S02).
//!
//! [`super::artefato`] decide se um par (asset, `.sha256`) pode ser
//! executado; este módulo faz a cola entre a rede e aquela decisão: lê o
//! manifesto JSON publicado pelo GitHub, escolhe o asset da plataforma, busca
//! o digest no texto do `.sha256` e entrega url + sha256 + tamanho prontos
//! para a tela. Sem tamanho não há barra de progresso nem retomada, então o
//! tamanho é exigido aqui em vez de virar `0` silencioso na casca.
//!
//! # Entrada não confiável
//!
//! O JSON e o texto do checksum chegam pela rede. Nada é aceito por parecer
//! plausível: campo ausente, JSON quebrado, asset duplicado ou URL fora da
//! release oficial abortam com erro nomeado. Quem baixa é a casca; o que este
//! módulo decide é *o que* pode ser baixado.
//!
//! # Somente leitura
//!
//! Não há rede nem disco: manifesto e checksum entram como dados.

use super::artefato::{self, Asset, ErroArtefato};
use serde::Deserialize;

/// O pedido pronto para a casca.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PedidoOficial {
    /// Nome do asset (superfície de compatibilidade do `garra update`).
    pub asset: String,
    /// URL canônica do artefato na release oficial.
    pub url: String,
    /// Digest sha256 publicado, em minúsculas.
    pub sha256: String,
    /// Tamanho em bytes — positivo, senão não vira pedido.
    pub total: u64,
}

/// Campos do manifesto que interessam. `deny_unknown_fields` fica de fora de
/// propósito: o GitHub publica dezenas de campos por asset e recusá-los
/// tornaria o Setup refém de qualquer campo novo da API.
#[derive(Debug, Deserialize)]
struct Manifesto {
    tag_name: String,
    assets: Vec<AssetManifesto>,
}

#[derive(Debug, Deserialize)]
struct AssetManifesto {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: Option<u64>,
}

/// Lê o manifesto e devolve o pedido do asset desta plataforma.
///
/// Ordem das falhas: plataforma, manifesto, asset/checksum, URL, tamanho —
/// a mensagem aponta o que de fato impede o download.
pub fn resolver(
    manifesto_json: &str,
    checksum_texto: &str,
    os: &str,
    arch: &str,
) -> Result<PedidoOficial, ErroArtefato> {
    let nome = artefato::nome_asset(os, arch)?;

    let manifesto: Manifesto =
        serde_json::from_str(manifesto_json).map_err(|e| ErroArtefato::ManifestoInvalido {
            detalhe: e.to_string(),
        })?;

    let assets: Vec<Asset> = manifesto
        .assets
        .iter()
        .map(|a| Asset {
            name: a.name.clone(),
            url: a.browser_download_url.clone(),
        })
        .collect();

    let escolha = artefato::selecionar(&assets, &manifesto.tag_name, nome)?;
    let sha256 = artefato::le_checksum(checksum_texto, nome)?;

    let total = manifesto
        .assets
        .iter()
        .find(|a| a.name == nome)
        .and_then(|a| a.size)
        .filter(|t| *t > 0)
        .ok_or_else(|| ErroArtefato::TamanhoAusente {
            nome: nome.to_string(),
        })?;

    Ok(PedidoOficial {
        asset: escolha.asset,
        url: escolha.url_asset,
        sha256,
        total,
    })
}
