//! Testes do serviço de rollback chamado pela casca (#2085, S02).
//!
//! A casca, no ramo de falha, precisa de **uma** chamada: com a transação viva
//! e as medidas do disco, devolver "nada a restaurar", "recusado" ou "executado
//! com os passos". Se ela mesma costurar [`super::rollback_plano::preparar`] e
//! [`super::rollback_execucao::executar`], erra de três modos:
//!
//! - executa um `PlanoRollback` que `preparar` devolveu como recusa;
//! - confunde `NadaARestaurar` com "plano vazio" e segue para a execução;
//! - engole `ErroPreparo::MedidaDivergente` e executa sobre números de outro
//!   instante.
//!
//! Os testes fixam cada um desses caminhos, e que nenhum deles toca no disco
//! nem no `PassosDoSistema` antes de a decisão ser um plano executável.

use super::atualizacao::Atualizacao;
use super::atualizacao_backup::registrar_backup_verificado;
use super::backup::PASTA_DADOS;
use super::execucao::ResultadoMigracao;
use super::preservacao::{Item, Retrato};
use super::recuperacao::{MotivoRecusa, PassoRollback, Rollback};
use super::rollback_execucao::{ExecucaoRollback, FalhaRollback, PassosDoSistema};
use super::rollback_plano::{ErroPreparo, MedidasRollback};
use super::rollback_servico::{FalhaServico, ResultadoRollback, executar_da_transacao};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};

static SEQ: AtomicU32 = AtomicU32::new(0);

fn base_teste(nome: &str) -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "garra-rollback-servico-{}-{}-{}",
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
fn migrada_com_backup(base: &Path) -> (Atualizacao, PathBuf, PathBuf) {
    let origem = origem_com_dados(base);
    let backup_dir = base.join("backup");
    let mut atualizacao = Atualizacao::nova("0.6.0", true, false, retrato_completo(), Vec::new())
        .expect("atualizacao");
    registrar_backup_verificado(&mut atualizacao, &origem, &backup_dir).expect("backup");
    atualizacao
        .registrar_migracao(ResultadoMigracao::Migrada {
            schema_anterior: 1,
            schema_atual: 2,
        })
        .expect("migracao");
    atualizacao.trocar().expect("troca");
    let alvo = base.join("dados");
    std::fs::create_dir_all(&alvo).expect("alvo");
    std::fs::write(
        alvo.join("config.yml"),
        b"nome: Garra\nidioma: pt\nmodo: novo\n",
    )
    .expect("dados novos");
    (atualizacao, backup_dir, alvo)
}

/// Atualização com troca feita e dados compatíveis (somente binário).
fn trocada_sem_migracao(base: &Path) -> (Atualizacao, PathBuf, PathBuf) {
    let origem = origem_com_dados(base);
    let backup_dir = base.join("backup");
    let mut atualizacao = Atualizacao::nova("0.6.0", false, false, retrato_completo(), Vec::new())
        .expect("atualizacao");
    registrar_backup_verificado(&mut atualizacao, &origem, &backup_dir).expect("backup");
    atualizacao.trocar().expect("troca");
    let alvo = base.join("dados");
    std::fs::create_dir_all(&alvo).expect("alvo");
    std::fs::write(alvo.join("config.yml"), b"nome: Garra\n").expect("dados");
    (atualizacao, backup_dir, alvo)
}

#[derive(Default)]
struct SistemaDeTeste {
    chamadas: Rc<RefCell<Vec<&'static str>>>,
}

impl PassosDoSistema for SistemaDeTeste {
    fn parar_versao_atual(&mut self) -> Result<(), String> {
        self.chamadas.borrow_mut().push("parar");
        Ok(())
    }
    fn repor_binario(&mut self) -> Result<(), String> {
        self.chamadas.borrow_mut().push("repor");
        Ok(())
    }
    fn validar_versao(&mut self) -> Result<(), String> {
        self.chamadas.borrow_mut().push("validar");
        Ok(())
    }
}

struct SistemaComFalha {
    chamadas: Rc<RefCell<Vec<&'static str>>>,
}

impl PassosDoSistema for SistemaComFalha {
    fn parar_versao_atual(&mut self) -> Result<(), String> {
        self.chamadas.borrow_mut().push("parar");
        Err("processo nao encerrou".to_owned())
    }
    fn repor_binario(&mut self) -> Result<(), String> {
        self.chamadas.borrow_mut().push("repor");
        Ok(())
    }
    fn validar_versao(&mut self) -> Result<(), String> {
        self.chamadas.borrow_mut().push("validar");
        Ok(())
    }
}

