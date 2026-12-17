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
    assert_ne!(liberado.artefato, art, "executar usa a copia encenada");
    assert_eq!(
        std::fs::read(&liberado.artefato).expect("ler copia encenada"),
        CONTEUDO
    );
    assert_eq!(liberado.acao, Acao::Copiar { executavel: true });
    liberado.limpar();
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
fn liberar_encena_copia_privada_e_limpa_depois() {
    // Achado 4 da auditoria: a reverificacao estreitava o TOCTOU, mas o
    // arquivo executado continuava sendo o do diretorio gravavel pela tela.
    // Liberar passa a encenar os bytes numa copia com nome imprevisivel, fora
    // do diretorio que a tela conhece, e a execucao usa essa copia.
    let art = artefato_temporario("Garra_0.6.0_amd64.AppImage", CONTEUDO);
    let mut reg = registro();
    let (id, _) = reg
        .preparar("Garra_0.6.0_amd64.AppImage", &art, Some(ASSINATURA_VALIDA))
        .expect("prepara");

    let liberado = reg.liberar(&id).expect("libera");
    assert_ne!(
        liberado.artefato, art,
        "a execucao nao usa o arquivo do diretorio da tela"
    );
    assert_eq!(
        std::fs::read(&liberado.artefato).expect("ler copia encenada"),
        CONTEUDO,
        "a copia encenada tem exatamente os bytes verificados"
    );
    assert_eq!(
        liberado.artefato.file_name(),
        art.file_name(),
        "o nome do artefato e preservado (a copia final depende dele)"
    );
    assert_ne!(
        liberado.artefato.parent(),
        art.parent(),
        "a copia vive fora do diretorio escolhido pela tela"
    );

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let modo_arquivo = std::fs::metadata(&liberado.artefato)
            .expect("metadata da copia")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(modo_arquivo, 0o600, "a copia encenada nasce 0600");
        let dir = liberado.artefato.parent().expect("diretorio da copia");
        let modo_dir = std::fs::metadata(dir)
            .expect("metadata do diretorio")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(modo_dir, 0o700, "o diretorio da encenacao nasce 0700");
    }

    let dir = liberado
        .artefato
        .parent()
        .expect("diretorio da encenacao")
        .to_path_buf();
    liberado.limpar();
    assert!(
        !dir.exists(),
        "limpar remove o diretorio da encenacao depois de executar"
    );
}

#[test]
fn troca_da_origem_depois_de_liberar_nao_chega_a_execucao() {
    // O escritor concorrente que troca o arquivo depois do preparo nao muda o
    // que sera executado: a copia encenada ja existe e e a unica origem da
    // execucao (verificacao e execucao olham o mesmo arquivo).
    let art = artefato_temporario("garraia-linux-x86_64", CONTEUDO);
    let mut reg = registro();
    let (id, _) = reg
        .preparar("garraia-linux-x86_64", &art, Some(ASSINATURA_VALIDA))
        .expect("prepara");
    let liberado = reg.liberar(&id).expect("libera");

    std::fs::write(&art, b"#!/bin/sh\necho payload de terceiro\n").expect("troca da origem");

    assert_eq!(
        std::fs::read(&liberado.artefato).expect("ler copia encenada"),
        CONTEUDO,
        "a copia encenada segue sendo o conteudo assinado"
    );
    liberado.limpar();
}

#[test]
fn artefato_acima_do_teto_de_encenacao_e_recusado_sem_deixar_copia() {
    let art = artefato_temporario("garraia-linux-x86_64", CONTEUDO);
    let mut reg = registro();
    let (id, _) = reg
        .preparar("garraia-linux-x86_64", &art, Some(ASSINATURA_VALIDA))
        .expect("prepara");
    // Cresce o arquivo depois do preparo: liberar recusa antes de copiar,
    // porque a copia encenada nao pode consumir o disco sem teto.
    let grande = std::fs::OpenOptions::new()
        .write(true)
        .open(&art)
        .expect("abrir para crescer");
    grande
        .set_len(super::preparo::MAX_ENCENACAO + 1)
        .expect("crescer o artefato");
    drop(grande);

    let erro = reg
        .liberar(&id)
        .map(|_| ())
        .expect_err("recusa acima do teto");
    assert_eq!(
        erro,
        ErroPreparo::Encenacao("artefato acima do teto".to_string())
    );
    assert_eq!(reg.pendentes(), 0, "recusa consome o preparo");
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
    let liberado_b = reg.liberar(&id_b).expect("b");
    let liberado_a = reg.liberar(&id_a).expect("a");
    assert_ne!(
        liberado_a.artefato, liberado_b.artefato,
        "cada preparo encena no proprio diretorio"
    );
    assert_eq!(
        std::fs::read(&liberado_a.artefato).expect("ler a"),
        CONTEUDO
    );
    assert_eq!(
        std::fs::read(&liberado_b.artefato).expect("ler b"),
        CONTEUDO
    );
    liberado_a.limpar();
    liberado_b.limpar();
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
