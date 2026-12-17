//! Seleção e verificação de artefato oficial da release (#2085, S02).
//!
//! A regra que este módulo protege: **só uma URL canônica da release oficial
//! de `michelbr84/GarraRUST`, com o asset da plataforma e o seu `.sha256`
//! irmão, pode virar algo executável**. O manifesto da release é uma entrada
//! não confiável — ele chega pela rede — então nada nele é aceito por
//! parecer plausível: nome, tag, host, caminho e digest são conferidos um a
//! um, e qualquer ambiguidade aborta em vez de escolher.
//!
//! # Por que a tabela de nomes mora aqui
//!
//! Os nomes dos assets crus são superfície de compatibilidade: o `garra
//! update` de toda instalação em campo pede exatamente
//! `garraia-<os>-<arch>[.exe]`. Até aqui a tabela vivia só em
//! `garraia-cli/src/update.rs`, e o Setup precisaria repeti-la. Duas cópias da
//! mesma superfície divergem no primeiro dia em que alguém mexe em uma. A
//! crate de CLI já depende desta, então o núcleo passa a ser a fonte única e
//! o updater consulta.
//!
//! # Somente leitura
//!
//! Não há rede nem disco aqui: o manifesto e o conteúdo do `.sha256` entram
//! como dados. Quem baixa é a casca; o que se decide aqui é se o que ela
//! baixou pode ser executado.

use thiserror::Error;

/// Organização/repositório de onde os artefatos oficiais vêm.
pub const REPOSITORIO: &str = "michelbr84/GarraRUST";

/// Prefixo canônico de download das releases.
const PREFIXO: &str = "https://github.com/michelbr84/GarraRUST/releases/download";

/// Falhas de seleção/verificação de artefato.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ErroArtefato {
    /// Combinação (os, arch) sem asset publicado. Mensagem preservada do
    /// `garra update`, que a publica desde a v0.4.
    #[error("unsupported platform {os}/{arch}")]
    PlataformaNaoSuportada { os: String, arch: String },
    /// A release não publica o asset desta plataforma.
    #[error("release has no asset for this platform ({nome})")]
    AssetAusente { nome: String },
    /// Mais de um asset com o mesmo nome: escolher um seria adivinhar.
    #[error("release has {ocorrencias} assets named {nome}; refusing to pick one")]
    AssetAmbiguo { nome: String, ocorrencias: usize },
    /// Falta o `.sha256` irmão do asset — sem ele não há integridade.
    #[error("release is missing checksum file ({nome})")]
    ChecksumAusente { nome: String },
    /// `.sha256` com formato inesperado (linhas, colunas ou hex inválido).
    #[error("invalid checksum file format: {detalhe}")]
    ChecksumFormato { detalhe: String },
    /// O `.sha256` publicado descreve outro arquivo.
    #[error("checksum file is for {encontrado}, not {esperado}")]
    ChecksumDeOutroAsset {
        esperado: String,
        encontrado: String,
    },
    /// URL fora da release oficial (host, repositório, tag ou caminho).
    #[error("asset url is not the official release url: {url}")]
    UrlNaoOficial { url: String },
    /// Tag com caracteres que não pertencem a uma versão.
    #[error("invalid release tag: {tag}")]
    TagInvalida { tag: String },
    /// O conteúdo baixado não corresponde ao hash publicado.
    #[error("checksum mismatch: expected {esperado}, got {calculado}")]
    DigestDivergente { esperado: String, calculado: String },
    /// O manifesto da release não é o JSON esperado.
    #[error("invalid release manifest: {detalhe}")]
    ManifestoInvalido { detalhe: String },
    /// O manifesto não informa (ou informa zero para) o tamanho do asset —
    /// sem total não há progresso nem retomada, então não vira pedido.
    #[error("release manifest has no usable size for {nome}")]
    TamanhoAusente { nome: String },
    /// A tela pediu preparo de um asset diferente do que o resolver entregou:
    /// aceitar isso deixaria instalar outro arquivo sob a mesma assinatura.
    #[error("preparo pede o asset {recebido}, mas o pedido resolvido e {esperado}")]
    AssetDeOutroPedido { esperado: String, recebido: String },
    /// A URL do `.sig` não é a do pedido resolvido — outra tag, outro asset
    /// (versão antiga assinada de verdade) ou uma release que não publica
    /// assinatura. A tela não escolhe de onde vem a assinatura.
    #[error(
        "assinatura nao e a do pedido resolvido (esperado {esperado:?}, recebido {recebido:?})"
    )]
    AssinaturaDeOutroPedido {
        esperado: Option<String>,
        recebido: Option<String>,
    },
    /// Um valor do download vindo da tela não é o do pedido resolvido (URL,
    /// total, checksum) ou não é o caminho que o Rust deriva da raiz gravada
    /// nas escolhas (destino, parcial, artefato). `campo` nomeia qual.
    #[error(
        "{campo} do download nao e o do pedido resolvido (esperado {esperado}, recebido {recebido})"
    )]
    DownloadDeOutroPedido {
        campo: &'static str,
        esperado: String,
        recebido: String,
    },
}

