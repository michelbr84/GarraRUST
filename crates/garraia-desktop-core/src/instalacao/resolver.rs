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
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};

/// O pedido pronto para a casca.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PedidoOficial {
    /// Nome do asset (superfície de compatibilidade do `garra update`).
    pub asset: String,
    /// URL canônica do artefato na release oficial.
    pub url: String,
    /// Digest sha256 publicado, em minúsculas.
    pub sha256: String,
    /// Tamanho em bytes — positivo, senão não vira pedido.
    pub total: u64,
    /// URL canônica do `.sig` Minisign, quando a release o publica.
    ///
    /// `None` significa que a release não traz assinatura para este asset: o
    /// download ainda pode ser feito, mas a instalação será recusada pelo
    /// passo autenticado até o pipeline publicá-la.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assinatura_url: Option<String>,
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
    let manifesto = ler_manifesto(manifesto_json)?;
    pedido_de(&manifesto, checksum_texto, nome)
}

fn ler_manifesto(manifesto_json: &str) -> Result<Manifesto, ErroArtefato> {
    serde_json::from_str(manifesto_json).map_err(|e| ErroArtefato::ManifestoInvalido {
        detalhe: e.to_string(),
    })
}

fn assets_do_manifesto(manifesto: &Manifesto) -> Vec<Asset> {
    manifesto
        .assets
        .iter()
        .map(|a| Asset {
            name: a.name.clone(),
            url: a.browser_download_url.clone(),
        })
        .collect()
}

/// Escolha (asset + `.sha256` irmão) e pedido final a partir de um manifesto
/// já lido. Separado para a via de rede reaproveitar exatamente a mesma
/// validação da via pura.
fn pedido_de(
    manifesto: &Manifesto,
    checksum_texto: &str,
    nome: &str,
) -> Result<PedidoOficial, ErroArtefato> {
    let escolha = artefato::selecionar(&assets_do_manifesto(manifesto), &manifesto.tag_name, nome)?;
    let sha256 = artefato::le_checksum(checksum_texto, nome)?;
    let assinatura_url = artefato::selecionar_assinatura(
        &assets_do_manifesto(manifesto),
        &manifesto.tag_name,
        nome,
    )?;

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
        assinatura_url,
    })
}

/// Confere que o preparo pedido pela tela é **o** pedido resolvido (#2085,
/// revisão do #2191, achados 1 e 2).
///
/// O resolver é a única autoridade sobre asset e tag: a tela recebe o pedido e
/// devolve o nome do asset junto com (opcionalmente) a URL do `.sig`. Sem esta
/// conferência, um script da tela apontava o preparo para o asset de uma tag
/// **antiga** com o `.sig` dela — assinado de verdade — e o `.sig` era buscado
/// com a política de redirect padrão, sem teto de tamanho.
///
/// Regras, todas por igualdade (nada de prefixo):
/// - o asset tem de ser exatamente o do pedido;
/// - `assinatura_url` ausente é aceita: a casca usa a URL do próprio pedido;
/// - `assinatura_url` presente só passa se for **igual** à do pedido — inclusive
///   a recusa quando a release não publica assinatura (`None`).
pub fn confere_pedido(
    pedido: &PedidoOficial,
    asset: &str,
    assinatura_url: Option<&str>,
) -> Result<(), ErroArtefato> {
    if asset != pedido.asset {
        return Err(ErroArtefato::AssetDeOutroPedido {
            esperado: pedido.asset.clone(),
            recebido: asset.to_string(),
        });
    }
    match (pedido.assinatura_url.as_deref(), assinatura_url) {
        (None, None) | (Some(_), None) => Ok(()),
        (esperado, recebido) if esperado == recebido => Ok(()),
        (esperado, recebido) => Err(ErroArtefato::AssinaturaDeOutroPedido {
            esperado: esperado.map(str::to_string),
            recebido: recebido.map(str::to_string),
        }),
    }
}

