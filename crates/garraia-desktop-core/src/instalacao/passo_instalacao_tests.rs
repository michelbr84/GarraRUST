//! Testes do passo de instalação (#2085, S98).
//!
//! O pedido resolvido traz `asset`, `url_asset` e (quando publicada)
//! `assinatura_url`. Para decidir *como* instalar falta ligar três coisas que a
//! issue exige juntas: o formato do artefato (origem), o escopo que ele aceita
//! e a assinatura publicada. Sem a ligação, a casca teria de adivinhar formato
//! e escopo — e adivinhar escopo é pedir senha onde não precisa ou executar
//! onde não pode.

use super::Origem;
use super::aplicacao::{Acao, Escopo};
use super::aplicacao_autenticada::ErroInstalacao;
use super::passo_instalacao::*;
use std::path::PathBuf;

/// Chave pública de teste — a mesma dos vetores de `assinatura_tests`.
const CHAVE_TESTE: &str = "RWQBAgMEBQYHCMbKzSh6spGgyFFERCc8ZLuwVQQVizjpTGWrcI4Xj9e5";

/// Conteúdo do artefato do vetor (o `.sig` abaixo assina exatamente estes bytes).
const CONTEUDO: &[u8] = b"conteudo do artefato oficial\n";

const ASSINATURA_VALIDA: &str = "untrusted comment: signature from minisign secret key\n\
RUQBAgMEBQYHCE1GAomXp8hTKOh3AgLaSAS/fYOB0Jp3gQYpYNYGrN2SZ2jnlyFL9EwnmxDmDOY3gxPD+qBga5c1XOdfhFVtmwo=\n\
\ntrusted comment: timestamp:1700000000\tfile:garraia-linux-x86_64\tprehashed\n\
rzMk6jebzGki448npIpSmQ84Kj8+E8IcnaJKHKqrCZvsQ+K2VrxMlSIgYVb1Fum4q1s6NQs5dDZ60OdUeV6jDg==";

