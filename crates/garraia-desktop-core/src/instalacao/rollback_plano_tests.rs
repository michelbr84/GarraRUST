//! Testes do plano de rollback executável (#2085, S02).
//!
//! A decisão ([`super::recuperacao`]) é pura; a restauração
//! ([`super::restauracao`]) executa um passo. Falta a peça que a casca usa
//! quando a atualização falha **depois** da troca: transformar o estado da
//! transação em um plano que já carrega a prova fresca do backup.
//!
//! Sem essa peça a casca tem de compor `PedidoRollback` à mão e escolher
//! quando chamar `conferir_backup_registrado` — é exatamente aí que se erra:
//! restaurar dados porque "existe uma pasta", ou pedir rollback antes de a
//! troca acontecer.

use super::atualizacao::Atualizacao;
use super::atualizacao_backup::registrar_backup_verificado;
use super::execucao::ResultadoMigracao;
use super::preservacao::{Item, Retrato};
use super::recuperacao::{MotivoRecusa, PassoRollback, Rollback};
use super::rollback_plano::{ErroPreparo, MedidasRollback, Preparo, preparar};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

static SEQ: AtomicU32 = AtomicU32::new(0);

fn base_teste(nome: &str) -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "garra-rollback-plano-{}-{}-{}",
        std::process::id(),
        n,
        nome
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("base do teste");
    dir
}

