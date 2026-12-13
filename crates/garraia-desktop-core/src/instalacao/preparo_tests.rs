//! Testes do preparo vinculado (#2085, revisão de segurança do #2191).
//!
//! A auditoria do PR achou que `setup_instalacao_executar` desserializava a
//! `Acao` (programa + argumentos) **da webview** e a executava: qualquer script
//! da página rodaria `/bin/sh -c …`. A correção é que a tela nunca mais entrega
//! a ação — só o identificador de um preparo que o Rust guardou depois de
//! provar a assinatura, e que é revalidado sobre os bytes em disco no momento
//! de executar.

use super::aplicacao::Acao;
use super::aplicacao_autenticada::ErroInstalacao;
use super::assinatura::ErroAssinatura;
use super::passo_instalacao::ErroPasso;
use super::preparo::*;
use std::path::PathBuf;

/// Mesmos vetores de `passo_instalacao_tests`/`assinatura_tests`.
const CHAVE_TESTE: &str = "RWQBAgMEBQYHCMbKzSh6spGgyFFERCc8ZLuwVQQVizjpTGWrcI4Xj9e5";
const CONTEUDO: &[u8] = b"conteudo do artefato oficial\n";
const ASSINATURA_VALIDA: &str = "untrusted comment: signature from minisign secret key\n\
RUQBAgMEBQYHCE1GAomXp8hTKOh3AgLaSAS/fYOB0Jp3gQYpYNYGrN2SZ2jnlyFL9EwnmxDmDOY3gxPD+qBga5c1XOdfhFVtmwo=\n\
\ntrusted comment: timestamp:1700000000\tfile:garraia-linux-x86_64\tprehashed\n\
rzMk6jebzGki448npIpSmQ84Kj8+E8IcnaJKHKqrCZvsQ+K2VrxMlSIgYVb1Fum4q1s6NQs5dDZ60OdUeV6jDg==";

fn artefato_temporario(nome: &str, conteudo: &[u8]) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let dir = std::env::temp_dir().join(format!(
        "garra-preparo-{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).expect("criar diretorio de teste");
    let caminho = dir.join(nome);
    std::fs::write(&caminho, conteudo).expect("gravar artefato de teste");
    caminho
}

fn registro() -> RegistroPreparos {
    RegistroPreparos::com_chave(CHAVE_TESTE)
}

#[test]
fn preparo_assinado_devolve_id_e_a_acao_que_sera_executada() {
    let art = artefato_temporario("Garra_0.6.0_amd64.AppImage", CONTEUDO);
    let mut reg = registro();
    let (id, acao) = reg
        .preparar("Garra_0.6.0_amd64.AppImage", &art, Some(ASSINATURA_VALIDA))
        .expect("assinatura valida prepara");
    assert!(!id.is_empty());
    assert_eq!(acao, Acao::Copiar { executavel: true });

    let liberado = reg.liberar(&id).expect("preparo existente libera");
    assert_eq!(liberado.artefato, art);
    assert_eq!(liberado.acao, Acao::Copiar { executavel: true });
}

#[test]
fn sem_assinatura_nao_registra_preparo() {
    let art = artefato_temporario("garraia-linux-x86_64", CONTEUDO);
    let mut reg = registro();
    let erro = reg
        .preparar("garraia-linux-x86_64", &art, None)
        .expect_err("sem .sig nao prepara");
    assert_eq!(
        erro,
        ErroPreparo::Passo(ErroPasso::Instalacao(ErroInstalacao::AssinaturaAusente))
    );
    assert_eq!(reg.pendentes(), 0, "recusa nao deixa preparo para executar");
}

#[test]
fn id_desconhecido_e_recusado() {
    // A tela (ou um script nela) nao consegue inventar uma execucao: so existe
    // o que o Rust preparou.
    let mut reg = registro();
    assert_eq!(
        reg.liberar("preparo-forjado").map(|_| ()),
        Err(ErroPreparo::Desconhecido)
    );
}

#[test]
fn preparo_e_de_uso_unico() {
    let art = artefato_temporario("garraia-linux-x86_64", CONTEUDO);
    let mut reg = registro();
    let (id, _) = reg
        .preparar("garraia-linux-x86_64", &art, Some(ASSINATURA_VALIDA))
        .expect("prepara");
    reg.liberar(&id).expect("primeiro uso");
    assert_eq!(
        reg.liberar(&id).map(|_| ()),
        Err(ErroPreparo::Desconhecido),
        "o mesmo preparo nao executa duas vezes"
    );
}

#[test]
fn arquivo_trocado_depois_do_preparo_e_recusado() {
    // TOCTOU: a assinatura foi conferida num comando e o arquivo seria
    // executado em outro, num diretorio gravavel pelo usuario. Liberar
    // reverifica os bytes em disco.
    let art = artefato_temporario("garraia-linux-x86_64", CONTEUDO);
    let mut reg = registro();
    let (id, _) = reg
        .preparar("garraia-linux-x86_64", &art, Some(ASSINATURA_VALIDA))
        .expect("prepara");
    std::fs::write(&art, b"#!/bin/sh\necho payload de terceiro\n").expect("troca");
    let erro = reg.liberar(&id).map(|_| ()).expect_err("bytes trocados");
    assert_eq!(
        erro,
        ErroPreparo::Passo(ErroPasso::Instalacao(ErroInstalacao::Assinatura(
            ErroAssinatura::NaoConfere
        )))
    );
    assert_eq!(
        reg.liberar(&id).map(|_| ()),
        Err(ErroPreparo::Desconhecido),
        "preparo recusado tambem e consumido"
    );
}

#[test]
fn ids_de_preparos_distintos_nao_colidem() {
    let a = artefato_temporario("garraia-linux-x86_64", CONTEUDO);
    let b = artefato_temporario("garraia-linux-x86_64", CONTEUDO);
    let mut reg = registro();
    let (id_a, _) = reg
        .preparar("garraia-linux-x86_64", &a, Some(ASSINATURA_VALIDA))
        .expect("a");
    let (id_b, _) = reg
        .preparar("garraia-linux-x86_64", &b, Some(ASSINATURA_VALIDA))
        .expect("b");
    assert_ne!(id_a, id_b);
    assert_eq!(reg.liberar(&id_b).expect("b").artefato, b);
    assert_eq!(reg.liberar(&id_a).expect("a").artefato, a);
}

#[test]
fn registro_de_produto_nao_aceita_a_chave_de_teste() {
    // A via de produto usa a chave fixa do produto: uma assinatura valida
    // para outra chave nao prepara nada.
    let art = artefato_temporario("garraia-linux-x86_64", CONTEUDO);
    let mut reg = RegistroPreparos::default();
    assert!(
        reg.preparar("garraia-linux-x86_64", &art, Some(ASSINATURA_VALIDA))
            .is_err()
    );
    assert_eq!(reg.pendentes(), 0);
}
