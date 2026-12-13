//! Testes do contrato de artefato oficial (#2085, S02).
//!
//! O que se prova aqui é o que impede executar um binário vindo de fora da
//! release oficial: tabela de nomes (superfície de compatibilidade), URL
//! canônica, unicidade do asset e do `.sha256` irmão, e o digest.

use super::artefato::{
    Asset, ErroArtefato, conferir_integridade, le_checksum, nome_asset, nome_assinatura,
    nome_checksum, selecionar, selecionar_assinatura, tag_valida, url_de_release_oficial,
    url_oficial,
};

const TAG: &str = "v0.6.0";
const ASSET: &str = "garraia-linux-x86_64";

fn url(tag: &str, asset: &str) -> String {
    format!("https://github.com/michelbr84/GarraRUST/releases/download/{tag}/{asset}")
}

fn conjunto(tag: &str, asset: &str) -> Vec<Asset> {
    vec![
        Asset {
            name: asset.to_string(),
            url: url(tag, asset),
        },
        Asset {
            name: nome_checksum(asset),
            url: url(tag, &nome_checksum(asset)),
        },
    ]
}

// Regra 15 do CLAUDE.md: estes nomes são superfície de compatibilidade.
// Renomear qualquer um quebra `garra update` de toda instalação em campo —
// por isso a tabela mora no núcleo, que a CLI e o Setup consultam.
#[test]
fn nomes_de_asset_sao_superficie_de_compatibilidade() {
    let esperado = [
        (("linux", "x86_64"), "garraia-linux-x86_64"),
        (("linux", "aarch64"), "garraia-linux-aarch64"),
        (("macos", "x86_64"), "garraia-macos-x86_64"),
        (("macos", "aarch64"), "garraia-macos-aarch64"),
        (("windows", "x86_64"), "garraia-windows-x86_64.exe"),
        (("windows", "aarch64"), "garraia-windows-aarch64.exe"),
        (("android", "aarch64"), "garraia-android-aarch64"),
    ];
    for ((os, arch), nome) in esperado {
        assert_eq!(nome_asset(os, arch).unwrap(), nome, "{os}/{arch}");
    }
}

#[test]
fn plataforma_nao_suportada_falha_sem_adivinhar() {
    for (os, arch) in [
        ("freebsd", "x86_64"),
        ("linux", "riscv64"),
        ("windows", "x86"),
    ] {
        let erro = nome_asset(os, arch).unwrap_err();
        // A mensagem continua sendo a que o `garra update` publica hoje.
        assert!(
            erro.to_string().contains("unsupported platform"),
            "{os}/{arch}: {erro}"
        );
        assert!(matches!(erro, ErroArtefato::PlataformaNaoSuportada { .. }));
    }
}

#[test]
fn checksum_vizinho_acrescenta_sha256_ao_nome_completo() {
    assert_eq!(
        nome_checksum("garraia-windows-aarch64.exe"),
        "garraia-windows-aarch64.exe.sha256"
    );
}

#[test]
fn tag_aceita_so_o_alfabeto_de_versao() {
    for boa in ["v0.6.0", "v0.5.4-rc5", "v0.6.0_1", "v0.6.0.1"] {
        assert!(tag_valida(boa), "{boa} deveria ser aceita");
    }
    for ruim in [
        "",
        "v0.6.0/../../evil",
        "v0.6.0 evil",
        "v0.6.0\noutra",
        "v0.6.0?x=1",
        "v0.6.0#frag",
        "v0.6.0%2f",
        "https://evil",
    ] {
        assert!(!tag_valida(ruim), "{ruim:?} deveria ser recusada");
    }
}

#[test]
fn url_canonica_da_release_e_oficial() {
    assert!(url_oficial(&url(TAG, ASSET), TAG, ASSET));
}

#[test]
fn url_de_outro_host_falha_mesmo_com_nome_e_caminho_certos() {
    let variantes = [
        format!("http://github.com/michelbr84/GarraRUST/releases/download/{TAG}/{ASSET}"),
        format!("https://github.com.evil/michelbr84/GarraRUST/releases/download/{TAG}/{ASSET}"),
        format!("https://usuario@github.com/michelbr84/GarraRUST/releases/download/{TAG}/{ASSET}"),
        format!("https://github.com:444/michelbr84/GarraRUST/releases/download/{TAG}/{ASSET}"),
        format!("https://raw.githubusercontent.com/michelbr84/GarraRUST/{TAG}/{ASSET}"),
        format!("https://github.com/michelbr84/GarraRUST/releases/download/{TAG}/{ASSET}/extra"),
        format!("https://github.com/michelbr84/GarraRUST/releases/download/{TAG}/{ASSET}?x=1"),
    ];
    for u in variantes {
        assert!(!url_oficial(&u, TAG, ASSET), "{u} não é oficial");
    }
}

