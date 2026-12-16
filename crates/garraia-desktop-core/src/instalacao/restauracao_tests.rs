//! Testes da restauração de dados verificados no rollback (#2085, S02).
//!
//! O backup (`backup`) prova o ponto de retorno; o `conferir_backup_registrado`
//! prova no instante do rollback. Falta o passo que a issue #2085 exige: voltar
//! o conteúdo do diretório de dados ao backup verificado **antes** de trocar o
//! binário. Restaurar por cima de um alvo vivo, sem preservar o estado atual,
//! deixaria uma janela em que nem os dados novos nem os antigos existem.

use super::atualizacao::Atualizacao;
use super::atualizacao_backup::{ErroBackupAtualizacao, registrar_backup_verificado};
use super::backup;
use super::preservacao::{Item, Retrato};
use super::restauracao::{
    ErroRestauracao, ErroRestauracaoRegistrada, restaurar, restaurar_do_registro,
};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

static SEQ: AtomicU32 = AtomicU32::new(0);

fn base_teste(nome: &str) -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "garra-restauracao-{}-{}-{}",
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

/// Backup real criado por `backup::criar` — a restauração só aceita o que passa
/// pela verificação, então o fixture precisa ser um backup genuíno.
fn backup_real(origem: &Path, destino: &Path) {
    backup::criar(origem, destino).expect("backup real");
}

fn alvo_migrado(base: &Path) -> PathBuf {
    let alvo = base.join("dados");
    std::fs::create_dir_all(alvo.join("sub")).expect("alvo");
    std::fs::write(alvo.join("config.yml"), b"nome: Garra\nidioma: en\n").expect("config nova");
    std::fs::write(
        alvo.join("sub").join("historico.db"),
        b"SQLite format 3\0migrado",
    )
    .expect("db");
    std::fs::write(alvo.join("novo.db"), b"criado pela versao nova").expect("novo");
    alvo
}

fn ler(caminho: &Path) -> Vec<u8> {
    std::fs::read(caminho).expect("leitura do arquivo de teste")
}

#[test]
fn restaura_e_preserva_o_estado_atual_do_alvo() {
    let base = base_teste("restaura");
    let origem = origem_com_dados(&base);
    let backup_dir = base.join("backup");
    backup_real(&origem, &backup_dir);
    let alvo = alvo_migrado(&base);

    let feito = restaurar(&backup_dir, &alvo).expect("restauração de backup verificado");

    assert_eq!(feito.arquivos, 2);
    assert_eq!(
        ler(&alvo.join("config.yml")),
        b"nome: Garra\nidioma: pt\n".to_vec()
    );
    assert_eq!(
        ler(&alvo.join("sub").join("historico.db")),
        b"SQLite format 3\0dados".to_vec()
    );
    // O arquivo que só a versão nova criou não sobrevive ao rollback: o alvo
    // volta a ser exatamente o backup, não uma mistura dos dois esquemas.
    assert!(!alvo.join("novo.db").exists());

    let anterior = feito.anterior_preservado.expect("estado atual preservado");
    assert_eq!(
        ler(&anterior.join("config.yml")),
        b"nome: Garra\nidioma: en\n".to_vec()
    );
    assert_eq!(
        ler(&anterior.join("novo.db")),
        b"criado pela versao nova".to_vec()
    );
    assert!(!alvo.with_file_name("dados.restaurando").exists());
}

#[test]
fn alvo_inexistente_e_criado_sem_estado_anterior() {
    let base = base_teste("novo");
    let origem = origem_com_dados(&base);
    let backup_dir = base.join("backup");
    backup_real(&origem, &backup_dir);
    let alvo = base.join("dados");

    let feito = restaurar(&backup_dir, &alvo).expect("restauração para diretório novo");

    assert_eq!(feito.arquivos, 2);
    assert!(feito.anterior_preservado.is_none());
    assert_eq!(
        ler(&alvo.join("sub").join("historico.db")),
        b"SQLite format 3\0dados".to_vec()
    );
    assert!(!alvo.with_file_name("dados.antes-do-rollback").exists());
}

#[test]
fn backup_alterado_recusa_sem_tocar_no_alvo() {
    let base = base_teste("alterado");
    let origem = origem_com_dados(&base);
    let backup_dir = base.join("backup");
    backup_real(&origem, &backup_dir);
    let alvo = alvo_migrado(&base);
    std::fs::write(backup_dir.join("dados").join("config.yml"), b"adulterado").expect("adultera");

    let erro = restaurar(&backup_dir, &alvo).expect_err("backup alterado não restaura");

    assert!(
        matches!(
            erro,
            ErroRestauracao::Backup(backup::ErroBackup::ArquivoAlterado { .. })
        ),
        "erro inesperado: {erro}"
    );
    assert_eq!(
        ler(&alvo.join("config.yml")),
        b"nome: Garra\nidioma: en\n".to_vec()
    );
    assert_eq!(
        ler(&alvo.join("novo.db")),
        b"criado pela versao nova".to_vec()
    );
    assert!(!alvo.with_file_name("dados.restaurando").exists());
    assert!(!alvo.with_file_name("dados.antes-do-rollback").exists());
}