fn retrato_completo() -> Retrato {
    let mut retrato = Retrato::novo();
    for item in Item::TODOS {
        retrato.definir(item, "valor-de-teste");
    }
    retrato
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

/// Atualização com backup verificado, migração 1→2 registrada e troca feita.
fn atualizacao_trocada_com_backup(base: &Path) -> (Atualizacao, PathBuf) {
    let origem = origem_com_dados(base);
    let backup_dir = base.join("backup");
    let mut atualizacao = Atualizacao::nova("0.6.0", true, false, retrato_completo(), Vec::new())
        .expect("atualizacao");
    registrar_backup_verificado(&mut atualizacao, &origem, &backup_dir).expect("backup registrado");
    atualizacao
        .registrar_migracao(ResultadoMigracao::Migrada {
            schema_anterior: 1,
            schema_atual: 2,
        })
        .expect("migracao");
    atualizacao.trocar().expect("troca");
    (atualizacao, backup_dir)
}

/// Manifesto mínimo aceito pela transação — os testes sem migração só
/// precisam satisfazer a ordem backup → troca.
fn registrar_backup_simples(atualizacao: &mut Atualizacao) {
    atualizacao
        .registrar_backup(super::execucao::ManifestoBackup {
            arquivos: 1,
            bytes: 12,
            sha256_manifesto: "a".repeat(64),
        })
        .expect("manifesto simples");
}

/// Troca não executada: não há o que restaurar, mesmo que a casca peça.
#[test]
fn troca_nao_executada_nao_restaura_nada() {
    let base = base_teste("sem-troca");
    let mut atualizacao =
        Atualizacao::nova("0.6.0", false, false, retrato_completo(), Vec::new()).expect("abre");
    // Backup registrado antes da troca não autoriza rollback: o binário ainda
    // é o anterior.
    let origem = origem_com_dados(&base);
    registrar_backup_verificado(&mut atualizacao, &origem, &base.join("backup")).expect("backup");

    // Caminho de backup inexistente de propósito: se o preparo tocasse no disco
    // antes de olhar a transação, voltaria erro de backup em vez de "nada a
    // restaurar".
    let preparo = preparar(
        &atualizacao,
        &base.join("nao-existe"),
        MedidasRollback {
            esquema_instalado: 1,
            esquema_anterior: 1,
            binario_anterior: true,
        },
    )
    .expect("preparo sem erro");

    assert!(matches!(preparo, Preparo::NadaARestaurar), "{preparo:?}");
}

/// Dados migrados + backup reconferido agora: restaurar dados **antes** do
/// binário, e o plano carrega a medição fresca.
#[test]
fn dados_migrados_com_backup_registrado_restaura_dados_antes_do_binario() {
    let base = base_teste("migrado");
    let (atualizacao, backup_dir) = atualizacao_trocada_com_backup(&base);

    let preparo = preparar(
        &atualizacao,
        &backup_dir,
        MedidasRollback {
            esquema_instalado: 2,
            esquema_anterior: 1,
            binario_anterior: true,
        },
    )
    .expect("preparo");

    let Preparo::Plano(plano) = preparo else {
        panic!("esperava plano, veio {preparo:?}");
    };
    assert_eq!(plano.decisao, Rollback::RestaurarDadosEBinario);
    assert_eq!(
        plano.passos,
        vec![
            PassoRollback::PararVersaoAtual,
            PassoRollback::RestaurarDados,
            PassoRollback::RestaurarBinario,
            PassoRollback::ValidarVersao,
        ]
    );
    let backup = plano.backup_usado.expect("plano carrega o backup medido");
    assert!(
        backup.verificavel(),
        "backup medido precisa ser verificavel"
    );
}

/// Backup editado depois da troca não é ponto de retorno: recusa em vez de
/// montar um plano que restauraria lixo sobre os dados migrados.
#[test]
fn backup_alterado_depois_da_troca_recusa_em_vez_de_restaurar() {
    let base = base_teste("backup-alterado");
    let (atualizacao, backup_dir) = atualizacao_trocada_com_backup(&base);
    std::fs::write(
        backup_dir
            .join(super::backup::PASTA_DADOS)
            .join("config.yml"),
        b"nome: Outro\n",
    )
    .expect("sabota o backup");

    let preparo = preparar(
        &atualizacao,
        &backup_dir,
        MedidasRollback {
            esquema_instalado: 2,
            esquema_anterior: 1,
            binario_anterior: true,
        },
    )
    .expect("preparo");

    assert!(
        matches!(
            preparo,
            Preparo::Recusado(MotivoRecusa::DadosNovosSemBackup)
        ),
        "{preparo:?}"
    );
}

/// Sem binário anterior não há rollback: a recusa vem antes de qualquer
/// tentativa de provar o backup (que aqui nem existe no disco).
#[test]
fn sem_binario_anterior_recusa_sem_provar_o_backup() {
    let base = base_teste("sem-binario");
    let (atualizacao, _) = atualizacao_trocada_com_backup(&base);

    let preparo = preparar(
        &atualizacao,
        &base.join("backup-que-nao-existe"),
        MedidasRollback {
            esquema_instalado: 2,
            esquema_anterior: 1,
            binario_anterior: false,
        },
    )
    .expect("preparo");

    assert!(
        matches!(preparo, Preparo::Recusado(MotivoRecusa::SemBinarioAnterior)),
        "{preparo:?}"
    );
}

/// A medição da casca e o registro da transação precisam concordar: agir sobre
/// uma medição de outro momento é adivinhar.
#[test]
fn medida_divergente_do_registro_da_transacao_recusa() {
    let base = base_teste("divergente-atual");
    let (atualizacao, backup_dir) = atualizacao_trocada_com_backup(&base);

    let erro = preparar(
        &atualizacao,
        &backup_dir,
        MedidasRollback {
            esquema_instalado: 3,
            esquema_anterior: 1,
            binario_anterior: true,
        },
    )
    .expect_err("medida divergente");

    match erro {
        ErroPreparo::MedidaDivergente {
            campo,
            registrado,
            medido,
        } => {
            assert_eq!(campo, "esquema_instalado");
            assert_eq!(registrado, 2);
            assert_eq!(medido, 3);
        }
    }
}

#[test]
fn medida_divergente_do_esquema_anterior_recusa() {
    let base = base_teste("divergente-anterior");
    let (atualizacao, backup_dir) = atualizacao_trocada_com_backup(&base);

    let erro = preparar(
        &atualizacao,
        &backup_dir,
        MedidasRollback {
            esquema_instalado: 2,
            esquema_anterior: 5,
            binario_anterior: true,
        },
    )
    .expect_err("medida divergente");

    match erro {
        ErroPreparo::MedidaDivergente {
            campo,
            registrado,
            medido,
        } => {
            assert_eq!(campo, "esquema_anterior");
            assert_eq!(registrado, 1);
            assert_eq!(medido, 5);
        }
    }
}

/// Esquema igual: rollback barato, sem exigir backup (não houve migração) e
/// sem consultar o disco.
#[test]
fn mesmo_esquema_volta_so_o_binario_sem_exigir_backup() {
    let base = base_teste("mesmo-esquema");
    let mut atualizacao =
        Atualizacao::nova("0.6.0", false, false, retrato_completo(), Vec::new()).expect("abre");
    registrar_backup_simples(&mut atualizacao);
    atualizacao.trocar().expect("troca sem migracao");

    let preparo = preparar(
        &atualizacao,
        &base.join("backup-que-nao-existe"),
        MedidasRollback {
            esquema_instalado: 1,
            esquema_anterior: 1,
            binario_anterior: true,
        },
    )
    .expect("preparo");

    let Preparo::Plano(plano) = preparo else {
        panic!("esperava plano, veio {preparo:?}");
    };
    assert_eq!(plano.decisao, Rollback::SomenteBinario);
    assert_eq!(
        plano.passos,
        vec![
            PassoRollback::PararVersaoAtual,
            PassoRollback::RestaurarBinario,
            PassoRollback::ValidarVersao,
        ]
    );
    assert!(plano.backup_usado.is_none(), "nada de dados a restaurar");
}

/// Dados num esquema mais antigo que o binário anterior espera não é
/// atualização normal: recusa em vez de supor.
#[test]
fn esquema_medido_mais_antigo_recusa() {
    let base = base_teste("esquema-antigo");
    let mut atualizacao =
        Atualizacao::nova("0.6.0", false, false, retrato_completo(), Vec::new()).expect("abre");
    registrar_backup_simples(&mut atualizacao);
    atualizacao.trocar().expect("troca sem migracao");

    let preparo = preparar(
        &atualizacao,
        &base.join("backup-que-nao-existe"),
        MedidasRollback {
            esquema_instalado: 1,
            esquema_anterior: 2,
            binario_anterior: true,
        },
    )
    .expect("preparo");

    assert!(
        matches!(preparo, Preparo::Recusado(MotivoRecusa::EsquemaInesperado)),
        "{preparo:?}"
    );
}