fn artefato_temporario(nome: &str, conteudo: &[u8]) -> PathBuf {
    // Diretório único por chamada: dois testes que usam o mesmo nome de asset
    // não podem compartilhar o caminho e corromper um ao outro.
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let dir = std::env::temp_dir().join(format!(
        "garra-passo-inst-{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).expect("criar diretorio de teste");
    let caminho = dir.join(nome);
    std::fs::write(&caminho, conteudo).expect("gravar artefato de teste");
    caminho
}

#[test]
fn asset_deb_vira_origem_deb_e_escopo_sistema() {
    // A tabela de assets publicada é fechada; .deb só instala por máquina.
    assert_eq!(origem_do_asset("garra_0.6.0_amd64.deb"), Ok(Origem::Deb));
    assert_eq!(escopo_para(Origem::Deb), Escopo::Sistema);
}

#[test]
fn asset_rpm_vira_origem_rpm_e_escopo_sistema() {
    assert_eq!(origem_do_asset("garra-0.6.0.x86_64.rpm"), Ok(Origem::Rpm));
    assert_eq!(escopo_para(Origem::Rpm), Escopo::Sistema);
}

#[test]
fn asset_appimage_vira_origem_appimage_e_escopo_usuario() {
    assert_eq!(
        origem_do_asset("Garra_0.6.0_amd64.AppImage"),
        Ok(Origem::AppImage)
    );
    assert_eq!(escopo_para(Origem::AppImage), Escopo::Usuario);
}

#[test]
fn asset_dmg_msi_e_exe_tem_origem_propria() {
    assert_eq!(origem_do_asset("Garra_0.6.0_aarch64.dmg"), Ok(Origem::Dmg));
    assert_eq!(
        origem_do_asset("Garra_0.6.0_x64_en-US.msi"),
        Ok(Origem::Msi)
    );
    // O instalador NSIS dos assets oficiais termina em `-setup.exe`.
    assert_eq!(
        origem_do_asset("Garra_0.6.0_x64-setup.exe"),
        Ok(Origem::Nsis)
    );
    assert_eq!(escopo_para(Origem::Msi), Escopo::Sistema);
    assert_eq!(escopo_para(Origem::Nsis), Escopo::Usuario);
}

#[test]
fn binario_sem_extensao_da_release_e_instalacao_direta() {
    // `garraia-linux-x86_64` é o asset que o resolver escolhe no Linux.
    assert_eq!(
        origem_do_asset("garraia-linux-x86_64"),
        Ok(Origem::InstalacaoDireta)
    );
    assert_eq!(escopo_para(Origem::InstalacaoDireta), Escopo::Usuario);
}

#[test]
fn asset_desconhecido_e_recusa_explicita() {
    // Não adivinhar formato: um nome fora da convenção não vira `deb` nem
    // `AppImage` "por parecer".
    let erro = origem_do_asset("garra-setup-notes.txt").unwrap_err();
    assert!(
        matches!(erro, ErroPasso::FormatoDesconhecido(ref a) if a == "garra-setup-notes.txt"),
        "erro inesperado: {erro:?}"
    );
    let erro = origem_do_asset("").unwrap_err();
    assert!(matches!(erro, ErroPasso::FormatoDesconhecido(_)));
}

#[test]
fn assinatura_valida_do_asset_deb_planeja_dpkg_com_elevacao() {
    let art = artefato_temporario("Garra_0.6.0_amd64.deb", CONTEUDO);
    let acao = preparar_com_chave(
        "Garra_0.6.0_amd64.deb",
        &art,
        Some(ASSINATURA_VALIDA),
        CHAVE_TESTE,
    )
    .expect("assinatura real e formato conhecido planejam a acao");
    match acao {
        Acao::Rodar {
            programa,
            argumentos,
            eleva,
        } => {
            assert_eq!(programa, "dpkg");
            assert_eq!(argumentos.len(), 2);
            assert!(eleva, "deb por maquina eleva");
        }
        outro => panic!("acao inesperada: {outro:?}"),
    }
}

#[test]
fn asset_appimage_assinado_planeja_copia_de_usuario() {
    let art = artefato_temporario("Garra_0.6.0_amd64.AppImage", CONTEUDO);
    let acao = preparar_com_chave(
        "Garra_0.6.0_amd64.AppImage",
        &art,
        Some(ASSINATURA_VALIDA),
        CHAVE_TESTE,
    )
    .expect("AppImage assinado e copia de usuario");
    assert_eq!(acao, Acao::Copiar { executavel: true });
    assert!(!acao.eleva());
}

#[test]
fn sem_assinatura_nao_ha_acao_mesmo_com_formato_conhecido() {
    // O caso real do `garraia-linux-x86_64` hoje: formato ok, release sem .sig.
    let art = artefato_temporario("garraia-linux-x86_64", CONTEUDO);
    let erro = preparar_com_chave("garraia-linux-x86_64", &art, None, CHAVE_TESTE)
        .expect_err("sem .sig nao se executa");
    assert!(
        matches!(
            erro,
            ErroPasso::Instalacao(ErroInstalacao::AssinaturaAusente)
        ),
        "erro inesperado: {erro:?}"
    );
}

#[test]
fn formato_desconhecido_para_antes_de_olhar_a_assinatura() {
    let art = artefato_temporario("notas.txt", CONTEUDO);
    let erro = preparar_com_chave("notas.txt", &art, None, CHAVE_TESTE)
        .expect_err("formato fora da convencao nao vira acao");
    assert!(
        matches!(erro, ErroPasso::FormatoDesconhecido(_)),
        "erro inesperado: {erro:?}"
    );
}

#[test]
fn assinatura_de_outro_artefato_e_recusada() {
    let art = artefato_temporario("Garra_0.6.0_amd64.deb", b"outro conteudo\n");
    let erro = preparar_com_chave(
        "Garra_0.6.0_amd64.deb",
        &art,
        Some(ASSINATURA_VALIDA),
        CHAVE_TESTE,
    )
    .expect_err("assinatura de outro conteudo nao vale");
    assert!(
        matches!(erro, ErroPasso::Instalacao(ErroInstalacao::Assinatura(_))),
        "erro inesperado: {erro:?}"
    );
}
