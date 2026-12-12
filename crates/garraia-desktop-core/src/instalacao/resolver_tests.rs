//! Testes da resolução do pedido de download a partir do manifesto da
//! release (#2085, S02).
//!
//! O manifesto chega pela rede e é entrada não confiável; o que se prova aqui
//! é que só a combinação (asset da plataforma + `.sha256` irmão + URL canônica
//! + tamanho positivo) vira pedido, e que qualquer ambiguidade aborta.

use super::resolver::*;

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
        }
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
