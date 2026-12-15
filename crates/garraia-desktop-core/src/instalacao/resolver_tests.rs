//! Testes da resolução do pedido de download a partir do manifesto da
//! release (#2085, S02).
//!
//! O manifesto chega pela rede e é entrada não confiável; o que se prova aqui
//! é que só a combinação (asset da plataforma + `.sha256` irmão + URL canônica
//! + tamanho positivo) vira pedido, e que qualquer ambiguidade aborta.

use super::resolver::*;
use crate::instalacao::artefato::ErroArtefato;

const TAG: &str = "v0.6.0";
const ASSET: &str = "garraia-linux-x86_64";
const HASH: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn manifesto(assets: &[(&str, &str, Option<u64>)]) -> String {
    let lista: Vec<String> = assets
        .iter()
        .map(|(nome, url, tamanho)| match tamanho {
            Some(t) => format!(r#"{{"name":"{nome}","browser_download_url":"{url}","size":{t}}}"#),
            None => format!(r#"{{"name":"{nome}","browser_download_url":"{url}"}}"#),
        })
        .collect();
    format!(r#"{{"tag_name":"{TAG}","assets":[{}]}}"#, lista.join(","))
}

fn url_do(nome: &str) -> String {
    format!("https://github.com/michelbr84/GarraRUST/releases/download/{TAG}/{nome}")
}

fn checksum_de(nome: &str) -> String {
    format!("{HASH}  {nome}\n")
}

fn manifesto_completo() -> String {
    manifesto(&[
        (ASSET, &url_do(ASSET), Some(12_345)),
        (
            "garraia-linux-x86_64.sha256",
            &url_do("garraia-linux-x86_64.sha256"),
            Some(80),
        ),
    ])
}

#[test]
fn manifesto_oficial_vira_pedido_completo() {
    let pedido = resolver(
        &manifesto_completo(),
        &checksum_de(ASSET),
        "linux",
        "x86_64",
    )
    .expect("manifesto oficial valido");
    assert_eq!(
        pedido,
        PedidoOficial {
            asset: ASSET.to_string(),
            url: url_do(ASSET),
            sha256: HASH.to_string(),
            total: 12_345,
            assinatura_url: None,
        }
    );
}

#[test]
fn pedido_carrega_a_url_da_assinatura_quando_a_release_publica() {
    let sig = format!("{ASSET}.sig");
    let com_sig = manifesto(&[
        (ASSET, &url_do(ASSET), Some(12_345)),
        (
            "garraia-linux-x86_64.sha256",
            &url_do("garraia-linux-x86_64.sha256"),
            Some(80),
        ),
        (&sig, &url_do(&sig), Some(300)),
    ]);
    let pedido =
        resolver(&com_sig, &checksum_de(ASSET), "linux", "x86_64").expect("assinatura publicada");
    assert_eq!(
        pedido.assinatura_url,
        Some(url_do(&sig)),
        "a casca precisa da URL canonica do .sig para baixa-lo junto do artefato"
    );
}

#[test]
fn assinatura_publicada_fora_da_release_oficial_falha() {
    let sig = format!("{ASSET}.sig");
    let adulterado = manifesto(&[
        (ASSET, &url_do(ASSET), Some(12_345)),
        (
            "garraia-linux-x86_64.sha256",
            &url_do("garraia-linux-x86_64.sha256"),
            Some(80),
        ),
        (
            &sig,
            "https://evil.example/garraia-linux-x86_64.sig",
            Some(300),
        ),
    ]);
    let erro = resolver(&adulterado, &checksum_de(ASSET), "linux", "x86_64")
        .expect_err("assinatura em host estranho");
    assert!(
        matches!(erro, super::artefato::ErroArtefato::UrlNaoOficial { .. }),
        "{erro:?}"
    );
}

#[test]
fn plataforma_sem_asset_publicado_falha_sem_adivinhar() {
    let erro = resolver(
        &manifesto_completo(),
        &checksum_de(ASSET),
        "plan9",
        "x86_64",
    )
    .expect_err("plataforma sem tabela");
    assert!(matches!(
        erro,
        super::artefato::ErroArtefato::PlataformaNaoSuportada { .. }
    ));
}

#[test]
fn asset_ausente_no_manifesto_falha() {
    let outro = manifesto(&[("outra-cousa", &url_do("outra-cousa"), Some(1))]);
    let erro = resolver(&outro, &checksum_de(ASSET), "linux", "x86_64").expect_err("sem o asset");
    assert!(matches!(
        erro,
        super::artefato::ErroArtefato::AssetAusente { .. }
    ));
}

#[test]
fn tamanho_ausente_nao_vira_pedido() {
    let sem_tamanho = manifesto(&[
        (ASSET, &url_do(ASSET), None),
        (
            "garraia-linux-x86_64.sha256",
            &url_do("garraia-linux-x86_64.sha256"),
            Some(80),
        ),
    ]);
    let erro = resolver(&sem_tamanho, &checksum_de(ASSET), "linux", "x86_64")
        .expect_err("sem tamanho nao ha progresso");
    assert!(matches!(
        erro,
        super::artefato::ErroArtefato::TamanhoAusente { .. }
    ));
}

#[test]
fn tamanho_zero_nao_vira_pedido() {
    let zero = manifesto(&[
        (ASSET, &url_do(ASSET), Some(0)),
        (
            "garraia-linux-x86_64.sha256",
            &url_do("garraia-linux-x86_64.sha256"),
            Some(80),
        ),
    ]);
    let erro = resolver(&zero, &checksum_de(ASSET), "linux", "x86_64").expect_err("total zero");
    assert!(matches!(
        erro,
        super::artefato::ErroArtefato::TamanhoAusente { .. }
    ));
}

#[test]
fn checksum_de_outro_arquivo_falha() {
    let erro = resolver(
        &manifesto_completo(),
        &checksum_de("outro-arquivo"),
        "linux",
        "x86_64",
    )
    .expect_err("checksum de outro asset");
    assert!(matches!(
        erro,
        super::artefato::ErroArtefato::ChecksumDeOutroAsset { .. }
    ));
}

#[test]
fn url_fora_da_release_oficial_falha() {
    let adulterado = manifesto(&[
        (ASSET, "https://evil.example/garraia-linux-x86_64", Some(10)),
        (
            "garraia-linux-x86_64.sha256",
            &url_do("garraia-linux-x86_64.sha256"),
            Some(80),
        ),
    ]);
    let erro =
        resolver(&adulterado, &checksum_de(ASSET), "linux", "x86_64").expect_err("host estranho");
    assert!(matches!(
        erro,
        super::artefato::ErroArtefato::UrlNaoOficial { .. }
    ));
}

#[test]
fn asset_duplicado_no_manifesto_falha() {
    let duplicado = manifesto(&[
        (ASSET, &url_do(ASSET), Some(10)),
        (ASSET, &url_do(ASSET), Some(11)),
        (
            "garraia-linux-x86_64.sha256",
            &url_do("garraia-linux-x86_64.sha256"),
            Some(80),
        ),
    ]);
    let erro = resolver(&duplicado, &checksum_de(ASSET), "linux", "x86_64")
        .expect_err("dois assets iguais");
    assert!(matches!(
        erro,
        super::artefato::ErroArtefato::AssetAmbiguo { .. }
    ));
}

#[test]
fn checksum_com_duas_linhas_falha() {
    let dois = format!("{HASH}  {ASSET}\n{HASH}  outro\n");
    let erro = resolver(&manifesto_completo(), &dois, "linux", "x86_64")
        .expect_err("dois hashes no arquivo");
    assert!(matches!(
        erro,
        super::artefato::ErroArtefato::ChecksumFormato { .. }
    ));
}

#[test]
fn json_quebrado_ou_sem_tag_falha_como_manifesto_invalido() {
    for texto in [
        "not json",
        r#"{"assets":[]}"#,
        r#"{"tag_name":"v0.6.0"}"#,
        r#"{"tag_name":"v0.6.0","assets":[{"name":"x"}]}"#,
    ] {
        let erro = resolver(texto, &checksum_de(ASSET), "linux", "x86_64")
            .expect_err("manifesto invalido");
        assert!(
            matches!(
                erro,
                super::artefato::ErroArtefato::ManifestoInvalido { .. }
            ),
            "esperado ManifestoInvalido para {texto}, veio {erro:?}"
        );
    }
}

// ── Fonte de rede (S93): a casca entrega texto, o core decide ──────────────

use std::cell::RefCell;

/// Fonte falsa: registra as URLs pedidas e devolve o que o teste mandar.
struct FonteFalsa {
    manifesto: Result<String, String>,
    checksum: Result<String, String>,
    urls: RefCell<Vec<String>>,
}

impl FonteFalsa {
    fn nova(manifesto: Result<String, String>, checksum: Result<String, String>) -> Self {
        Self {
            manifesto,
            checksum,
            urls: RefCell::new(Vec::new()),
        }
    }
}

impl FonteRelease for FonteFalsa {
    fn manifesto(&self) -> Result<String, String> {
        self.urls.borrow_mut().push("manifesto".to_string());
        self.manifesto.clone()
    }

    fn checksum(&self, url: &str) -> Result<String, String> {
        self.urls.borrow_mut().push(url.to_string());
        self.checksum.clone()
    }
}

#[test]
fn fonte_de_rede_entrega_o_mesmo_pedido_do_manifesto_local() {
    let fonte = FonteFalsa::nova(Ok(manifesto_completo()), Ok(checksum_de(ASSET)));
    let pedido = resolver_da_rede(&fonte, "linux", "x86_64").expect("manifesto oficial valido");
    assert_eq!(
        pedido,
        resolver(
            &manifesto_completo(),
            &checksum_de(ASSET),
            "linux",
            "x86_64"
        )
        .expect("mesmo pedido pela via pura")
    );
    assert_eq!(
        fonte.urls.borrow().as_slice(),
        &[
            "manifesto".to_string(),
            url_do("garraia-linux-x86_64.sha256")
        ],
        "o checksum tem de ser o irmao canonico do asset, pedido uma unica vez"
    );
}

#[test]
fn manifesto_inacessivel_nomeia_etapa_e_nao_pede_checksum() {
    let fonte = FonteFalsa::nova(Err("timeout do CDN".to_string()), Ok(checksum_de(ASSET)));
    let erro = resolver_da_rede(&fonte, "linux", "x86_64").expect_err("manifesto inacessivel");
    match erro {
        ErroResolve::ManifestoInacessivel { detalhe } => assert_eq!(detalhe, "timeout do CDN"),
        outro => panic!("esperado ManifestoInacessivel, veio {outro:?}"),
    }
    assert_eq!(
        fonte.urls.borrow().as_slice(),
        &["manifesto".to_string()],
        "sem manifesto nao ha asset escolhido: nenhum checksum pode ser buscado"
    );
}

#[test]
fn checksum_inacessivel_nomeia_etapa() {
    let fonte = FonteFalsa::nova(Ok(manifesto_completo()), Err("404 no .sha256".to_string()));
    let erro = resolver_da_rede(&fonte, "linux", "x86_64").expect_err("checksum inacessivel");
    match erro {
        ErroResolve::ChecksumInacessivel { detalhe } => assert_eq!(detalhe, "404 no .sha256"),
        outro => panic!("esperado ChecksumInacessivel, veio {outro:?}"),
    }
}

#[test]
fn plataforma_nao_suportada_falha_sem_tocar_a_rede() {
    let fonte = FonteFalsa::nova(Ok(manifesto_completo()), Ok(checksum_de(ASSET)));
    let erro = resolver_da_rede(&fonte, "solaris", "sparc").expect_err("plataforma sem asset");
    assert!(
        matches!(
            erro,
            ErroResolve::Artefato(super::artefato::ErroArtefato::PlataformaNaoSuportada { .. })
        ),
        "esperado PlataformaNaoSuportada, veio {erro:?}"
    );
    assert!(fonte.urls.borrow().is_empty());
}

// ── Amarração do pedido à tela (#2085, revisão do #2191, achados 1 e 2) ─────
//
// O pedido resolvido é a única fonte de asset e de URL do `.sig`: a tela não
// pode trocar a tag (instalar uma versão mais velha, assinada de verdade) nem
// apontar o `.sig` para outro pedido.

fn manifesto_com_sig() -> String {
    manifesto(&[
        (ASSET, &url_do(ASSET), Some(12_345)),
        (
            "garraia-linux-x86_64.sha256",
            &url_do("garraia-linux-x86_64.sha256"),
            Some(80),
        ),
        (
            "garraia-linux-x86_64.sig",
            &url_do("garraia-linux-x86_64.sig"),
            Some(320),
        ),
    ])
}

fn pedido_com_sig() -> PedidoOficial {
    resolver(&manifesto_com_sig(), &checksum_de(ASSET), "linux", "x86_64")
        .expect("manifesto oficial com .sig vira pedido")
}

fn url_do_em(tag: &str, nome: &str) -> String {
    format!("https://github.com/michelbr84/GarraRUST/releases/download/{tag}/{nome}")
}

#[test]
fn confere_pedido_aceita_o_asset_e_o_sig_do_proprio_pedido() {
    let pedido = pedido_com_sig();
    assert_eq!(
        confere_pedido(&pedido, ASSET, pedido.assinatura_url.as_deref()),
        Ok(())
    );
    // A tela pode omitir a URL: o pedido já a tem, e a casca deve usá-la.
    assert_eq!(confere_pedido(&pedido, ASSET, None), Ok(()));
}

#[test]
fn confere_pedido_recusa_asset_diferente_do_pedido() {
    let pedido = pedido_com_sig();
    let erro = confere_pedido(&pedido, "garraia-linux-x86_64.deb", None)
        .expect_err("asset de outro pedido nao passa");
    match erro {
        ErroArtefato::AssetDeOutroPedido { esperado, recebido } => {
            assert_eq!(esperado, ASSET);
            assert_eq!(recebido, "garraia-linux-x86_64.deb");
        }
        outro => panic!("esperado AssetDeOutroPedido, veio {outro:?}"),
    }
}

#[test]
fn confere_pedido_recusa_sig_de_tag_antiga() {
    let pedido = pedido_com_sig();
    let antiga = url_do_em("v0.5.4", "garraia-linux-x86_64.sig");
    let erro =
        confere_pedido(&pedido, ASSET, Some(&antiga)).expect_err("sig de outra tag nao passa");
    match erro {
        ErroArtefato::AssinaturaDeOutroPedido { esperado, recebido } => {
            assert_eq!(esperado.as_deref(), pedido.assinatura_url.as_deref());
            assert_eq!(recebido.as_deref(), Some(antiga.as_str()));
        }
        outro => panic!("esperado AssinaturaDeOutroPedido, veio {outro:?}"),
    }
}

#[test]
fn confere_pedido_recusa_sig_quando_a_release_nao_publica_um() {
    let pedido = resolver(
        &manifesto_completo(),
        &checksum_de(ASSET),
        "linux",
        "x86_64",
    )
    .expect("pedido sem .sig");
    assert_eq!(pedido.assinatura_url, None);
    let inventada = url_do_em(TAG, "garraia-linux-x86_64.sig");
    let erro = confere_pedido(&pedido, ASSET, Some(&inventada))
        .expect_err("release sem .sig nao aceita URL de assinatura");
    assert!(matches!(
        erro,
        ErroArtefato::AssinaturaDeOutroPedido { esperado: None, .. }
    ));
}
