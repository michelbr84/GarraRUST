//! Testes da troca do binário que preserva o anterior (#2085, S02).
//!
//! A cópia de instalação (`executor_sistema`) escreve por cima do destino com
//! `std::fs::copy`: numa atualização isso apaga o binário em uso antes de o
//! novo existir inteiro, e o rollback (`recuperacao`) nunca vê
//! `binario_anterior = true` porque não há anterior guardado. A troca aqui é a
//! peça que a issue #2085 exige — "falha parcial mantém a versão anterior
//! utilizável" — com o novo arquivo verificado **antes** de mexer no alvo.

use super::troca::{ErroTroca, ResultadoTroca, aplicar};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

static SEQ: AtomicU32 = AtomicU32::new(0);

fn base_teste(nome: &str) -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("garra-troca-{}-{}-{}", std::process::id(), n, nome));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("base do teste");
    dir
}

fn binario(caminho: &Path, bytes: &[u8]) {
    std::fs::write(caminho, bytes).expect("binario de fixture");
}

fn guardado_de(alvo: &Path) -> PathBuf {
    alvo.with_file_name("garraia.anterior")
}

#[test]
fn primeira_instalacao_grava_o_binario_sem_anterior() {
    let base = base_teste("primeira");
    let origem = base.join("artefato");
    binario(&origem, b"binario novo 0.6.0");
    let alvo = base.join("garraia");
    let guardado = guardado_de(&alvo);

    match aplicar(&origem, &alvo, &guardado).expect("primeira instalação") {
        ResultadoTroca::Instalado { troca } => {
            assert!(!troca.anterior_preservado, "não havia binário anterior");
        }
        ResultadoTroca::Substituido { .. } => panic!("primeira instalação não substitui"),
    }
    assert_eq!(std::fs::read(&alvo).expect("alvo"), b"binario novo 0.6.0");
    assert!(
        !guardado.exists(),
        "sem anterior não se cria um guardado vazio"
    );
}

#[test]
fn substitui_e_preserva_o_anterior() {
    let base = base_teste("substitui");
    let origem = base.join("artefato");
    binario(&origem, b"binario novo 0.6.0");
    let alvo = base.join("garraia");
    binario(&alvo, b"binario antigo 0.5.4");
    let guardado = guardado_de(&alvo);

    match aplicar(&origem, &alvo, &guardado).expect("substituição") {
        ResultadoTroca::Substituido { troca } => {
            assert!(
                troca.anterior_preservado,
                "o anterior tem de ficar guardado"
            );
            assert_eq!(troca.guardado, Some(guardado.clone()));
        }
        ResultadoTroca::Instalado { .. } => panic!("havia binário anterior"),
    }
    assert_eq!(std::fs::read(&alvo).expect("alvo"), b"binario novo 0.6.0");
    assert_eq!(
        std::fs::read(&guardado).expect("guardado"),
        b"binario antigo 0.5.4",
        "o rollback só repõe o binário anterior se ele estiver guardado"
    );
    assert!(
        !alvo.with_file_name("garraia.novo").exists(),
        "o arquivo de trabalho não sobra depois da troca"
    );
}

#[test]
fn resto_de_tentativa_anterior_recusa_sem_tocar_no_alvo() {
    let base = base_teste("resto");
    let origem = base.join("artefato");
    binario(&origem, b"binario novo");
    let alvo = base.join("garraia");
    binario(&alvo, b"binario antigo");
    binario(
        &alvo.with_file_name("garraia.novo"),
        b"resto de copia anterior",
    );

    let erro = aplicar(&origem, &alvo, &guardado_de(&alvo)).expect_err("resto recusa");
    assert!(
        matches!(erro, ErroTroca::RestoDeTentativa(_)),
        "erro esperado: resto de tentativa, veio {erro:?}"
    );
    assert_eq!(
        std::fs::read(&alvo).expect("alvo"),
        b"binario antigo",
        "recusa não pode ter mexido no binário em uso"
    );
}