/// Medidas coerentes com a migração 1→2 registrada e binário disponível.
fn medidas_migrada() -> MedidasRollback {
    MedidasRollback {
        esquema_instalado: 2,
        esquema_anterior: 1,
        binario_anterior: true,
    }
}

/// Sem troca feita não há o que reverter: nada roda e nada é escrito.
#[test]
fn troca_nao_feita_nao_executa_nada() {
    let base = base_teste("sem-troca");
    let origem = origem_com_dados(&base);
    let backup_dir = base.join("backup");
    let mut atualizacao = Atualizacao::nova("0.6.0", false, false, retrato_completo(), Vec::new())
        .expect("atualizacao");
    registrar_backup_verificado(&mut atualizacao, &origem, &backup_dir).expect("backup");
    let alvo = base.join("dados");
    std::fs::create_dir_all(&alvo).expect("alvo");
    std::fs::write(alvo.join("config.yml"), b"nome: Garra\n").expect("dados");
    let mut sistema = SistemaDeTeste::default();

    let resultado = executar_da_transacao(
        &atualizacao,
        &backup_dir,
        &alvo,
        MedidasRollback {
            esquema_instalado: 1,
            esquema_anterior: 1,
            binario_anterior: true,
        },
        &mut sistema,
    )
    .expect("sem troca nao e falha");

    assert_eq!(resultado, ResultadoRollback::NadaARestaurar);
    assert!(sistema.chamadas.borrow().is_empty(), "sistema tocado");
    assert_eq!(
        std::fs::read_to_string(alvo.join("config.yml")).expect("alvo"),
        "nome: Garra\n"
    );
}

/// Somente binário: executa parar → repor → validar, sem restaurar dados.
#[test]
fn somente_binario_executa_os_tres_passos() {
    let base = base_teste("so-binario");
    let (atualizacao, backup_dir, alvo) = trocada_sem_migracao(&base);
    let mut sistema = SistemaDeTeste::default();

    let resultado = executar_da_transacao(
        &atualizacao,
        &backup_dir,
        &alvo,
        MedidasRollback {
            esquema_instalado: 1,
            esquema_anterior: 1,
            binario_anterior: true,
        },
        &mut sistema,
    )
    .expect("executa");

    let ResultadoRollback::Executado(ExecucaoRollback {
        decisao,
        concluidos,
        restauracao,
    }) = resultado
    else {
        panic!("esperava execucao, veio {resultado:?}");
    };
    assert_eq!(decisao, Rollback::SomenteBinario);
    assert_eq!(
        concluidos,
        vec![
            PassoRollback::PararVersaoAtual,
            PassoRollback::RestaurarBinario,
            PassoRollback::ValidarVersao,
        ]
    );
    assert!(restauracao.is_none(), "nao restaurou dados");
    assert_eq!(
        sistema.chamadas.borrow().as_slice(),
        &["parar", "repor", "validar"]
    );
}

/// Dados migrados com backup verificado: os dados voltam **antes** do binário.
#[test]
fn migrada_com_backup_restaura_dados_antes_do_binario() {
    let base = base_teste("migrada-com-backup");
    let (atualizacao, backup_dir, alvo) = migrada_com_backup(&base);
    let mut sistema = SistemaDeTeste::default();

    let resultado = executar_da_transacao(
        &atualizacao,
        &backup_dir,
        &alvo,
        medidas_migrada(),
        &mut sistema,
    )
    .expect("executa");

    let ResultadoRollback::Executado(execucao) = resultado else {
        panic!("esperava execucao, veio {resultado:?}");
    };
    assert_eq!(execucao.decisao, Rollback::RestaurarDadosEBinario);
    assert_eq!(
        execucao.concluidos,
        vec![
            PassoRollback::PararVersaoAtual,
            PassoRollback::RestaurarDados,
            PassoRollback::RestaurarBinario,
            PassoRollback::ValidarVersao,
        ]
    );
    assert_eq!(execucao.restauracao.expect("restauracao").arquivos, 2);
    assert_eq!(
        std::fs::read_to_string(alvo.join("config.yml")).expect("alvo"),
        "nome: Garra\nidioma: pt\n"
    );
    assert_eq!(
        sistema.chamadas.borrow().as_slice(),
        &["parar", "repor", "validar"]
    );
}