/// O que a tela mandou para `setup_download_iniciar` (#2085, revisão do #2191,
/// achado 5). Nada aqui é usado como veio: serve só de conferência.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadDaTela<'a> {
    pub url: &'a str,
    pub parcial: &'a Path,
    pub destino: &'a Path,
    pub total: u64,
    /// Ausente é aceito: o checksum usado é sempre o do pedido.
    pub sha256: Option<&'a str>,
}

/// O download que a casca pode executar: todos os campos saem do pedido
/// resolvido e da raiz gravada nas escolhas, nunca da webview.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadConferido {
    pub url: String,
    pub parcial: PathBuf,
    pub destino: PathBuf,
    pub total: u64,
    /// Sempre presente: sem checksum o transporte publicaria bytes não
    /// conferidos.
    pub sha256: String,
}

fn de_outro_pedido(
    campo: &'static str,
    esperado: impl Into<String>,
    recebido: impl Into<String>,
) -> ErroArtefato {
    ErroArtefato::DownloadDeOutroPedido {
        campo,
        esperado: esperado.into(),
        recebido: recebido.into(),
    }
}

/// Onde o artefato do pedido é publicado: `<programa>/<asset>`.
///
/// `programa` é a raiz que as escolhas gravadas no disco trazem — lida pelo
/// Rust, não repassada pela tela. Raiz relativa é recusada (dependeria do cwd)
/// e o nome do asset tem de ser um único componente normal: ele vem da tabela
/// fixa de [`artefato::nome_asset`], mas a regra não fica à mercê dela.
pub fn destino_do_pedido(pedido: &PedidoOficial, programa: &Path) -> Result<PathBuf, ErroArtefato> {
    if !programa.is_absolute() {
        return Err(de_outro_pedido(
            "programa",
            "caminho absoluto",
            programa.display().to_string(),
        ));
    }
    let mut partes = Path::new(&pedido.asset).components();
    match (partes.next(), partes.next()) {
        (Some(Component::Normal(_)), None) => Ok(programa.join(&pedido.asset)),
        _ => Err(de_outro_pedido(
            "asset",
            "nome de arquivo simples",
            pedido.asset.clone(),
        )),
    }
}

/// O parcial é o irmão `.part` do destino — o mesmo nome que a tela monta e o
/// único que a retomada procura.
fn parcial_de(destino: &Path) -> PathBuf {
    let mut nome = destino.as_os_str().to_os_string();
    nome.push(".part");
    PathBuf::from(nome)
}

/// Confere o download pedido pela tela contra **o** pedido resolvido (#2085,
/// revisão do #2191, achado 5).
///
/// Antes, `setup_download_iniciar` montava o pedido de transporte com
/// `url`/`parcial`/`destino`/`total`/`sha256` da webview. A URL já tinha de ser
/// da release oficial, mas um script da tela ainda escolhia a tag (versão
/// antiga), omitia o checksum (o transporte publica sem conferir) e apontava
/// `destino`/`parcial` para qualquer caminho gravável pelo usuário — pasta de
/// inicialização automática, por exemplo — com um nome à escolha.
///
/// Regras, todas por igualdade:
/// - `url` e `total` são os do pedido;
/// - `sha256`, se veio, é o do pedido; o devolvido é **sempre** o do pedido;
/// - `destino` é `<programa>/<asset>` e `parcial` é `destino` + `.part`.
///
/// Caminhos são comparados por componente ([`Path`]), sem resolver `..` nem
/// links: grafias equivalentes do separador passam, travessia não.
pub fn confere_download(
    pedido: &PedidoOficial,
    programa: &Path,
    tela: &DownloadDaTela<'_>,
) -> Result<DownloadConferido, ErroArtefato> {
    if tela.url != pedido.url {
        return Err(de_outro_pedido("url", pedido.url.clone(), tela.url));
    }
    if tela.total != pedido.total {
        return Err(de_outro_pedido(
            "total",
            pedido.total.to_string(),
            tela.total.to_string(),
        ));
    }
    if let Some(sha256) = tela.sha256
        && sha256 != pedido.sha256
    {
        return Err(de_outro_pedido("sha256", pedido.sha256.clone(), sha256));
    }
    let destino = destino_do_pedido(pedido, programa)?;
    if tela.destino != destino {
        return Err(de_outro_pedido(
            "destino",
            destino.display().to_string(),
            tela.destino.display().to_string(),
        ));
    }
    let parcial = parcial_de(&destino);
    if tela.parcial != parcial {
        return Err(de_outro_pedido(
            "parcial",
            parcial.display().to_string(),
            tela.parcial.display().to_string(),
        ));
    }
    Ok(DownloadConferido {
        url: pedido.url.clone(),
        parcial,
        destino,
        total: pedido.total,
        sha256: pedido.sha256.clone(),
    })
}