#[test]
fn guardado_ocupado_recusa_em_vez_de_perder_o_ponto_de_retorno() {
    let base = base_teste("guardado");
    let origem = base.join("artefato");
    binario(&origem, b"binario novo");
    let alvo = base.join("garraia");
    binario(&alvo, b"binario antigo");
    let guardado = guardado_de(&alvo);
    binario(&guardado, b"anterior de uma tentativa que ninguem conferiu");

    let erro = aplicar(&origem, &alvo, &guardado).expect_err("guardado ocupado recusa");
    assert!(
        matches!(erro, ErroTroca::GuardadoOcupado(_)),
        "erro esperado: guardado ocupado, veio {erro:?}"
    );
    assert_eq!(std::fs::read(&alvo).expect("alvo"), b"binario antigo");
    assert_eq!(
        std::fs::read(&guardado).expect("guardado"),
        b"anterior de uma tentativa que ninguem conferiu",
        "o ponto de retorno antigo não é sobrescrito"
    );
}

#[test]
fn origem_symlink_recusa() {
    let base = base_teste("origem-symlink");
    let real = base.join("real");
    binario(&real, b"binario novo");
    let origem = base.join("artefato");
    let alvo = base.join("garraia");
    binario(&alvo, b"binario antigo");

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&real, &origem).expect("symlink de fixture");
        let erro = aplicar(&origem, &alvo, &guardado_de(&alvo)).expect_err("symlink recusa");
        assert!(
            matches!(erro, ErroTroca::OrigemInvalida(_)),
            "erro esperado: origem inválida, veio {erro:?}"
        );
        assert_eq!(std::fs::read(&alvo).expect("alvo"), b"binario antigo");
    }
    #[cfg(not(unix))]
    {
        // Sem links simbólicos no volume do teste: o caso fica para o gate físico.
        let _ = (&real, &origem, &alvo);
    }
}

#[test]
fn destino_symlink_recusa() {
    let base = base_teste("destino-symlink");
    let origem = base.join("artefato");
    binario(&origem, b"binario novo");
    let real = base.join("real");
    binario(&real, b"binario antigo");
    let alvo = base.join("garraia");

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&real, &alvo).expect("symlink de fixture");
        let erro = aplicar(&origem, &alvo, &guardado_de(&alvo)).expect_err("symlink recusa");
        assert!(
            matches!(erro, ErroTroca::DestinoInvalido(_)),
            "erro esperado: destino inválido, veio {erro:?}"
        );
        assert_eq!(
            std::fs::read(&real).expect("real"),
            b"binario antigo",
            "a troca não pode ter escrito através do symlink"
        );
    }
    #[cfg(not(unix))]
    {
        // Sem links simbólicos no volume do teste: o caso fica para o gate físico.
        let _ = (&origem, &real, &alvo);
    }
}

#[test]
fn origem_vazia_ou_ausente_recusa() {
    let base = base_teste("origem-vazia");
    let alvo = base.join("garraia");
    binario(&alvo, b"binario antigo");
    let vazia = base.join("vazio");
    binario(&vazia, b"");

    for origem in [vazia.clone(), base.join("nunca-existiu")] {
        let erro = aplicar(&origem, &alvo, &guardado_de(&alvo)).expect_err("origem recusa");
        assert!(
            matches!(erro, ErroTroca::OrigemInvalida(_)),
            "origem {:?} devia recusar, veio {erro:?}",
            origem
        );
    }
    assert_eq!(std::fs::read(&alvo).expect("alvo"), b"binario antigo");
}

#[test]
fn guardado_com_o_mesmo_caminho_do_alvo_recusa() {
    let base = base_teste("superpostos");
    let origem = base.join("artefato");
    binario(&origem, b"binario novo");
    let alvo = base.join("garraia");
    binario(&alvo, b"binario antigo");

    let erro = aplicar(&origem, &alvo, &alvo).expect_err("caminhos iguais recusam");
    assert!(
        matches!(erro, ErroTroca::Superpostos),
        "erro esperado: caminhos superpostos, veio {erro:?}"
    );
    assert_eq!(std::fs::read(&alvo).expect("alvo"), b"binario antigo");
}