#[test]
fn backup_com_arquivo_extra_recusa() {
    let base = base_teste("extra");
    let origem = origem_com_dados(&base);
    let backup_dir = base.join("backup");
    backup_real(&origem, &backup_dir);
    let alvo = alvo_migrado(&base);
    std::fs::write(backup_dir.join("dados").join("intruso.txt"), b"x").expect("extra");

    let erro = restaurar(&backup_dir, &alvo).expect_err("backup com extra não restaura");

    assert!(
        matches!(
            erro,
            ErroRestauracao::Backup(backup::ErroBackup::ArquivoExtra { .. })
        ),
        "erro inesperado: {erro}"
    );
    assert_eq!(
        ler(&alvo.join("config.yml")),
        b"nome: Garra\nidioma: en\n".to_vec()
    );
}

#[test]
fn arquivo_declarado_ausente_no_backup_recusa() {
    let base = base_teste("ausente");
    let origem = origem_com_dados(&base);
    let backup_dir = base.join("backup");
    backup_real(&origem, &backup_dir);
    let alvo = alvo_migrado(&base);
    std::fs::remove_file(backup_dir.join("dados").join("sub").join("historico.db"))
        .expect("remove do backup");

    let erro = restaurar(&backup_dir, &alvo).expect_err("backup incompleto não restaura");

    assert!(
        matches!(
            erro,
            ErroRestauracao::Backup(backup::ErroBackup::ArquivoAusente { .. })
        ),
        "erro inesperado: {erro}"
    );
    assert_eq!(
        ler(&alvo.join("sub").join("historico.db")),
        b"SQLite format 3\0migrado".to_vec()
    );
}

#[test]
fn resto_de_tentativa_anterior_recusa_sem_tocar_no_alvo() {
    let base = base_teste("resto");
    let origem = origem_com_dados(&base);
    let backup_dir = base.join("backup");
    backup_real(&origem, &backup_dir);
    let alvo = alvo_migrado(&base);
    let resto = alvo.with_file_name("dados.restaurando");
    std::fs::create_dir_all(&resto).expect("resto");
    std::fs::write(resto.join("meio.txt"), b"parcial").expect("conteudo do resto");

    let erro = restaurar(&backup_dir, &alvo).expect_err("resto pendente bloqueia");

    assert!(
        matches!(erro, ErroRestauracao::RestoPendente(_)),
        "erro inesperado: {erro}"
    );
    assert_eq!(
        ler(&alvo.join("config.yml")),
        b"nome: Garra\nidioma: en\n".to_vec()
    );
    // O resto encontrado não é apagado: é de outra tentativa e não é desta chamada.
    assert!(resto.join("meio.txt").exists());
}

#[test]
fn estado_anterior_ocupado_recusa_antes_de_mexer_no_alvo() {
    let base = base_teste("anterior-ocupado");
    let origem = origem_com_dados(&base);
    let backup_dir = base.join("backup");
    backup_real(&origem, &backup_dir);
    let alvo = alvo_migrado(&base);
    let anterior = alvo.with_file_name("dados.antes-do-rollback");
    std::fs::create_dir_all(&anterior).expect("anterior anterior");

    let erro = restaurar(&backup_dir, &alvo).expect_err("ponto de retorno ocupado bloqueia");

    assert!(
        matches!(erro, ErroRestauracao::AnteriorOcupado(_)),
        "erro inesperado: {erro}"
    );
    assert_eq!(
        ler(&alvo.join("config.yml")),
        b"nome: Garra\nidioma: en\n".to_vec()
    );
    assert!(!alvo.with_file_name("dados.restaurando").exists());
}

#[test]
fn backup_dentro_do_alvo_recusa() {
    let base = base_teste("recursivo");
    let alvo = base.join("dados");
    std::fs::create_dir_all(&alvo).expect("alvo");
    let origem = base.join("origem");
    std::fs::create_dir_all(&origem).expect("origem");
    std::fs::write(origem.join("config.yml"), b"nome: Garra\n").expect("config");
    let backup_dir = alvo.join("backup");
    backup::criar(&origem, &backup_dir).expect("backup dentro do alvo");

    let erro = restaurar(&backup_dir, &alvo).expect_err("backup dentro do alvo não restaura");

    assert!(
        matches!(erro, ErroRestauracao::Recursivo),
        "erro inesperado: {erro}"
    );
    assert!(!alvo.with_file_name("dados.restaurando").exists());
    assert!(backup_dir.join("manifesto.json").exists());
}

