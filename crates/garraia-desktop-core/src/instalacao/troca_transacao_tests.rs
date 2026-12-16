//! Testes da troca que registra a transação (#2085, S02).
//!
//! A troca ([`super::troca`]) sabe substituir o binário preservando o anterior,
//! e a transação ([`super::execucao::Transacao`]) sabe quando a troca pode
//! acontecer. Separadas, a casca escolhe a ordem e erra nos dois sentidos:
//!
//! - registra a troca antes de tentar e, quando a substituição é recusada, o
//!   rollback ([`super::rollback_plano`]) vê `foi_trocada = true` e reverte uma
//!   instalação que ninguém trocou;
//! - substitui o binário e não registra: `foi_trocada = false`, o rollback
//!   devolve `NadaARestaurar` depois de uma troca real, e a confirmação
//!   (`confirmar`) reprova por ordem.
//!
//! Os testes abaixo fixam a ordem única: conferir, trocar, registrar.

use super::atualizacao::Atualizacao;
use super::execucao::{ErroExecucao, ManifestoBackup, ResultadoMigracao};
use super::preservacao::{Item, Retrato};
use super::troca::ErroTroca;
use super::troca_transacao::{ErroTrocaTransacao, aplicar};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

static SEQ: AtomicU32 = AtomicU32::new(0);

fn base_teste(nome: &str) -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "garra-troca-transacao-{}-{}-{}",
        std::process::id(),
        n,
        nome
    ));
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

const ANTIGO: &[u8] = b"binario antigo 0.5.4";
const NOVO: &[u8] = b"binario novo 0.6.0";

fn retrato_completo() -> Retrato {
    let mut r = Retrato::novo();
    for (item, valor) in [
        (Item::Nome, "garra"),
        (Item::Prompt, "p1"),
        (Item::Idioma, "pt"),
        (Item::Credenciais, "k1"),
        (Item::Canais, "tg"),
        (Item::Dados, "db1"),
        (Item::Modelos, "local"),
        (Item::Permissoes, "always"),
    ] {
        r.definir(item, valor);
    }
    r
}

fn manifesto() -> ManifestoBackup {
    ManifestoBackup {
        arquivos: 12,
        bytes: 4096,
        sha256_manifesto: "9f2c".into(),
    }
}

/// Atualização aberta, opcionalmente com backup registrado.
fn atualizacao(dados_exigem_migracao: bool, com_backup: bool) -> Atualizacao {
    let mut a = Atualizacao::nova(
        "0.6.0",
        dados_exigem_migracao,
        false,
        retrato_completo(),
        Vec::new(),
    )
    .expect("retrato completo abre a atualizacao");
    if com_backup {
        a.registrar_backup(manifesto()).expect("backup valido");
    }
    a
}

#[test]
fn sem_backup_a_troca_e_recusada_sem_tocar_no_disco() {
    let base = base_teste("sem-backup");
    let origem = base.join("artefato");
    binario(&origem, NOVO);
    let alvo = base.join("garraia");
    binario(&alvo, ANTIGO);
    let guardado = guardado_de(&alvo);
    let mut a = atualizacao(false, false);

    match aplicar(&mut a, &origem, &alvo, &guardado) {
        Err(ErroTrocaTransacao::Liberacao(ErroExecucao::ForaDeOrdem { passo, .. })) => {
            assert_eq!(passo, "troca", "a recusa tem de nomear a troca");
        }
        outro => panic!("sem backup a troca tem de ser recusada, veio {outro:?}"),
    }
    assert_eq!(
        std::fs::read(&alvo).expect("alvo"),
        ANTIGO,
        "o alvo não pode ser tocado"
    );
    assert!(!guardado.exists(), "recusar não guarda nada");
    assert!(
        !alvo.with_file_name("garraia.novo").exists(),
        "recusar não copia trabalho"
    );
    assert!(!a.transacao().foi_trocada(), "recusar não registra troca");
}

