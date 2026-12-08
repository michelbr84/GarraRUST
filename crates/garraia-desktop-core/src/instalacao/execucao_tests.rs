//! Testes do executor transacional da troca de versão (#2085, S02).
//!
//! Puro como o resto do módulo: nada aqui toca disco, rede ou processo. O que
//! se prova é a **ordem obrigatória** (backup → migração validada → troca →
//! confirmação), o que cada passo se recusa a fazer fora de ordem e a decisão
//! de rollback quando os dados já foram migrados.

use super::execucao::*;

fn manifesto() -> ManifestoBackup {
    ManifestoBackup {
        arquivos: 42,
        bytes: 12_000_000,
        sha256_manifesto: "a".repeat(64),
    }
}

#[test]
fn troca_sem_backup_e_recusada() {
    let mut t = Transacao::nova("0.6.0", false, false);

    let erro = t.trocar().expect_err("sem backup nao troca");

    assert!(matches!(erro, ErroExecucao::ForaDeOrdem { .. }), "{erro:?}");
    assert_eq!(t.estado(), EstadoTransacao::Iniciada);
}

#[test]
fn backup_sem_manifesto_verificavel_e_recusado() {
    let mut t = Transacao::nova("0.6.0", false, false);
    let invalido = ManifestoBackup {
        arquivos: 0,
        bytes: 0,
        sha256_manifesto: String::new(),
    };

    let erro = t
        .registrar_backup(invalido)
        .expect_err("backup vazio nao vale");

    assert_eq!(erro, ErroExecucao::BackupInvalido);
    assert_eq!(t.estado(), EstadoTransacao::Iniciada);
    assert!(t.backup().is_none());
}

#[test]
fn migracao_registrada_antes_do_backup_e_recusada() {
    let mut t = Transacao::nova("0.6.0", true, false);

    let erro = t
        .registrar_migracao(ResultadoMigracao::Migrada {
            schema_anterior: 3,
            schema_atual: 4,
        })
        .expect_err("migracao exige backup antes");

    assert!(matches!(erro, ErroExecucao::ForaDeOrdem { .. }), "{erro:?}");
    assert_eq!(t.estado(), EstadoTransacao::Iniciada);
}

#[test]
fn dados_que_exigem_migracao_nao_trocam_sem_migracao_validada() {
    let mut t = Transacao::nova("0.6.0", true, false);
    t.registrar_backup(manifesto()).expect("backup valido");

    let erro = t.trocar().expect_err("faltou migracao");

    assert_eq!(erro, ErroExecucao::MigracaoNaoValidada);
    assert_eq!(t.estado(), EstadoTransacao::BackupFeito);
}

#[test]
fn migracao_que_falhou_impede_a_troca() {
    let mut t = Transacao::nova("0.6.0", true, false);
    t.registrar_backup(manifesto()).expect("backup valido");
    t.registrar_migracao(ResultadoMigracao::Falhou("disco chete".into()))
        .expect("registrar falha e permitido");

    let erro = t.trocar().expect_err("migracao falhou");

    assert!(matches!(erro, ErroExecucao::MigracaoFalhou(_)), "{erro:?}");
    assert_eq!(t.estado(), EstadoTransacao::BackupFeito);
}

#[test]
fn migracao_nao_necessaria_dispensa_o_passo() {
    let mut t = Transacao::nova("0.6.0", false, false);
    t.registrar_backup(manifesto()).expect("backup valido");
    t.registrar_migracao(ResultadoMigracao::NaoNecessaria)
        .expect("registrar");

    t.trocar().expect("troca liberada");
    t.confirmar("0.6.0").expect("versao confere");

    assert_eq!(t.estado(), EstadoTransacao::Confirmada);
}

#[test]
fn ordem_completa_termina_confirmada() {
    let mut t = Transacao::nova("0.6.0", true, false);
    t.registrar_backup(manifesto()).expect("backup");
    t.registrar_migracao(ResultadoMigracao::Migrada {
        schema_anterior: 3,
        schema_atual: 4,
    })
    .expect("migracao");
    t.trocar().expect("troca");
    t.confirmar("0.6.0").expect("confirmacao");

    assert_eq!(t.estado(), EstadoTransacao::Confirmada);
    assert!(t.foi_trocada());
}

#[test]
fn confirmacao_com_versao_diferente_da_alvo_nao_conclui() {
    let mut t = Transacao::nova("0.6.0", false, false);
    t.registrar_backup(manifesto()).expect("backup");
    t.trocar().expect("troca");

    let erro = t.confirmar("0.5.4").expect_err("binario errado");

    assert_eq!(
        erro,
        ErroExecucao::VersaoDivergente {
            esperada: "0.6.0".into(),
            encontrada: "0.5.4".into(),
        }
    );
    assert_eq!(t.estado(), EstadoTransacao::Trocada);
}

#[test]
fn confirmar_antes_da_troca_e_recusado() {
    let mut t = Transacao::nova("0.6.0", false, false);
    t.registrar_backup(manifesto()).expect("backup");

    let erro = t.confirmar("0.6.0").expect_err("ainda nao trocou");

    assert!(matches!(erro, ErroExecucao::ForaDeOrdem { .. }), "{erro:?}");
}

#[test]
fn repetir_backup_identico_nao_regride_estado() {
    let mut t = Transacao::nova("0.6.0", false, false);
    t.registrar_backup(manifesto()).expect("primeiro");
    t.registrar_migracao(ResultadoMigracao::NaoNecessaria)
        .expect("registrar");
    t.trocar().expect("troca");

    // Repetir o backup depois da troca é uma reentrega idempotente do mesmo
    // manifesto: não desfaz a troca nem volta o estado.
    t.registrar_backup(manifesto()).expect("repetido");
    assert_eq!(t.estado(), EstadoTransacao::Trocada);
}

#[test]
fn rollback_antes_do_backup_nao_tem_o_que_restaurar() {
    let t = Transacao::nova("0.6.0", false, false);

    assert_eq!(t.decidir_rollback(), DecisaoRollback::NadaARestaurar);
}

#[test]
fn rollback_sem_migracao_restaura_o_binario_anterior() {
    let mut t = Transacao::nova("0.6.0", false, false);
    t.registrar_backup(manifesto()).expect("backup");
    t.trocar().expect("troca");

    assert_eq!(
        t.decidir_rollback(),
        DecisaoRollback::RestaurarBinarioAnterior
    );
}

#[test]
fn rollback_com_dados_migrados_e_versao_anterior_incompativel_e_recusado() {
    let mut t = Transacao::nova("0.6.0", true, false);
    t.registrar_backup(manifesto()).expect("backup");
    t.registrar_migracao(ResultadoMigracao::Migrada {
        schema_anterior: 3,
        schema_atual: 4,
    })
    .expect("migracao");
    t.trocar().expect("troca");

    let decisao = t.decidir_rollback();

    assert!(
        matches!(decisao, DecisaoRollback::RecusadoDadosMigrados { .. }),
        "{decisao:?}"
    );
}

#[test]
fn rollback_com_dados_migrados_e_versao_anterior_compativel_restaura_os_dados_primeiro() {
    let mut t = Transacao::nova("0.6.0", true, true);
    t.registrar_backup(manifesto()).expect("backup");
    t.registrar_migracao(ResultadoMigracao::Migrada {
        schema_anterior: 3,
        schema_atual: 4,
    })
    .expect("migracao");
    t.trocar().expect("troca");

    assert_eq!(
        t.decidir_rollback(),
        DecisaoRollback::RestaurarDadosDepoisBinario
    );
}