/// Confere que o artefato a preparar é o arquivo que o download publicou
/// (`<programa>/<asset>`) e devolve o caminho derivado pelo Rust. Sem isto a
/// tela apontava o preparo para qualquer arquivo legível com o nome certo.
pub fn confere_artefato(
    pedido: &PedidoOficial,
    programa: &Path,
    artefato: &Path,
) -> Result<PathBuf, ErroArtefato> {
    let esperado = destino_do_pedido(pedido, programa)?;
    if artefato != esperado {
        return Err(de_outro_pedido(
            "artefato",
            esperado.display().to_string(),
            artefato.display().to_string(),
        ));
    }
    Ok(esperado)
}

/// A rede que a casca fornece (#2085, S93).
///
/// O core não abre socket: ele pede o manifesto publicado e o texto do
/// `.sha256` irmão do asset já escolhido. Quem implementa garante que a URL
/// pedida é exatamente `url` — a escolha canônica é feita aqui, não lá.
pub trait FonteRelease {
    /// JSON do manifesto da release estável mais recente.
    fn manifesto(&self) -> Result<String, String>;
    /// Texto do `.sha256` na URL canônica informada.
    fn checksum(&self, url: &str) -> Result<String, String>;
}

/// Falhas da resolução pela rede: a etapa que falhou fica nomeada, para a
/// tela não tratar "CDN fora" igual a "release sem asset".
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ErroResolve {
    /// O documento em si foi recusado (plataforma, manifesto, asset, URL, tamanho).
    #[error(transparent)]
    Artefato(#[from] ErroArtefato),
    /// O manifesto não chegou.
    #[error("release manifest could not be fetched: {detalhe}")]
    ManifestoInacessivel { detalhe: String },
    /// O `.sha256` não chegou. Sem ele não há integridade, então nada é baixado.
    #[error("checksum file could not be fetched: {detalhe}")]
    ChecksumInacessivel { detalhe: String },
}

/// Resolve o pedido consultando a rede pela [`FonteRelease`] injetada.
///
/// A plataforma é conferida antes de qualquer I/O: um host sem asset
/// publicado não gasta rede. Depois do manifesto, o checksum é buscado na URL
/// canônica do `.sha256` irmão que [`artefato::selecionar`] aprovou.
pub fn resolver_da_rede(
    fonte: &dyn FonteRelease,
    os: &str,
    arch: &str,
) -> Result<PedidoOficial, ErroResolve> {
    let nome = artefato::nome_asset(os, arch)?;
    let manifesto_json = fonte
        .manifesto()
        .map_err(|detalhe| ErroResolve::ManifestoInacessivel { detalhe })?;
    let manifesto = ler_manifesto(&manifesto_json)?;
    let escolha =
        artefato::selecionar(&assets_do_manifesto(&manifesto), &manifesto.tag_name, nome)?;
    let checksum_texto = fonte
        .checksum(&escolha.url_checksum)
        .map_err(|detalhe| ErroResolve::ChecksumInacessivel { detalhe })?;
    pedido_de(&manifesto, &checksum_texto, nome).map_err(ErroResolve::from)
}
