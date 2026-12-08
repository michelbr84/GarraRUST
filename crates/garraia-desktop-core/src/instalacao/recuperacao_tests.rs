//! Testes da decisão de rollback do Setup (#2085, S02).
//!
//! A regra que estrutura estes testes: rollback nunca é "voltar o binário e
//! rezar". Quando a versão nova já migrou os dados para um esquema mais novo,
//! voltar o binário antigo por cima desses dados quebra a instalação. Nesse
//! caso o rollback só é oferecido com a restauração de um backup de dados
//! verificado; sem backup, a resposta é recusar e seguir com correção.

use super::recuperacao::{MotivoRecusa, PassoRollback, PedidoRollback, Rollback, decidir};

fn pedido(esquema_instalado: u32, esquema_anterior: u32) -> PedidoRollback {
    PedidoRollback {
        esquema_instalado,
        esquema_anterior,
        binario_anterior: true,
        backup_dados_verificado: false,
    }
}

#[test]
fn dados_no_mesmo_esquema_trocam_so_o_binario() {
    let r = decidir(pedido(7, 7));
    assert_eq!(r, Rollback::SomenteBinario);
    assert_eq!(
        r.passos(),
        vec![
            PassoRollback::PararVersaoAtual,
            PassoRollback::RestaurarBinario,
            PassoRollback::ValidarVersao
        ]
    );
}

#[test]
fn esquema_migrado_sem_backup_verificado_recusa_o_rollback() {
    let r = decidir(pedido(8, 7));
    assert_eq!(r, Rollback::Recusado(MotivoRecusa::DadosNovosSemBackup));
    assert!(r.passos().is_empty());
}

#[test]
fn esquema_migrado_com_backup_verificado_restaura_dados_antes_do_binario() {
    let mut p = pedido(8, 7);
    p.backup_dados_verificado = true;
    let r = decidir(p);
    assert_eq!(r, Rollback::RestaurarDadosEBinario);
    assert_eq!(
        r.passos(),
        vec![
            PassoRollback::PararVersaoAtual,
            PassoRollback::RestaurarDados,
            PassoRollback::RestaurarBinario,
            PassoRollback::ValidarVersao,
        ]
    );
}

#[test]
fn backup_nao_verificado_nao_conta_como_backup() {
    // A flag é única e explícita: quem monta o pedido tem de provar o digest.
    // Um backup presente mas não verificado é tratado como ausente.
    let mut p = pedido(9, 6);
    p.backup_dados_verificado = false;
    assert_eq!(
        decidir(p),
        Rollback::Recusado(MotivoRecusa::DadosNovosSemBackup)
    );
}

#[test]
fn sem_binario_anterior_nao_ha_rollback_mesmo_com_dados_compativeis() {
    let mut p = pedido(7, 7);
    p.binario_anterior = false;
    assert_eq!(
        decidir(p),
        Rollback::Recusado(MotivoRecusa::SemBinarioAnterior)
    );
}

#[test]
fn dados_mais_antigos_que_o_binario_anterior_recusam_em_vez_de_adivinhar() {
    let r = decidir(pedido(5, 7));
    assert_eq!(r, Rollback::Recusado(MotivoRecusa::EsquemaInesperado));
}

#[test]
fn esquema_invalido_ou_binario_ausente_prevalece_a_recusa_mais_segura() {
    let mut p = pedido(8, 7);
    p.binario_anterior = false;
    p.backup_dados_verificado = true;
    // Sem binário anterior não há o que restaurar, mesmo com backup bom.
    assert_eq!(
        decidir(p),
        Rollback::Recusado(MotivoRecusa::SemBinarioAnterior)
    );
}

#[test]
fn apenas_rollback_viavel_tem_passos() {
    assert!(decidir(pedido(7, 7)).viavel());
    let mut com_backup = pedido(8, 7);
    com_backup.backup_dados_verificado = true;
    assert!(decidir(com_backup).viavel());
    assert!(!decidir(pedido(8, 7)).viavel());
}
