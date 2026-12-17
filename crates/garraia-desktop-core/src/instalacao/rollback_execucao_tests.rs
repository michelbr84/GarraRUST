//! Testes da execução do plano de rollback (#2085, S02).
//!
//! O plano ([`super::rollback_plano::preparar`]) responde **quais** passos e com
//! qual prova de backup; a restauração ([`super::restauracao`]) executa um
//! passo. Falta a peça que a casca chama quando a atualização falha **depois**
//! da troca e que garante a ordem: parar, restaurar dados, repor o binário,
//! validar.
//!
//! Feito à mão na casca, esse laço erra de três modos:
//!
//! - repõe o binário antes de restaurar os dados — o binário anterior sobe
//!   sobre dados migrados e falha na primeira consulta;
//! - continua o rollback depois de um passo falhar — troca o binário com os
//!   dados no estado errado;
//! - executa um "plano" recusado ou montado fora de ordem, confiando no objeto
//!   em vez de conferi-lo.

use super::atualizacao::Atualizacao;
use super::atualizacao_backup::registrar_backup_verificado;
use super::execucao::ResultadoMigracao;
use super::preservacao::{Item, Retrato};
use super::recuperacao::{MotivoRecusa, PassoRollback, Rollback};
use super::rollback_execucao::{ExecucaoRollback, FalhaRollback, PassosDoSistema, executar};
use super::rollback_plano::{MedidasRollback, PlanoRollback, Preparo, preparar};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};

static SEQ: AtomicU32 = AtomicU32::new(0);

fn base_teste(nome: &str) -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "garra-rollback-execucao-{}-{}-{}",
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
/// O alvo já tem os dados **novos** que a troca deixou no lugar.
fn atualizacao_trocada_com_backup(base: &Path) -> (Atualizacao, PathBuf, PathBuf) {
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
    let alvo = base.join("dados");
    std::fs::create_dir_all(&alvo).expect("alvo");
    std::fs::write(
        alvo.join("config.yml"),
        b"nome: Garra\nidioma: pt\nmodo: novo\n",
    )
    .expect("dados novos");
    (atualizacao, backup_dir, alvo)
}

