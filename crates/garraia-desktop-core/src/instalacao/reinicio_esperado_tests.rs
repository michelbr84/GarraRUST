//! Testes da fonte do `Esperado` da retomada (#2085, S02).
//!
//! [`super::conferencia_execucao::conferir`] e [`super::reinicio::decidir`]
//! recebem o esperado pronto — versão alvo e identidade. Montar isso na casca
//! por conta própria é onde nasce o erro: tela copia a versão do formulário
//! (não a da transação) e a identidade de um campo em memória (não a do disco),
//! e a conferência aprova a instalação errada ou reprova a certa.
//!
//! A fonte única é: versão **da transação trocada** + identidade **lida do
//! disco** por [`crate::instancia::identificar`]. Sem transação trocada não há
//! esperado (nada a conferir); pasta sem identidade não dá identidade.

use super::execucao::{ManifestoBackup, Transacao};
use super::reinicio_esperado::{ErroEsperado, esperado_da_transacao};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

static SEQ: AtomicU32 = AtomicU32::new(0);

fn base_teste(nome: &str) -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "garra-reinicio-esperado-{}-{}-{}",
        std::process::id(),
        n,
        nome
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("base do teste");
    dir
}

fn manifesto() -> ManifestoBackup {
    ManifestoBackup {
        arquivos: 3,
        bytes: 1024,
        sha256_manifesto: "ab12".into(),
    }
}

/// Transação já trocada (backup registrado e troca liberada).
fn transacao_trocada(versao: &str) -> Transacao {
    let mut t = Transacao::nova(versao, false, true);
    t.registrar_backup(manifesto()).expect("backup valido");
    t.trocar().expect("troca liberada");
    t
}

fn instalar_id(dir: &Path, id: &str) {
    std::fs::write(dir.join("instalacao.id"), id).expect("arquivo de identidade");
}

#[test]
fn esperado_vem_da_versao_da_transacao_e_da_identidade_do_disco() {
    let dir = base_teste("feliz");
    instalar_id(&dir, "abc12345");
    let t = transacao_trocada("0.6.0");

    let esperado = esperado_da_transacao(&t, &dir).expect("esperado computavel");

    assert_eq!(esperado.versao, "0.6.0", "a versao e a da transacao");
    assert_eq!(esperado.id, "abc12345", "a identidade e a do disco");
}

#[test]
fn transacao_nao_trocada_nao_produz_esperado() {
    let dir = base_teste("nao-trocada");
    instalar_id(&dir, "abc12345");
    let mut t = Transacao::nova("0.6.0", false, true);
    t.registrar_backup(manifesto()).expect("backup valido");

    assert_eq!(
        esperado_da_transacao(&t, &dir),
        Err(ErroEsperado::TrocaNaoRegistrada),
        "sem troca nao ha processo a conferir na versao alvo"
    );
}

#[test]
fn versao_alvo_em_branco_e_recusada() {
    let dir = base_teste("versao-branco");
    instalar_id(&dir, "abc12345");
    let t = transacao_trocada("   ");

    assert_eq!(
        esperado_da_transacao(&t, &dir),
        Err(ErroEsperado::VersaoAlvoAusente),
        "esperado em branco aprovaria qualquer relato"
    );
}

#[test]
fn pasta_nova_sem_identidade_nao_inventa_id() {
    let dir = base_teste("pasta-nova");
    let t = transacao_trocada("0.6.0");

    match esperado_da_transacao(&t, &dir) {
        Err(ErroEsperado::SemIdentidade { .. }) => {}
        outro => panic!("pasta nova nao da identidade, veio {outro:?}"),
    }
}

#[test]
fn pasta_legada_com_marcadores_nao_inventa_id() {
    let dir = base_teste("pasta-legada");
    std::fs::write(dir.join("config.yml"), "nome: x\n").expect("marcador legado");
    let t = transacao_trocada("0.6.0");

    match esperado_da_transacao(&t, &dir) {
        Err(ErroEsperado::SemIdentidade { .. }) => {}
        outro => panic!("pasta legada nao da identidade, veio {outro:?}"),
    }
}

#[test]
fn id_invalido_no_disco_e_erro_de_identidade() {
    let dir = base_teste("id-invalido");
    instalar_id(&dir, "curto");
    let t = transacao_trocada("0.6.0");

    match esperado_da_transacao(&t, &dir) {
        Err(ErroEsperado::Identidade(_)) => {}
        outro => panic!("id invalido tem de virar erro de identidade, veio {outro:?}"),
    }
}

#[test]
fn pasta_ausente_nao_vira_esperado() {
    let dir = base_teste("ausente");
    let faltando = dir.join("nao-existe");
    let t = transacao_trocada("0.6.0");

    match esperado_da_transacao(&t, &faltando) {
        Err(ErroEsperado::Identidade(_)) => {}
        outro => panic!("pasta ausente tem de virar erro de identidade, veio {outro:?}"),
    }
}

#[test]
fn esperado_computado_e_aceito_pela_conferencia_com_o_processo_certo() {
    let dir = base_teste("conferencia");
    instalar_id(&dir, "abc12345");
    let t = transacao_trocada("0.6.0");
    let esperado = esperado_da_transacao(&t, &dir).expect("esperado computavel");
    let observado = super::conferencia_execucao::Observado {
        versao: Some("0.6.0".into()),
        id: Some("abc12345".into()),
    };

    let confirmacao = super::conferencia_execucao::conferir(&esperado, &observado)
        .expect("processo com versao e identidade certas confirma");
    assert_eq!(confirmacao.versao, "0.6.0");
    assert_eq!(confirmacao.id, "abc12345");
}