#[test]
fn url_de_outro_repositorio_ou_outro_asset_falha() {
    let outro_repo =
        format!("https://github.com/atacante/GarraRUST/releases/download/{TAG}/{ASSET}");
    let outro_asset = format!(
        "https://github.com/michelbr84/GarraRUST/releases/download/{TAG}/garraia-linux-aarch64"
    );
    assert!(!url_oficial(&outro_repo, TAG, ASSET));
    assert!(!url_oficial(&outro_asset, TAG, ASSET));
    // Mesmo asset, tag de outra release: o par (tag, asset) tem de casar.
    assert!(!url_oficial(&url("v0.5.4", ASSET), TAG, ASSET));
}

#[test]
fn selecionar_devolve_asset_e_checksum_da_release() {
    let escolha = selecionar(&conjunto(TAG, ASSET), TAG, ASSET).unwrap();
    assert_eq!(escolha.asset, ASSET);
    assert_eq!(escolha.url_asset, url(TAG, ASSET));
    assert_eq!(escolha.url_checksum, url(TAG, &nome_checksum(ASSET)));
}

#[test]
fn selecionar_recusa_release_sem_o_asset_da_plataforma() {
    let assets = vec![Asset {
        name: "garraia-linux-aarch64".into(),
        url: url(TAG, "garraia-linux-aarch64"),
    }];
    let erro = selecionar(&assets, TAG, ASSET).unwrap_err();
    assert!(
        matches!(&erro, ErroArtefato::AssetAusente { nome } if nome == ASSET),
        "{erro}"
    );
}

#[test]
fn selecionar_recusa_asset_duplicado_em_vez_de_escolher_um() {
    let mut assets = conjunto(TAG, ASSET);
    assets.push(Asset {
        name: ASSET.into(),
        url: url(TAG, ASSET),
    });
    let erro = selecionar(&assets, TAG, ASSET).unwrap_err();
    assert!(matches!(
        erro,
        ErroArtefato::AssetAmbiguo { ocorrencias: 2, .. }
    ));
}

#[test]
fn selecionar_recusa_release_sem_checksum_irmao() {
    let assets = vec![Asset {
        name: ASSET.into(),
        url: url(TAG, ASSET),
    }];
    let erro = selecionar(&assets, TAG, ASSET).unwrap_err();
    assert!(
        matches!(erro, ErroArtefato::ChecksumAusente { .. }),
        "{erro}"
    );
    // O checksum de OUTRO asset não serve de irmão.
    let mut errados = assets;
    errados.push(Asset {
        name: nome_checksum("garraia-linux-aarch64"),
        url: url(TAG, &nome_checksum("garraia-linux-aarch64")),
    });
    let erro = selecionar(&errados, TAG, ASSET).unwrap_err();
    assert!(
        matches!(erro, ErroArtefato::ChecksumAusente { .. }),
        "{erro}"
    );
}

#[test]
fn selecionar_recusa_asset_apontando_para_fora_da_release_oficial() {
    let mut assets = conjunto(TAG, ASSET);
    assets[0].url = format!("https://evil.example/garraia/{ASSET}");
    let erro = selecionar(&assets, TAG, ASSET).unwrap_err();
    assert!(
        matches!(&erro, ErroArtefato::UrlNaoOficial { url } if url.contains("evil.example")),
        "{erro}"
    );
    // O checksum também precisa ser oficial: um par válido não absolve o outro.
    let mut assets = conjunto(TAG, ASSET);
    assets[1].url = format!("https://evil.example/garraia/{}.sha256", ASSET);
    let erro = selecionar(&assets, TAG, ASSET).unwrap_err();
    assert!(matches!(erro, ErroArtefato::UrlNaoOficial { .. }), "{erro}");
}

#[test]
fn le_checksum_aceita_linha_unica_e_normaliza_para_minusculas() {
    let hex = "a".repeat(64).to_uppercase();
    let texto = format!("{hex}  {ASSET}\n");
    assert_eq!(le_checksum(&texto, ASSET).unwrap(), "a".repeat(64));
    // Formato de modo binário do sha256sum (`*nome`) também é aceito.
    let bin = format!("{} *{ASSET}", "b".repeat(64));
    assert_eq!(le_checksum(&bin, ASSET).unwrap(), "b".repeat(64));
}

#[test]
fn le_checksum_recusa_arquivo_com_mais_de_um_asset() {
    let texto = format!(
        "{}  {ASSET}\n{}  garraia-linux-aarch64\n",
        "c".repeat(64),
        "d".repeat(64)
    );
    let erro = le_checksum(&texto, ASSET).unwrap_err();
    assert!(
        matches!(erro, ErroArtefato::ChecksumFormato { .. }),
        "{erro}"
    );
}

#[test]
fn le_checksum_recusa_hash_de_outro_asset() {
    let texto = format!("{}  garraia-linux-aarch64\n", "e".repeat(64));
    let erro = le_checksum(&texto, ASSET).unwrap_err();
    assert!(
        matches!(&erro, ErroArtefato::ChecksumDeOutroAsset { encontrado, .. } if encontrado == "garraia-linux-aarch64"),
        "{erro}"
    );
}