/// Plano de somente binário: troca feita, dados no mesmo esquema.
fn plano_somente_binario(base: &Path) -> (Atualizacao, PlanoRollback) {
    let origem = origem_com_dados(base);
    let backup_dir = base.join("backup");
    let mut atualizacao = Atualizacao::nova("0.6.0", false, false, retrato_completo(), Vec::new())
        .expect("atualizacao");
    registrar_backup_verificado(&mut atualizacao, &origem, &backup_dir).expect("backup");
    atualizacao.trocar().expect("troca");
    let preparo = preparar(
        &atualizacao,
        &backup_dir,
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
    (atualizacao, plano)
}

fn plano_restaurando_dados(base: &Path) -> (Atualizacao, PlanoRollback, PathBuf, PathBuf) {
    let (atualizacao, backup_dir, alvo) = atualizacao_trocada_com_backup(base);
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
    assert!(plano.restaura_dados(), "plano do teste precisa restaurar");
    (atualizacao, plano, backup_dir, alvo)
}

/// Sistema de mentira que registra a ordem real das chamadas.
#[derive(Default)]
struct SistemaDeTeste {
    chamadas: Rc<RefCell<Vec<&'static str>>>,
}

impl SistemaDeTeste {
    fn chamadas(&self) -> Vec<&'static str> {
        self.chamadas.borrow().clone()
    }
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

/// Sistema que falha num passo escolhido, sem executar mais nada.
struct SistemaComFalha {
    falha_em: &'static str,
    chamadas: Rc<RefCell<Vec<&'static str>>>,
}

impl PassosDoSistema for SistemaComFalha {
    fn parar_versao_atual(&mut self) -> Result<(), String> {
        self.chamadas.borrow_mut().push("parar");
        if self.falha_em == "parar" {
            return Err("processo nao encerrou".to_owned());
        }
        Ok(())
    }

    fn repor_binario(&mut self) -> Result<(), String> {
        self.chamadas.borrow_mut().push("repor");
        if self.falha_em == "repor" {
            return Err("copia do binario falhou".to_owned());
        }
        Ok(())
    }

    fn validar_versao(&mut self) -> Result<(), String> {
        self.chamadas.borrow_mut().push("validar");
        if self.falha_em == "validar" {
            return Err("versao anterior nao respondeu".to_owned());
        }
        Ok(())
    }
}

/// Somente binário: executa os três passos na ordem do plano.
#[test]
fn somente_binario_executa_parar_repor_validar() {
    let base = base_teste("so-binario");
    let (atualizacao, plano) = plano_somente_binario(&base);
    let mut sistema = SistemaDeTeste::default();

    let execucao = executar(
        &atualizacao,
        &plano,
        &base.join("sem-backup"),
        &base.join("dados"),
        &mut sistema,
    )
    .expect("executa");

    assert_eq!(sistema.chamadas(), vec!["parar", "repor", "validar"]);
    assert_eq!(
        execucao.concluidos,
        vec![
            PassoRollback::PararVersaoAtual,
            PassoRollback::RestaurarBinario,
            PassoRollback::ValidarVersao,
        ]
    );
    assert_eq!(execucao.decisao, Rollback::SomenteBinario);
    assert!(execucao.restauracao.is_none(), "sem restaurar dados");
}

/// Dados migrados com backup: os dados voltam ao estado do backup **antes** de
/// o binário anterior ser reposto.
#[test]
fn restaura_os_dados_antes_de_tocar_no_binario() {
    let base = base_teste("dados-antes");
    let (atualizacao, plano, backup_dir, alvo) = plano_restaurando_dados(&base);

    // Sistema que fotografa o alvo no instante da reposição.
    struct Foto {
        alvo: PathBuf,
        chamadas: Rc<RefCell<Vec<&'static str>>>,
        no_instante: Rc<RefCell<Option<String>>>,
    }
    impl PassosDoSistema for Foto {
        fn parar_versao_atual(&mut self) -> Result<(), String> {
            self.chamadas.borrow_mut().push("parar");
            Ok(())
        }
        fn repor_binario(&mut self) -> Result<(), String> {
            self.chamadas.borrow_mut().push("repor");
            let lido = std::fs::read_to_string(self.alvo.join("config.yml")).ok();
            *self.no_instante.borrow_mut() = lido;
            Ok(())
        }
        fn validar_versao(&mut self) -> Result<(), String> {
            self.chamadas.borrow_mut().push("validar");
            Ok(())
        }
    }
    let chamadas = Rc::new(RefCell::new(Vec::new()));
    let no_instante = Rc::new(RefCell::new(None));
    let mut sistema = Foto {
        alvo: alvo.clone(),
        chamadas: Rc::clone(&chamadas),
        no_instante: Rc::clone(&no_instante),
    };

    let execucao =
        executar(&atualizacao, &plano, &backup_dir, &alvo, &mut sistema).expect("executa");

    assert_eq!(chamadas.borrow().as_slice(), &["parar", "repor", "validar"]);
    assert_eq!(
        execucao.concluidos,
        vec![
            PassoRollback::PararVersaoAtual,
            PassoRollback::RestaurarDados,
            PassoRollback::RestaurarBinario,
            PassoRollback::ValidarVersao,
        ]
    );
    let restauracao = execucao.restauracao.expect("restaurou os dados");
    assert_eq!(restauracao.arquivos, 2);
    let lido = no_instante.borrow().clone().expect("fotografou o alvo");
    assert_eq!(
        lido, "nome: Garra\nidioma: pt\n",
        "o binário só pode ser reposto com os dados já restaurados"
    );
    let atual = std::fs::read_to_string(alvo.join("config.yml")).expect("alvo");
    assert_eq!(atual, "nome: Garra\nidioma: pt\n");
}

/// Falha ao parar o processo: nada é restaurado e o binário não é tocado.
#[test]
fn falha_ao_parar_nao_restaura_nem_troca_binario() {
    let base = base_teste("falha-parar");
    let (atualizacao, plano, backup_dir, alvo) = plano_restaurando_dados(&base);
    let chamadas = Rc::new(RefCell::new(Vec::new()));
    let mut sistema = SistemaComFalha {
        falha_em: "parar",
        chamadas: Rc::clone(&chamadas),
    };

    let falha =
        executar(&atualizacao, &plano, &backup_dir, &alvo, &mut sistema).expect_err("parar falhou");

    match falha {
        FalhaRollback::Passo {
            passo,
            concluidos,
            motivo,
        } => {
            assert_eq!(passo, PassoRollback::PararVersaoAtual);
            assert!(concluidos.is_empty(), "{concluidos:?}");
            assert!(motivo.contains("processo"), "{motivo}");
        }
        outro => panic!("esperava falha de passo, veio {outro:?}"),
    }
    assert_eq!(chamadas.borrow().as_slice(), &["parar"]);
    let atual = std::fs::read_to_string(alvo.join("config.yml")).expect("alvo");
    assert!(atual.contains("modo: novo"), "alvo não podia ser tocado");
}

/// Backup adulterado depois do plano: a restauração recusa e o binário **não**
/// é reposto sobre dados no estado errado.
#[test]
fn falha_da_restauracao_impede_a_reposicao_do_binario() {
    let base = base_teste("falha-restauro");
    let (atualizacao, plano, backup_dir, alvo) = plano_restaurando_dados(&base);
    std::fs::write(
        backup_dir
            .join(super::backup::PASTA_DADOS)
            .join("config.yml"),
        b"nome: Outro\n",
    )
    .expect("sabota o backup");
    let chamadas = Rc::new(RefCell::new(Vec::new()));
    let mut sistema = SistemaDeTeste {
        chamadas: Rc::clone(&chamadas),
    };

    let falha = executar(&atualizacao, &plano, &backup_dir, &alvo, &mut sistema)
        .expect_err("restauracao recusa");

    match falha {
        FalhaRollback::Passo {
            passo, concluidos, ..
        } => {
            assert_eq!(passo, PassoRollback::RestaurarDados);
            assert_eq!(concluidos, vec![PassoRollback::PararVersaoAtual]);
        }
        outro => panic!("esperava falha de passo, veio {outro:?}"),
    }
    assert_eq!(
        chamadas.borrow().as_slice(),
        &["parar"],
        "o binário não pode ser reposto"
    );
    let atual = std::fs::read_to_string(alvo.join("config.yml")).expect("alvo");
    assert!(atual.contains("modo: novo"), "alvo não podia ser tocado");
}

/// Plano recusado não executa nada, mesmo que alguém o passe adiante.
#[test]
fn plano_recusado_nao_executa_nada() {
    let base = base_teste("plano-recusado");
    let (atualizacao, plano) = plano_somente_binario(&base);
    let recusado = PlanoRollback {
        decisao: Rollback::Recusado(MotivoRecusa::DadosNovosSemBackup),
        passos: Vec::new(),
        backup_usado: None,
    };
    let mut sistema = SistemaDeTeste::default();

    let falha = executar(
        &atualizacao,
        &recusado,
        &base.join("sem-backup"),
        &base.join("dados"),
        &mut sistema,
    )
    .expect_err("recusado");

    assert!(matches!(
        falha,
        FalhaRollback::PlanoRecusado(MotivoRecusa::DadosNovosSemBackup)
    ));
    assert!(sistema.chamadas().is_empty(), "{:?}", sistema.chamadas());
    assert_eq!(plano.decisao, Rollback::SomenteBinario);
}

/// Plano montado fora de ordem (binário antes dos dados) é recusado sem tocar
/// em nada: confiar no objeto seria o mesmo erro que montá-lo à mão.
///
/// O plano do teste carrega a prova real do backup, para que a única coisa
/// errada seja a ordem dos passos — sem isso a recusa viria da falta de prova
/// e o teste passaria sem exercitar a ordem.
#[test]
fn plano_com_binario_antes_dos_dados_recusa_sem_executar() {
    let base = base_teste("ordem-trocada");
    let (atualizacao, plano, backup_dir, alvo) = plano_restaurando_dados(&base);
    let torto = PlanoRollback {
        decisao: Rollback::RestaurarDadosEBinario,
        passos: vec![
            PassoRollback::PararVersaoAtual,
            PassoRollback::RestaurarBinario,
            PassoRollback::RestaurarDados,
            PassoRollback::ValidarVersao,
        ],
        backup_usado: plano.backup_usado,
    };
    let mut sistema = SistemaDeTeste::default();

    let falha = executar(&atualizacao, &torto, &backup_dir, &alvo, &mut sistema)
        .expect_err("ordem invalida");

    assert!(
        matches!(falha, FalhaRollback::PlanoIncoerente { .. }),
        "{falha:?}"
    );
    assert!(sistema.chamadas().is_empty(), "{:?}", sistema.chamadas());
    let atual = std::fs::read_to_string(alvo.join("config.yml")).expect("alvo");
    assert!(atual.contains("modo: novo"), "alvo não podia ser tocado");
}

/// Plano que restaura dados sem a prova fresca do backup é incoerente: a
/// execução não pode "descobrir" o backup por conta própria.
#[test]
fn plano_restaurando_dados_sem_prova_de_backup_recusa() {
    let base = base_teste("sem-prova");
    let (atualizacao, _plano) = plano_somente_binario(&base);
    let sem_prova = PlanoRollback {
        decisao: Rollback::RestaurarDadosEBinario,
        passos: vec![
            PassoRollback::PararVersaoAtual,
            PassoRollback::RestaurarDados,
            PassoRollback::RestaurarBinario,
            PassoRollback::ValidarVersao,
        ],
        backup_usado: None,
    };
    let mut sistema = SistemaDeTeste::default();

    let falha = executar(
        &atualizacao,
        &sem_prova,
        &base.join("sem-backup"),
        &base.join("dados"),
        &mut sistema,
    )
    .expect_err("sem prova");

    assert!(
        matches!(falha, FalhaRollback::PlanoIncoerente { .. }),
        "{falha:?}"
    );
    assert!(sistema.chamadas().is_empty(), "{:?}", sistema.chamadas());
}

/// Passo repetido não é ordem válida: dois `RestaurarDados` trocariam o alvo
/// duas vezes, e o segundo usaria um backup que já não é o estado do alvo.
#[test]
fn plano_com_passo_repetido_recusa() {
    let base = base_teste("repetido");
    let (atualizacao, plano) = plano_somente_binario(&base);
    let repetido = PlanoRollback {
        decisao: Rollback::SomenteBinario,
        passos: vec![
            PassoRollback::PararVersaoAtual,
            PassoRollback::RestaurarBinario,
            PassoRollback::RestaurarBinario,
            PassoRollback::ValidarVersao,
        ],
        backup_usado: plano.backup_usado,
    };
    let mut sistema = SistemaDeTeste::default();

    let falha = executar(
        &atualizacao,
        &repetido,
        &base.join("sem-backup"),
        &base.join("dados"),
        &mut sistema,
    )
    .expect_err("passo repetido");

    assert!(
        matches!(falha, FalhaRollback::PlanoIncoerente { .. }),
        "{falha:?}"
    );
    assert!(sistema.chamadas().is_empty(), "{:?}", sistema.chamadas());
}

/// O retrato da execução é o do plano: a decisão devolvida é a que rodou.
#[test]
fn execucao_devolve_a_decisao_do_plano() {
    let base = base_teste("decisao");
    let (atualizacao, plano, backup_dir, alvo) = plano_restaurando_dados(&base);
    let mut sistema = SistemaDeTeste::default();

    let ExecucaoRollback {
        decisao,
        concluidos,
        ..
    } = executar(&atualizacao, &plano, &backup_dir, &alvo, &mut sistema).expect("executa");

    assert_eq!(decisao, Rollback::RestaurarDadosEBinario);
    assert_eq!(concluidos.len(), 4);
}
