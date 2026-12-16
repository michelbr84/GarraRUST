//! Testes do backup verificado registrado na atualização (#2085, S02).
//!
//! O backup (#2294/`backup`) e a transação (`execucao`) existem separados.
//! Quem liga os dois é esta fatia: cria o backup, **mede** o que ficou no
//! disco e só registra na transação o manifesto que passou pela verificação.
//! Sem ela, `Transacao::registrar_backup` aceita um `ManifestoBackup` que a
//! casca "acha" que foi escrito — a troca seguiria sem ponto de retorno real.

use super::atualizacao::Atualizacao;
use super::atualizacao_backup::{
    ErroBackupAtualizacao, conferir_backup_registrado, registrar_backup_com,
    registrar_backup_verificado,
};
use super::backup::{self, ErroBackup};
use super::execucao::{EstadoTransacao, ManifestoBackup};
use super::preservacao::{Item, Retrato};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

static SEQ: AtomicU32 = AtomicU32::new(0);

fn base_teste(nome: &str) -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "garra-atualizacao-backup-{}-{}-{}",
        std::process::id(),
        n,
        nome
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("base do teste");
    dir
}

fn origem_com_dados(base: &Path) -> PathBuf {
    let origem = base.join("origem");
    std::fs::create_dir_all(origem.join("sub")).expect("origem");
    std::fs::write(origem.join("config.yml"), b"nome: Garra\nidioma: pt\n").expect("config");
    std::fs::write(
        origem.join("sub").join("historico.db"),
        b"SQLite format 3\0dados",
    )
    .expect("db");
    origem
}

const VALORES: [(Item, &str); 8] = [
    (Item::Nome, "garra"),
    (Item::Prompt, "p1"),
    (Item::Idioma, "pt"),
    (Item::Credenciais, "k1"),
    (Item::Canais, "tg"),
    (Item::Dados, "db1"),
    (Item::Modelos, "local"),
    (Item::Permissoes, "always"),
];

fn atualizacao_nova() -> Atualizacao {
    let mut r = Retrato::novo();
    for (item, valor) in VALORES {
        r.definir(item, valor);
    }
    Atualizacao::nova("0.6.0", false, false, r, Vec::new()).expect("retrato completo abre")
}