#[test]
fn le_checksum_recusa_hash_curto_ou_nao_hex() {
    for ruim in [
        format!("{}  {ASSET}", "f".repeat(63)),
        format!("{}  {ASSET}", "f".repeat(65)),
        format!("{}  {ASSET}", "z".repeat(64)),
        "f".repeat(64),
        String::new(),
        "\n\n".to_string(),
    ] {
        let erro = le_checksum(&ruim, ASSET).unwrap_err();
        assert!(
            matches!(erro, ErroArtefato::ChecksumFormato { .. }),
            "{ruim:?} → {erro}"
        );
    }
}

// ── Assinatura publicada (#2085, S97) ─────────────────────────────────────
//
// O `.sha256` prova que os bytes chegaram iguais ao manifesto; não prova
// quem publicou. A assinatura Minisign entra no pedido de download para que a
// casca a busque junto do artefato, e só uma URL da release oficial pode
// apontar para ela.

#[test]
fn nome_de_assinatura_e_o_asset_mais_ponto_sig() {
    assert_eq!(
        nome_assinatura("garraia-linux-x86_64"),
        "garraia-linux-x86_64.sig"
    );
}

#[test]
fn assinatura_publicada_vira_url_oficial() {
    let mut assets = conjunto(TAG, ASSET);
    let sig = nome_assinatura(ASSET);
    assets.push(Asset {
        name: sig.clone(),
        url: url(TAG, &sig),
    });
    let encontrada = selecionar_assinatura(&assets, TAG, ASSET).expect("assinatura valida");
    assert_eq!(encontrada, Some(url(TAG, &sig)));
}

#[test]
fn release_sem_assinatura_devolve_none_em_vez_de_falhar() {
    let assets = conjunto(TAG, ASSET);
    assert_eq!(
        selecionar_assinatura(&assets, TAG, ASSET).expect("ausencia nao e erro aqui"),
        None,
        "a recusa acontece no passo de instalar; o download pode ser decidido antes"
    );
}

#[test]
fn assinatura_fora_da_release_oficial_falha() {
    let mut assets = conjunto(TAG, ASSET);
    assets.push(Asset {
        name: nome_assinatura(ASSET),
        url: "https://evil.example/garraia-linux-x86_64.sig".to_string(),
    });
    let erro = selecionar_assinatura(&assets, TAG, ASSET).expect_err("host estranho");
    assert!(matches!(erro, ErroArtefato::UrlNaoOficial { .. }), "{erro}");
}

#[test]
fn assinatura_duplicada_falha_em_vez_de_escolher() {
    let mut assets = conjunto(TAG, ASSET);
    let sig = nome_assinatura(ASSET);
    for _ in 0..2 {
        assets.push(Asset {
            name: sig.clone(),
            url: url(TAG, &sig),
        });
    }
    let erro = selecionar_assinatura(&assets, TAG, ASSET).expect_err("dois .sig iguais");
    assert!(matches!(erro, ErroArtefato::AssetAmbiguo { .. }), "{erro}");
}

#[test]
fn conferir_integridade_aceita_igual_e_recusa_diferente() {
    let hex = "a".repeat(64);
    assert!(conferir_integridade(&hex, &hex.to_uppercase()).is_ok());
    let erro = conferir_integridade(&hex, &"b".repeat(64)).unwrap_err();
    assert!(
        matches!(&erro, ErroArtefato::DigestDivergente { esperado, calculado }
            if esperado == &hex && calculado == &"b".repeat(64)),
        "{erro}"
    );
}

#[test]
fn url_de_release_oficial_aceita_so_asset_da_release() {
    // Revisão de segurança do #2191: url e assinatura_url chegam pela tela.
    assert!(url_de_release_oficial(&url(TAG, ASSET)));
    assert!(url_de_release_oficial(&url(TAG, &format!("{ASSET}.sig"))));
    for u in [
        "https://github.com/michelbr84/GarraRUST/releases/download/v0.6.0".to_string(),
        "https://github.com/michelbr84/GarraRUST/releases/download/v0.6.0/".to_string(),
        "https://github.com/michelbr84/GarraRUST/releases/download/v0.6.0/a/b".to_string(),
        "https://github.com/michelbr84/GarraRUST/releases/download/../x/a".to_string(),
        "https://github.com/michelbr84/GarraRUST/releases/download/v0.6.0/..".to_string(),
        "https://github.com/michelbr84/GarraRUST/releases/download/v0.6.0/a?x=1".to_string(),
        "https://github.com/michelbr84/GarraRUST/releases/download/v0.6.0/a#f".to_string(),
        "https://github.com/michelbr84/GarraRUST.evil/releases/download/v0.6.0/a".to_string(),
        "https://evil@github.com/michelbr84/GarraRUST/releases/download/v0.6.0/a".to_string(),
        "http://github.com/michelbr84/GarraRUST/releases/download/v0.6.0/a".to_string(),
        "https://169.254.169.254/latest/meta-data".to_string(),
        String::new(),
    ] {
        assert!(!url_de_release_oficial(&u), "{u} nao e oficial");
    }
}
