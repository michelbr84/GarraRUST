//! Testes da vista de execução do download e da recuperação (#2085, S02).
//!
//! A issue exige download retomável/cancelável e "falha parcial mantém a versão
//! anterior utilizável ou oferece recuperação clara". O que se prova aqui é que
//! a vista da tela deriva o progresso do estado real do [`Download`] (nunca de
//! uma conta paralela da interface), que o parcial cancelado é retomado do byte
//! correto e que a recuperação exibida é exatamente a decisão de
//! [`super::recuperacao`], com os passos na ordem segura.

use super::download::Download;
use super::execucao_vista::{FaseExecucao, vista};
use super::recuperacao::{MotivoRecusa, PedidoRollback, Rollback, decidir};

const TOTAL: u64 = 40_000_000;

/// Download em andamento com o parcial informado.
fn baixando(baixado: u64) -> Download {
    let mut d = Download::iniciar(TOTAL).expect("total valido");
    if baixado > 0 {
        d.receber(baixado).expect("parcial dentro do total");
    }
    d
}

fn nada_a_restaurar() -> PedidoRollback {
    PedidoRollback {
        esquema_instalado: 7,
        esquema_anterior: 7,
        binario_anterior: false,
        backup_dados_verificado: false,
    }
}

#[test]
fn baixando_mostra_progresso_e_permite_cancelar() {
    let v = vista(&baixando(TOTAL / 4), None);
    assert_eq!(v.fase, FaseExecucao::Baixando);
    assert_eq!(v.baixado, 10_000_000);
    assert_eq!(v.total, TOTAL);
    assert_eq!(v.falta_bytes, 30_000_000);
    assert_eq!(v.percentual, 25);
    assert!(v.pode_cancelar);
    assert!(!v.pode_retomar, "nada a retomar enquanto esta baixando");
    assert!(!v.pode_reiniciar, "reiniciar no meio descartaria o parcial");
    assert_eq!(v.retomada_de, None);
    assert!(!v.verificacao_pendente);
}

#[test]
fn cancelado_com_parcial_retoma_do_byte_existente() {
    let mut d = baixando(10_000_000);
    d.cancelar();
    let v = vista(&d, None);
    assert_eq!(v.fase, FaseExecucao::Cancelado);
    assert!(v.pode_retomar);
    assert!(!v.pode_cancelar, "ja esta cancelado");
    assert!(v.pode_reiniciar);
    assert_eq!(v.retomada_de, Some(10_000_000));
}

#[test]
fn falha_de_rede_com_parcial_retoma_e_nao_zera() {
    let mut d = baixando(7_000_001);
    d.falhar("rede caiu");
    let v = vista(&d, None);
    assert_eq!(v.fase, FaseExecucao::Falhou);
    assert_eq!(v.baixado, 7_000_001, "parcial preservado para retomada");
    assert!(v.pode_retomar);
    assert_eq!(v.retomada_de, Some(7_000_001));
}

#[test]
fn falha_sem_byte_baixado_so_oferece_recomecar() {
    let mut d = baixando(0);
    d.falhar("rede caiu");
    let v = vista(&d, None);
    assert_eq!(v.fase, FaseExecucao::Falhou);
    assert!(!v.pode_retomar, "nao ha parcial de onde retomar");
    assert!(v.pode_reiniciar);
    assert_eq!(v.retomada_de, None);
}

#[test]
fn download_completo_so_pede_verificacao() {
    let v = vista(&baixando(TOTAL), None);
    assert_eq!(v.fase, FaseExecucao::Verificando);
    assert_eq!(v.percentual, 100);
    assert_eq!(v.falta_bytes, 0);
    assert!(!v.pode_cancelar);
    assert!(!v.pode_retomar);
    assert!(!v.pode_reiniciar);
    assert!(v.verificacao_pendente);
}

#[test]
fn recuperacao_ausente_quando_a_troca_ainda_nao_aconteceu() {
    let v = vista(&baixando(1_000), None);
    assert!(v.recuperacao.is_none());
}

#[test]
fn recuperacao_recusada_explica_o_motivo_e_nao_inventa_passos() {
    let r = decidir(nada_a_restaurar());
    assert_eq!(r, Rollback::Recusado(MotivoRecusa::SemBinarioAnterior));
    let v = vista(&baixando(TOTAL), Some(r));
    let rec = v.recuperacao.expect("recuperacao exibida");
    assert!(!rec.viavel);
    assert_eq!(rec.motivo.as_deref(), Some("sem_binario_anterior"));
    assert!(rec.passos.is_empty());
}

#[test]
fn rollback_com_dados_migrados_restaura_dados_antes_do_binario() {
    let r = decidir(PedidoRollback {
        esquema_instalado: 8,
        esquema_anterior: 7,
        binario_anterior: true,
        backup_dados_verificado: true,
    });
    assert_eq!(r, Rollback::RestaurarDadosEBinario);
    let v = vista(&baixando(TOTAL), Some(r));
    let rec = v.recuperacao.expect("recuperacao exibida");
    assert!(rec.viavel);
    assert_eq!(rec.motivo, None);
    assert_eq!(
        rec.passos,
        vec![
            "parar_versao_atual",
            "restaurar_dados",
            "restaurar_binario",
            "validar_versao",
        ],
        "dados antes do binario; validar por ultimo"
    );
}

#[test]
fn percentual_trunca_para_baixo_e_nunca_passa_de_cem() {
    let mut d = baixando(1);
    let v = vista(&d, None);
    assert_eq!(v.percentual, 0, "1 byte de 40 MB nao e 1%");
    d.receber(TOTAL - 1).expect("fecha o total");
    let v = vista(&d, None);
    assert_eq!(v.percentual, 100);
    assert_eq!(v.fase, FaseExecucao::Verificando);
}