#[test]
fn backup_real_fica_verificado_e_registrado_na_atualizacao() {
    let base = base_teste("real");
    let origem = origem_com_dados(&base);
    let destino = base.join("backup");
    let mut a = atualizacao_nova();

    let registrado =
        registrar_backup_verificado(&mut a, &origem, &destino).expect("backup real verificavel");

    let medido = backup::verificar(&destino).expect("backup no disco continua verificavel");
    assert_eq!(registrado, medido);
    assert_eq!(registrado.arquivos, 2);
    let esperado = std::fs::read(origem.join("config.yml")).unwrap().len() as u64
        + std::fs::read(origem.join("sub").join("historico.db"))
            .unwrap()
            .len() as u64;
    assert_eq!(registrado.bytes, esperado);
    assert_eq!(a.transacao().estado(), EstadoTransacao::BackupFeito);
    assert_eq!(a.transacao().backup(), Some(&medido));
    // O backup registrado é o que libera a troca.
    a.trocar().expect("troca liberada pelo backup verificado");
    assert_eq!(a.transacao().estado(), EstadoTransacao::Trocada);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn verificacao_recusada_nao_registra_e_nao_deixa_backup_meio_feito() {
    let base = base_teste("recusa");
    let origem = origem_com_dados(&base);
    let destino = base.join("backup");
    let mut a = atualizacao_nova();

    let erro = registrar_backup_com(&mut a, &origem, &destino, |_| {
        Err(ErroBackup::ManifestoAlterado)
    })
    .expect_err("verificacao recusada nao pode registrar");

    assert!(matches!(
        erro,
        ErroBackupAtualizacao::Backup(ErroBackup::ManifestoAlterado)
    ));
    assert_eq!(a.transacao().estado(), EstadoTransacao::Iniciada);
    assert_eq!(a.transacao().backup(), None);
    assert!(
        !destino.exists(),
        "diretorio desta chamada nao pode sobrar como ponto de retorno falso"
    );
    // A recusa não envenena a próxima tentativa: o caminho foi liberado.
    registrar_backup_verificado(&mut a, &origem, &destino).expect("tentativa seguinte funciona");
    assert_eq!(a.transacao().estado(), EstadoTransacao::BackupFeito);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn manifesto_diferente_do_criado_recusa_sem_registrar() {
    let base = base_teste("divergente");
    let origem = origem_com_dados(&base);
    let destino = base.join("backup");
    let mut a = atualizacao_nova();

    let outro = ManifestoBackup {
        arquivos: 2,
        bytes: 40,
        sha256_manifesto: "0".repeat(64),
    };
    let erro = registrar_backup_com(&mut a, &origem, &destino, move |_| Ok(outro))
        .expect_err("manifesto medido diferente do criado nao registra");

    assert!(matches!(erro, ErroBackupAtualizacao::Divergente));
    assert_eq!(a.transacao().estado(), EstadoTransacao::Iniciada);
    assert_eq!(a.transacao().backup(), None);
    assert!(!destino.exists(), "copia divergente nao fica no disco");
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn origem_vazia_recusa_sem_criar_destino() {
    let base = base_teste("vazia");
    let origem = base.join("vazia");
    std::fs::create_dir_all(&origem).expect("origem");
    let destino = base.join("backup");
    let mut a = atualizacao_nova();

    let erro = registrar_backup_verificado(&mut a, &origem, &destino)
        .expect_err("origem sem arquivos nao forma backup");

    assert!(matches!(
        erro,
        ErroBackupAtualizacao::Backup(ErroBackup::Vazio)
    ));
    assert_eq!(a.transacao().estado(), EstadoTransacao::Iniciada);
    assert!(!destino.exists());
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn destino_ocupado_anterior_e_preservado_byte_a_byte() {
    let base = base_teste("ocupado");
    let origem = origem_com_dados(&base);
    let destino = base.join("backup");
    std::fs::create_dir_all(&destino).expect("backup anterior");
    std::fs::write(destino.join("anterior.txt"), b"ponto de retorno anterior").expect("anterior");
    let mut a = atualizacao_nova();

    let erro = registrar_backup_com(&mut a, &origem, &destino, |_| {
        panic!("nao deve verificar quando o destino ja existe")
    })
    .expect_err("destino existente recusa");

    assert!(matches!(
        erro,
        ErroBackupAtualizacao::Backup(ErroBackup::DestinoOcupado(_))
    ));
    assert_eq!(
        std::fs::read(destino.join("anterior.txt")).expect("anterior intacto"),
        b"ponto de retorno anterior"
    );
    assert_eq!(a.transacao().backup(), None);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn conferir_confirma_o_backup_registrado_que_continua_intacto() {
    let base = base_teste("conferir-ok");
    let origem = origem_com_dados(&base);
    let destino = base.join("backup");
    let mut a = atualizacao_nova();
    let registrado =
        registrar_backup_verificado(&mut a, &origem, &destino).expect("backup registrado");

    let agora = conferir_backup_registrado(&a, &destino).expect("backup intacto confere");
    assert_eq!(agora, registrado);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn conferir_recusa_sem_backup_registrado_mesmo_com_diretorio_valido() {
    let base = base_teste("conferir-sem-registro");
    let origem = origem_com_dados(&base);
    let destino = base.join("backup");
    let mut a = atualizacao_nova();
    registrar_backup_verificado(&mut a, &origem, &destino).expect("backup registrado");

    // Outra atualizacao (outro processo, apos reinicio sem checkpoint) nao
    // herda o registro: o diretorio existe, mas nao e ponto de retorno dela.
    let outra = atualizacao_nova();
    let erro = conferir_backup_registrado(&outra, &destino)
        .expect_err("sem registro nao ha prova para rollback");
    assert!(matches!(erro, ErroBackupAtualizacao::NaoRegistrado));
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn conferir_recusa_backup_alterado_depois_de_registrado() {
    let base = base_teste("conferir-alterado");
    let origem = origem_com_dados(&base);
    let destino = base.join("backup");
    let mut a = atualizacao_nova();
    registrar_backup_verificado(&mut a, &origem, &destino).expect("backup registrado");

    std::fs::write(destino.join("dados").join("config.yml"), b"nome: Outro\n")
        .expect("altera arquivo do backup");
    let erro = conferir_backup_registrado(&a, &destino)
        .expect_err("arquivo alterado nao pode aprovar rollback");
    assert!(matches!(
        erro,
        ErroBackupAtualizacao::Backup(ErroBackup::ArquivoAlterado { .. })
    ));
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn conferir_recusa_backup_de_outro_conteudo_que_nao_e_o_registrado() {
    let base = base_teste("conferir-outro");
    let origem = origem_com_dados(&base);
    let primeiro = base.join("backup1");
    let segundo = base.join("backup2");
    let mut a = atualizacao_nova();
    registrar_backup_verificado(&mut a, &origem, &primeiro).expect("primeiro backup");

    // Backup genuino e verificavel, mas de outro conteudo: o manifesto medido
    // nao e o que esta atualizacao registrou, entao nao aprova o rollback dela.
    let outra_origem = base.join("origem2");
    std::fs::create_dir_all(&outra_origem).expect("origem2");
    std::fs::write(outra_origem.join("config.yml"), b"nome: Outro\n").expect("config2");
    let mut outra = atualizacao_nova();
    registrar_backup_verificado(&mut outra, &outra_origem, &segundo).expect("segundo backup");

    let erro = conferir_backup_registrado(&a, &segundo)
        .expect_err("backup de outro conteudo nao aprova esta atualizacao");
    assert!(matches!(erro, ErroBackupAtualizacao::Divergente));
    let _ = std::fs::remove_dir_all(&base);
}