/// Um asset como o manifesto da release o descreve.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    /// Nome do arquivo publicado.
    pub name: String,
    /// `browser_download_url` do manifesto.
    pub url: String,
}

/// O par aprovado: o artefato e o seu checksum.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Escolha {
    /// Nome do asset (superfície de compatibilidade).
    pub asset: String,
    /// URL canônica do artefato.
    pub url_asset: String,
    /// URL canônica do `.sha256` irmão.
    pub url_checksum: String,
}

/// Nome do asset para (os, arch) — tabela fechada, sem adivinhação.
///
/// Estes nomes são consumidos por instalações já em campo; renomear qualquer
/// entrada quebra `garra update` de quem já instalou.
pub fn nome_asset(os: &str, arch: &str) -> Result<&'static str, ErroArtefato> {
    let nome = match (os, arch) {
        ("linux", "x86_64") => "garraia-linux-x86_64",
        ("linux", "aarch64") => "garraia-linux-aarch64",
        ("macos", "x86_64") => "garraia-macos-x86_64",
        ("macos", "aarch64") => "garraia-macos-aarch64",
        ("windows", "x86_64") => "garraia-windows-x86_64.exe",
        ("windows", "aarch64") => "garraia-windows-aarch64.exe",
        // bionic/Termux desde a v0.3.6 (ADR 0016).
        ("android", "aarch64") => "garraia-android-aarch64",
        _ => {
            return Err(ErroArtefato::PlataformaNaoSuportada {
                os: os.to_string(),
                arch: arch.to_string(),
            });
        }
    };
    Ok(nome)
}

/// Nome do `.sha256` irmão: o nome completo do asset + `.sha256`.
pub fn nome_checksum(asset: &str) -> String {
    format!("{asset}.sha256")
}

/// Nome da assinatura Minisign irmã: o nome completo do asset + `.sig`.
///
/// É a convenção que o pipeline de release publica; o passo de instalação
/// exige essa assinatura antes de executar qualquer coisa.
pub fn nome_assinatura(asset: &str) -> String {
    format!("{asset}.sig")
}

/// URL canônica do `.sig` publicado, se a release trouxer um.
///
/// Ausência **não** é erro aqui: o download pode ser decidido antes e a
/// recusa de executar sem prova de autoria acontece no passo de instalação
/// (`AssinaturaAusente`). Presença, porém, segue a mesma regra do `.sha256`:
/// unicidade e URL exatamente canônica da release.
pub fn selecionar_assinatura(
    assets: &[Asset],
    tag: &str,
    asset: &str,
) -> Result<Option<String>, ErroArtefato> {
    let nome = nome_assinatura(asset);
    let do_sig: Vec<&Asset> = assets.iter().filter(|a| a.name == nome).collect();
    match do_sig.len() {
        0 => Ok(None),
        1 => {
            let sig = do_sig[0];
            if !url_oficial(&sig.url, tag, &nome) {
                return Err(ErroArtefato::UrlNaoOficial {
                    url: sig.url.clone(),
                });
            }
            Ok(Some(sig.url.clone()))
        }
        n => Err(ErroArtefato::AssetAmbiguo {
            nome,
            ocorrencias: n,
        }),
    }
}

/// A tag é um identificador de versão simples?
///
/// Restringir o alfabeto impede que uma tag do manifesto injete caminho
/// (`v0.6.0/../../x`), query ou quebra de linha na URL construída.
pub fn tag_valida(tag: &str) -> bool {
    !tag.is_empty()
        && tag
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        && !tag.starts_with('.')
}

/// A URL é exatamente a canônica da release para (tag, asset)?
///
/// Comparação por igualdade com a URL construída, não por prefixo: prefixo
/// aceitaria `https://github.com/michelbr84/GarraRUST.evil/...`, query string
/// e userinfo. O manifesto só pode apontar para cá.
pub fn url_oficial(url: &str, tag: &str, asset: &str) -> bool {
    tag_valida(tag) && url == format!("{PREFIXO}/{tag}/{asset}")
}