/// Medida divergente do registro: recusa **antes** de qualquer efeito.
#[test]
fn medida_divergente_recusa_sem_tocar_em_nada() {
    let base = base_teste("medida-divergente");
    let (atualizacao, backup_dir, alvo) = migrada_com_backup(&base);
    let mut sistema = SistemaDeTeste::default();

    let falha = executar_da_transacao(
        &atualizacao,
        &backup_dir,
        &alvo,
        MedidasRollback {
            esquema_instalado: 3,
            esquema_anterior: 1,
            binario_anterior: true,
        },
        &mut sistema,
    )
    .expect_err("medida divergente");

    match falha {
        FalhaServico::Preparo(ErroPreparo::MedidaDivergente {
            campo,
            registrado,
            medido,
        }) => {
            assert_eq!(campo, "esquema_instalado");
            assert_eq!((registrado, medido), (2, 3));
        }
        outro => panic!("esperava medida divergente, veio {outro:?}"),
    }
    assert!(sistema.chamadas.borrow().is_empty(), "sistema tocado");
    let atual = std::fs::read_to_string(alvo.join("config.yml")).expect("alvo");
    assert!(atual.contains("modo: novo"), "alvo nao podia ser tocado");
}

/// Sem binário anterior não há rollback: recusa sem executar nenhum passo.
#[test]
fn sem_binario_anterior_recusa_sem_executar() {
    let base = base_teste("sem-binario");
    let (atualizacao, backup_dir, alvo) = migrada_com_backup(&base);
    let mut sistema = SistemaDeTeste::default();

    let resultado = executar_da_transacao(
        &atualizacao,
        &backup_dir,
        &alvo,
        MedidasRollback {
            binario_anterior: false,
            ..medidas_migrada()
        },
        &mut sistema,
    )
    .expect("recusa nao e falha de servico");

    assert_eq!(
        resultado,
        ResultadoRollback::Recusado(MotivoRecusa::SemBinarioAnterior)
    );
    assert!(sistema.chamadas.borrow().is_empty(), "sistema tocado");
    let atual = std::fs::read_to_string(alvo.join("config.yml")).expect("alvo");
    assert!(atual.contains("modo: novo"), "alvo nao podia ser tocado");
}

/// Backup adulterado depois do registro: `preparar` devolve recusa e a casca
/// recebe `Recusado` — nunca uma execução parcial.
#[test]
fn backup_adulterado_recusa_sem_executar() {
    let base = base_teste("backup-adulterado");
    let (atualizacao, backup_dir, alvo) = migrada_com_backup(&base);
    std::fs::write(
        backup_dir.join(PASTA_DADOS).join("config.yml"),
        b"nome: Outro\n",
    )
    .expect("sabota o backup");
    let mut sistema = SistemaDeTeste::default();

    let resultado = executar_da_transacao(
        &atualizacao,
        &backup_dir,
        &alvo,
        medidas_migrada(),
        &mut sistema,
    )
    .expect("recusa nao e falha de servico");

    assert_eq!(
        resultado,
        ResultadoRollback::Recusado(MotivoRecusa::DadosNovosSemBackup)
    );
    assert!(sistema.chamadas.borrow().is_empty(), "sistema tocado");
    let atual = std::fs::read_to_string(alvo.join("config.yml")).expect("alvo");
    assert!(atual.contains("modo: novo"), "alvo nao podia ser tocado");
}

/// Falha de um passo chega como `FalhaServico::Execucao`, com os concluídos.
#[test]
fn falha_de_passo_propaga_como_execucao() {
    let base = base_teste("falha-passo");
    let (atualizacao, backup_dir, alvo) = migrada_com_backup(&base);
    let chamadas = Rc::new(RefCell::new(Vec::new()));
    let mut sistema = SistemaComFalha {
        chamadas: Rc::clone(&chamadas),
    };

    let falha = executar_da_transacao(
        &atualizacao,
        &backup_dir,
        &alvo,
        medidas_migrada(),
        &mut sistema,
    )
    .expect_err("parar falhou");

    match falha {
        FalhaServico::Execucao(FalhaRollback::Passo {
            passo,
            concluidos,
            motivo,
        }) => {
            assert_eq!(passo, PassoRollback::PararVersaoAtual);
            assert!(concluidos.is_empty(), "{concluidos:?}");
            assert!(motivo.contains("processo"), "{motivo}");
        }
        outro => panic!("esperava falha de passo, veio {outro:?}"),
    }
    assert_eq!(chamadas.borrow().as_slice(), &["parar"]);
    let atual = std::fs::read_to_string(alvo.join("config.yml")).expect("alvo");
    assert!(atual.contains("modo: novo"), "alvo nao podia ser tocado");
}