#[test]
fn migracao_pendente_recusa_antes_de_tocar_no_disco() {
    let base = base_teste("migracao-pendente");
    let origem = base.join("artefato");
    binario(&origem, NOVO);
    let alvo = base.join("garraia");
    binario(&alvo, ANTIGO);
    let guardado = guardado_de(&alvo);
    let mut a = atualizacao(true, true);

    match aplicar(&mut a, &origem, &alvo, &guardado) {
        Err(ErroTrocaTransacao::Liberacao(erro)) => {
            assert_eq!(erro, ErroExecucao::MigracaoNaoValidada);
        }
        outro => panic!("migração pendente tem de recusar, veio {outro:?}"),
    }
    assert_eq!(
        std::fs::read(&alvo).expect("alvo"),
        ANTIGO,
        "o alvo não pode ser tocado"
    );

    a.registrar_migracao(ResultadoMigracao::NaoNecessaria)
        .expect("migração registrada");
    match aplicar(&mut a, &origem, &alvo, &guardado).expect("troca liberada depois da migração") {
        super::troca::ResultadoTroca::Substituido { troca } => {
            assert!(
                troca.anterior_preservado,
                "o anterior tem de ficar guardado"
            );
        }
        outro => panic!("havia binário: era substituição, veio {outro:?}"),
    }
    assert_eq!(std::fs::read(&alvo).expect("alvo"), NOVO);
    assert!(
        a.transacao().foi_trocada(),
        "troca feita tem de ficar registrada"
    );
}

#[test]
fn troca_feita_registra_a_transacao() {
    let base = base_teste("feita");
    let origem = base.join("artefato");
    binario(&origem, NOVO);
    let alvo = base.join("garraia");
    binario(&alvo, ANTIGO);
    let guardado = guardado_de(&alvo);
    let mut a = atualizacao(false, true);

    assert!(
        !a.transacao().foi_trocada(),
        "antes da troca nada está registrado"
    );
    let resultado = aplicar(&mut a, &origem, &alvo, &guardado).expect("troca liberada pelo backup");
    assert!(matches!(
        resultado,
        super::troca::ResultadoTroca::Substituido { .. }
    ));
    assert!(
        a.transacao().foi_trocada(),
        "trocar tem de registrar a troca"
    );
    assert_eq!(std::fs::read(&alvo).expect("alvo"), NOVO);
    assert_eq!(std::fs::read(&guardado).expect("guardado"), ANTIGO);
}

#[test]
fn troca_recusada_pelo_sistema_deixa_a_transacao_intacta() {
    let base = base_teste("recusada-sistema");
    let origem = base.join("artefato");
    binario(&origem, NOVO);
    let alvo = base.join("garraia");
    binario(&alvo, ANTIGO);
    let guardado = guardado_de(&alvo);
    // Resto de tentativa anterior: a troca recusa antes de copiar.
    binario(&alvo.with_file_name("garraia.novo"), b"resto");
    let mut a = atualizacao(false, true);

    match aplicar(&mut a, &origem, &alvo, &guardado) {
        Err(ErroTrocaTransacao::Troca(ErroTroca::RestoDeTentativa(_))) => {}
        outro => panic!("resto de tentativa tem de recusar, veio {outro:?}"),
    }
    assert_eq!(
        std::fs::read(&alvo).expect("alvo"),
        ANTIGO,
        "o alvo não pode ser tocado"
    );
    assert!(
        !a.transacao().foi_trocada(),
        "troca que não aconteceu não pode ficar registrada para o rollback"
    );
}

#[test]
fn troca_repetida_recusa_antes_de_copiar() {
    let base = base_teste("repetida");
    let origem = base.join("artefato");
    binario(&origem, NOVO);
    let alvo = base.join("garraia");
    binario(&alvo, ANTIGO);
    let guardado = guardado_de(&alvo);
    let mut a = atualizacao(false, true);

    aplicar(&mut a, &origem, &alvo, &guardado).expect("primeira troca");
    binario(&origem, b"terceira versao 0.6.1");

    assert_eq!(
        aplicar(&mut a, &origem, &alvo, &guardado),
        Err(ErroTrocaTransacao::TrocaRepetida)
    );
    assert_eq!(
        std::fs::read(&alvo).expect("alvo"),
        NOVO,
        "recusar a repetição não pode reescrever o alvo"
    );
    assert_eq!(std::fs::read(&guardado).expect("guardado"), ANTIGO);
}