#[test]
fn alvo_que_e_link_simbolico_recusa() {
    let base = base_teste("simbolico");
    let origem = origem_com_dados(&base);
    let backup_dir = base.join("backup");
    backup_real(&origem, &backup_dir);
    let real = base.join("dados-reais");
    std::fs::create_dir_all(&real).expect("dados reais");
    std::fs::write(real.join("config.yml"), b"nome: Garra\n").expect("config");
    let alvo = base.join("dados");

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&real, &alvo).expect("link");
        let erro = restaurar(&backup_dir, &alvo).expect_err("link simbólico não é alvo");

        assert!(
            matches!(erro, ErroRestauracao::AlvoSimbolico(_)),
            "erro inesperado: {erro}"
        );
        assert_eq!(ler(&real.join("config.yml")), b"nome: Garra\n".to_vec());
    }
    #[cfg(not(unix))]
    {
        // Sem links simbólicos no volume do teste: o caso fica para o gate físico.
        let _ = (&backup_dir, &real, &alvo);
    }
}

#[test]
fn alvo_que_e_arquivo_recusa() {
    let base = base_teste("arquivo");
    let origem = origem_com_dados(&base);
    let backup_dir = base.join("backup");
    backup_real(&origem, &backup_dir);
    let alvo = base.join("dados");
    std::fs::write(&alvo, b"nao sou diretorio").expect("arquivo no lugar do alvo");

    let erro = restaurar(&backup_dir, &alvo).expect_err("arquivo não é diretório de dados");

    assert!(
        matches!(erro, ErroRestauracao::AlvoNaoDiretorio(_)),
        "erro inesperado: {erro}"
    );
    assert_eq!(ler(&alvo), b"nao sou diretorio".to_vec());
}

/// Atualização com retrato completo — a transação só abre com os oito itens.
fn atualizacao_nova() -> Atualizacao {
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
    let mut retrato = Retrato::novo();
    for (item, valor) in VALORES {
        retrato.definir(item, valor);
    }
    Atualizacao::nova("0.6.0", false, false, retrato, Vec::new()).expect("retrato completo abre")
}

#[test]
fn restaura_do_backup_registrado_na_atualizacao() {
    let base = base_teste("registrado");
    let origem = origem_com_dados(&base);
    let backup_dir = base.join("backup");
    let mut atualizacao = atualizacao_nova();
    registrar_backup_verificado(&mut atualizacao, &origem, &backup_dir)
        .expect("backup verificado e registrado");
    let alvo = alvo_migrado(&base);

    let restauracao =
        restaurar_do_registro(&atualizacao, &backup_dir, &alvo).expect("registro aprova o passo");

    assert_eq!(restauracao.arquivos, 2);
    assert_eq!(
        ler(&alvo.join("config.yml")),
        ler(&origem.join("config.yml"))
    );
    assert!(
        !alvo.join("novo.db").exists(),
        "arquivo da versao nova nao sobrevive"
    );
    assert!(
        restauracao.anterior_preservado.is_some(),
        "estado atual preservado"
    );
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn sem_registro_na_atualizacao_nao_toca_no_alvo() {
    let base = base_teste("sem-registro");
    let origem = origem_com_dados(&base);
    let backup_dir = base.join("backup");
    backup_real(&origem, &backup_dir);
    let atualizacao = atualizacao_nova();
    let alvo = alvo_migrado(&base);
    let antes = ler(&alvo.join("config.yml"));

    let erro = restaurar_do_registro(&atualizacao, &backup_dir, &alvo)
        .expect_err("backup sem registro nao restaura");

    assert!(
        matches!(
            erro,
            ErroRestauracaoRegistrada::Backup(ErroBackupAtualizacao::NaoRegistrado)
        ),
        "erro inesperado: {erro}"
    );
    assert_eq!(ler(&alvo.join("config.yml")), antes);
    assert!(alvo.join("novo.db").exists());
    assert!(!base.join("dados.restaurando").exists());
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn backup_alterado_depois_do_registro_recusa() {
    let base = base_teste("alterado");
    let origem = origem_com_dados(&base);
    let backup_dir = base.join("backup");
    let mut atualizacao = atualizacao_nova();
    registrar_backup_verificado(&mut atualizacao, &origem, &backup_dir)
        .expect("backup verificado e registrado");
    std::fs::write(
        backup_dir.join(backup::PASTA_DADOS).join("config.yml"),
        b"outro conteudo\n",
    )
    .expect("altera backup");
    let alvo = alvo_migrado(&base);
    let antes = ler(&alvo.join("config.yml"));

    let erro = restaurar_do_registro(&atualizacao, &backup_dir, &alvo)
        .expect_err("backup alterado nao restaura");

    assert!(
        matches!(
            erro,
            ErroRestauracaoRegistrada::Backup(ErroBackupAtualizacao::Divergente)
                | ErroRestauracaoRegistrada::Backup(ErroBackupAtualizacao::Backup(_))
        ),
        "erro inesperado: {erro}"
    );
    assert_eq!(ler(&alvo.join("config.yml")), antes);
    assert!(alvo.join("novo.db").exists());
    let _ = std::fs::remove_dir_all(&base);
}
