//! Testes do passo de instalacao autenticado (#2085, S96).
//!
//! O criterio do Setup e "integridade **e autenticidade** antes de executar".
//! O `.sha256` do arquivo e' conferido no download; aqui a prova que falta e'
//! a assinatura Minisign: ela e' o que separa "os bytes chegaram inteiros" de
//! "os bytes foram publicados por nos". Sem ela, elevar privilegio para rodar
//! o artefato e' executar um binario de terceiro com o nome do produto.
//!
//! Vetores: mesma chave de teste de `assinatura_tests` (semente
//! `sha256("garra-setup-sig-test-vector")`, key id `0102030405060708`), para
//! que a verificacao positiva seja uma assinatura real e nao uma simulacao.

use super::Origem;
use super::aplicacao::{Acao, Escopo};
use super::aplicacao_autenticada::*;

use std::io::Write;
use std::path::{Path, PathBuf};

/// Chave publica de teste (identica a de `assinatura_tests`).
const CHAVE_TESTE: &str = "RWQBAgMEBQYHCMbKzSh6spGgyFFERCc8ZLuwVQQVizjpTGWrcI4Xj9e5";

/// Conteudo exato sobre o qual `ASSINATURA_VALIDA` foi produzida.
const CONTEUDO: &[u8] = b"conteudo do artefato oficial\n";

/// Assinatura valida (modo pre-hash) sobre `CONTEUDO`.
const ASSINATURA_VALIDA: &str = "untrusted comment: signature from minisign secret key\n\
RUQBAgMEBQYHCE1GAomXp8hTKOh3AgLaSAS/fYOB0Jp3gQYpYNYGrN2SZ2jnlyFL9EwnmxDmDOY3gxPD+qBga5c1XOdfhFVtmwo=\n\
\n\
trusted comment: timestamp:1700000000\tfile:garraia-linux-x86_64\tprehashed\n\
rzMk6jebzGki448npIpSmQ84Kj8+E8IcnaJKHKqrCZvsQ+K2VrxMlSIgYVb1Fum4q1s6NQs5dDZ60OdUeV6jDg==";

/// Assinatura da mesma chave sobre outro vetor (ELF com NULs): assinatura
/// real, conteudo diferente — o caso "assinatura de outro artefato".
const ASSINATURA_OUTRO_CONTEUDO: &str = "untrusted comment: signature from minisign secret key\n\
RUQBAgMEBQYHCL4BDedjmaS3ActshrpOAxUxpecuMjXN7cx/oLMMNDjxbW6fYUj4gOjjycSTZiwwk/aHb9NPEFM2ud67OM6KIAA=\n\
\n\
trusted comment: timestamp:1700000000\tfile:garraia-linux-x86_64\tprehashed\n\
GcQVL5CYQvGlwm6P6uNgHtOsIfz4YiJqNIS8XkZMzhdXJGwGd8q7D0jy4nmBxFsC/31qpqZBf6kRCQkiSvTYAA==";

fn unico(nome: &str) -> PathBuf {
    let mut p = std::env::temp_dir();
    p.push(format!(
        "garra-s96-{}-{}-{}",
        nome,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    p
}

/// Cria o artefato em disco com o conteudo dado; devolve o caminho.
fn artefato_com(conteudo: &[u8], extensao: &str) -> PathBuf {
    let mut p = unico("artefato");
    p.set_extension(extensao);
    let mut f = std::fs::File::create(&p).expect("criar artefato de teste");
    f.write_all(conteudo).expect("gravar artefato de teste");
    f.sync_all().ok();
    p
}

fn limpar(p: &Path) {
    let _ = std::fs::remove_file(p);
}

#[test]
fn deb_de_sistema_com_assinatura_valida_eleva() {
    let art = artefato_com(CONTEUDO, "deb");
    let acao = comando_autenticado_com_chave(
        Origem::Deb,
        &art,
        Escopo::Sistema,
        Some(ASSINATURA_VALIDA),
        CHAVE_TESTE,
    )
    .expect("assinatura real sobre os bytes do arquivo tem de autorizar");
    match acao {
        Acao::Rodar {
            programa,
            argumentos,
            eleva,
        } => {
            assert_eq!(programa, "dpkg");
            assert!(eleva, "deb por maquina grava em /usr: tem de elevar");
            assert_eq!(argumentos.len(), 2);
            assert_eq!(argumentos[1], art.to_string_lossy());
        }
        outra => panic!("esperado Rodar, veio {outra:?}"),
    }
    limpar(&art);
}

#[test]
fn sem_assinatura_nao_instala_nem_eleva() {
    let art = artefato_com(CONTEUDO, "deb");
    let erro = comando_autenticado_com_chave(Origem::Deb, &art, Escopo::Sistema, None, CHAVE_TESTE)
        .expect_err("sem prova de autoria nao ha instalacao");
    assert!(
        matches!(erro, ErroInstalacao::AssinaturaAusente),
        "erro tem de ser AssinaturaAusente, veio {erro:?}"
    );
    limpar(&art);
}

#[test]
fn assinatura_de_outro_conteudo_nao_autoriza_acao() {
    let art = artefato_com(CONTEUDO, "deb");
    let erro = comando_autenticado_com_chave(
        Origem::Deb,
        &art,
        Escopo::Sistema,
        Some(ASSINATURA_OUTRO_CONTEUDO),
        CHAVE_TESTE,
    )
    .expect_err("assinatura de outro artefato nao pode autorizar execucao");
    assert!(
        matches!(erro, ErroInstalacao::Assinatura(_)),
        "erro tem de vir da verificacao de assinatura, veio {erro:?}"
    );
    limpar(&art);
}

#[test]
fn arquivo_alterado_depois_de_assinado_e_recusado() {
    let mut conteudo = CONTEUDO.to_vec();
    conteudo.push(b'X');
    let art = artefato_com(&conteudo, "deb");
    let erro = comando_autenticado_com_chave(
        Origem::Deb,
        &art,
        Escopo::Sistema,
        Some(ASSINATURA_VALIDA),
        CHAVE_TESTE,
    )
    .expect_err("um byte extra tem de invalidar a assinatura");
    assert!(matches!(erro, ErroInstalacao::Assinatura(_)), "{erro:?}");
    limpar(&art);
}

#[test]
fn appimage_de_usuario_tambem_exige_assinatura() {
    let art = artefato_com(CONTEUDO, "AppImage");
    let sem =
        comando_autenticado_com_chave(Origem::AppImage, &art, Escopo::Usuario, None, CHAVE_TESTE)
            .expect_err("autenticidade nao depende de elevar");
    assert!(matches!(sem, ErroInstalacao::AssinaturaAusente), "{sem:?}");

    let acao = comando_autenticado_com_chave(
        Origem::AppImage,
        &art,
        Escopo::Usuario,
        Some(ASSINATURA_VALIDA),
        CHAVE_TESTE,
    )
    .expect("AppImage de usuario com assinatura real");
    assert!(
        matches!(acao, Acao::Copiar { executavel: true }),
        "{acao:?}"
    );
    limpar(&art);
}

#[test]
fn artefato_inexistente_falha_antes_de_qualquer_decisao() {
    let art = unico("nao-existe");
    let erro = comando_autenticado_com_chave(
        Origem::Deb,
        &art,
        Escopo::Sistema,
        Some(ASSINATURA_VALIDA),
        CHAVE_TESTE,
    )
    .expect_err("nao ha arquivo para verificar");
    assert!(matches!(erro, ErroInstalacao::Assinatura(_)), "{erro:?}");
}