/// A URL é de um asset da release oficial, com tag e nome de asset simples?
///
/// Para URL que chega pela tela (IPC) sem a tag em mãos: decompõe a URL em
/// `PREFIXO/<tag>/<asset>` e reaplica [`url_oficial`] — mesma comparação por
/// igualdade, então userinfo, query, fragmento, `..` e host parecido ficam
/// fora (revisão de segurança do #2191).
pub fn url_de_release_oficial(url: &str) -> bool {
    let Some(resto) = url.strip_prefix(PREFIXO).and_then(|r| r.strip_prefix('/')) else {
        return false;
    };
    let Some((tag, asset)) = resto.split_once('/') else {
        return false;
    };
    tag_valida(asset) && url_oficial(url, tag, asset)
}

/// Escolhe o artefato da plataforma e o seu checksum, exigindo unicidade e
/// URL oficial dos dois.
///
/// A ordem das falhas é deliberada: primeiro a plataforma/tag, depois o
/// asset, depois o checksum, e só então a URL — assim a mensagem diz o que
/// de fato impede o download.
pub fn selecionar(assets: &[Asset], tag: &str, asset: &str) -> Result<Escolha, ErroArtefato> {
    if !tag_valida(tag) {
        return Err(ErroArtefato::TagInvalida {
            tag: tag.to_string(),
        });
    }

    let do_asset: Vec<&Asset> = assets.iter().filter(|a| a.name == asset).collect();
    match do_asset.len() {
        0 => {
            return Err(ErroArtefato::AssetAusente {
                nome: asset.to_string(),
            });
        }
        1 => {}
        n => {
            return Err(ErroArtefato::AssetAmbiguo {
                nome: asset.to_string(),
                ocorrencias: n,
            });
        }
    }
    let principal = do_asset[0];

    let checksum = nome_checksum(asset);
    let do_checksum: Vec<&Asset> = assets.iter().filter(|a| a.name == checksum).collect();
    match do_checksum.len() {
        0 => return Err(ErroArtefato::ChecksumAusente { nome: checksum }),
        1 => {}
        n => {
            return Err(ErroArtefato::AssetAmbiguo {
                nome: checksum,
                ocorrencias: n,
            });
        }
    }
    let digest = do_checksum[0];

    for a in [principal, digest] {
        if !url_oficial(&a.url, tag, &a.name) {
            return Err(ErroArtefato::UrlNaoOficial { url: a.url.clone() });
        }
    }

    Ok(Escolha {
        asset: asset.to_string(),
        url_asset: principal.url.clone(),
        url_checksum: digest.url.clone(),
    })
}

/// Extrai o digest de um arquivo `.sha256` publicado por `sha256sum`.
///
/// O release publica exatamente uma linha (`<hex>  <nome>`). Aceitamos o
/// separador de modo binário (`*nome`) e caixa alta, mas recusamos mais de
/// uma linha: um arquivo com vários hashes não descreve este artefato.
pub fn le_checksum(texto: &str, asset_esperado: &str) -> Result<String, ErroArtefato> {
    let linhas: Vec<&str> = texto
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();

    if linhas.len() != 1 {
        return Err(ErroArtefato::ChecksumFormato {
            detalhe: format!("esperada 1 linha, encontradas {}", linhas.len()),
        });
    }

    let mut campos = linhas[0].split_whitespace();
    let (Some(hash), Some(nome)) = (campos.next(), campos.next()) else {
        return Err(ErroArtefato::ChecksumFormato {
            detalhe: "faltam o hash ou o nome do arquivo".to_string(),
        });
    };
    if campos.next().is_some() {
        return Err(ErroArtefato::ChecksumFormato {
            detalhe: "colunas demais na linha do checksum".to_string(),
        });
    }

    let nome = nome.strip_prefix('*').unwrap_or(nome);
    if nome != asset_esperado {
        return Err(ErroArtefato::ChecksumDeOutroAsset {
            esperado: asset_esperado.to_string(),
            encontrado: nome.to_string(),
        });
    }

    if hash.len() != 64 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(ErroArtefato::ChecksumFormato {
            detalhe: format!("hash com {} caracteres (esperado 64 hex)", hash.len()),
        });
    }

    Ok(hash.to_ascii_lowercase())
}

/// O conteúdo baixado corresponde ao digest publicado?
///
/// O digest calculado entra pronto (a casca usa o mesmo `ring` do updater),
/// então esta comparação não depende de crate de hash nova no núcleo.
pub fn conferir_integridade(esperado: &str, calculado: &str) -> Result<(), ErroArtefato> {
    if esperado.eq_ignore_ascii_case(calculado) {
        Ok(())
    } else {
        Err(ErroArtefato::DigestDivergente {
            esperado: esperado.to_ascii_lowercase(),
            calculado: calculado.to_ascii_lowercase(),
        })
    }
}
