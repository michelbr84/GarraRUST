//! Testes da guarda do checkpoint vindo da tela (#2092).
//!
//! O que se prova: um documento montado pela webview nao promove etapa a
//! `validado` nem grava o aceite final; repetir o que o disco ja afirma e
//! rebaixar continuam permitidos.

use std::path::PathBuf;

use super::{
    CheckpointSetup, ErroCheckpointDaTela, EstadoEtapa, Etapa, Intencao, RecusaDaTela, Setup,
    VERSAO_CHECKPOINT, aceitar_checkpoint_da_tela, gravar_checkpoint, gravar_checkpoint_da_tela,
    ler_checkpoint,
};

fn dir_teste(nome: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "garra-da-tela-{}-{nome}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&d).expect("dir de teste");
    d
}

fn novo() -> CheckpointSetup {
    Setup::novo(Intencao::Instalar).checkpoint()
}

fn com(etapa: Etapa, estado: EstadoEtapa) -> CheckpointSetup {
    let mut cp = novo();
    cp.etapas.insert(etapa, estado);
    cp
}

#[test]
fn tela_nao_promove_o_teste_de_conversa_a_validado() {
    let gravado = com(Etapa::TesteConversa, EstadoEtapa::AguardandoAcao);
    let forjado = com(Etapa::TesteConversa, EstadoEtapa::Validado);
    assert_eq!(
        aceitar_checkpoint_da_tela(Some(&gravado), &forjado),
        Err(RecusaDaTela::EtapaPromovida {
            etapa: Etapa::TesteConversa
        })
    );
}

#[test]
fn sem_checkpoint_gravado_nenhuma_etapa_entra_validada() {
    for etapa in Etapa::TODAS {
        let forjado = com(etapa, EstadoEtapa::Validado);
        assert_eq!(
            aceitar_checkpoint_da_tela(None, &forjado),
            Err(RecusaDaTela::EtapaPromovida { etapa }),
            "{etapa:?}"
        );
    }
}

#[test]
fn tela_nao_grava_o_aceite_final() {
    let gravado = novo();
    let mut forjado = novo();
    forjado.concluido = true;
    assert_eq!(
        aceitar_checkpoint_da_tela(Some(&gravado), &forjado),
        Err(RecusaDaTela::AceitePromovido)
    );
    assert_eq!(
        aceitar_checkpoint_da_tela(None, &forjado),
        Err(RecusaDaTela::AceitePromovido)
    );
}

#[test]
fn repetir_o_que_o_disco_ja_afirma_passa() {
    let mut gravado = com(Etapa::TesteConversa, EstadoEtapa::Validado);
    gravado.concluido = true;
    assert_eq!(
        aceitar_checkpoint_da_tela(Some(&gravado), &gravado.clone()),
        Ok(())
    );
}

#[test]
fn rebaixar_e_estados_sem_evidencia_passam() {
    let mut gravado = com(Etapa::TesteConversa, EstadoEtapa::Validado);
    gravado.concluido = true;
    for estado in [
        EstadoEtapa::NaoIniciado,
        EstadoEtapa::EmAndamento,
        EstadoEtapa::AguardandoAcao,
        EstadoEtapa::Falhou,
        EstadoEtapa::Cancelado,
        EstadoEtapa::NaoSelecionado,
    ] {
        let proposto = com(Etapa::TesteConversa, estado);
        assert_eq!(
            aceitar_checkpoint_da_tela(Some(&gravado), &proposto),
            Ok(()),
            "{estado:?}"
        );
    }
}

#[test]
fn validada_em_outra_etapa_nao_autoriza_esta() {
    let gravado = com(Etapa::Preparacao, EstadoEtapa::Validado);
    let mut forjado = gravado.clone();
    forjado
        .etapas
        .insert(Etapa::TesteConversa, EstadoEtapa::Validado);
    assert_eq!(
        aceitar_checkpoint_da_tela(Some(&gravado), &forjado),
        Err(RecusaDaTela::EtapaPromovida {
            etapa: Etapa::TesteConversa
        })
    );
}

#[test]
fn versao_de_outro_formato_e_recusada() {
    let mut proposto = novo();
    proposto.versao = VERSAO_CHECKPOINT + 1;
    assert_eq!(
        aceitar_checkpoint_da_tela(None, &proposto),
        Err(RecusaDaTela::VersaoIncompativel {
            encontrada: VERSAO_CHECKPOINT + 1
        })
    );
}

#[test]
fn gravacao_recusada_deixa_o_arquivo_como_estava() {
    let dir = dir_teste("recusa-preserva");
    let gravado = com(Etapa::TesteConversa, EstadoEtapa::AguardandoAcao);
    gravar_checkpoint(&dir, &gravado).expect("gravar o estado inicial");

    let forjado = com(Etapa::TesteConversa, EstadoEtapa::Validado);
    let erro = gravar_checkpoint_da_tela(&dir, &forjado).expect_err("forja recusada");
    assert!(matches!(
        erro,
        ErroCheckpointDaTela::Recusa(RecusaDaTela::EtapaPromovida {
            etapa: Etapa::TesteConversa
        })
    ));
    assert_eq!(
        ler_checkpoint(&dir).expect("ler").expect("presente"),
        gravado
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn gravacao_aceita_chega_ao_disco() {
    let dir = dir_teste("aceita-grava");
    let proposto = com(Etapa::TesteConversa, EstadoEtapa::EmAndamento);
    gravar_checkpoint_da_tela(&dir, &proposto).expect("sem promocao, grava");
    assert_eq!(
        ler_checkpoint(&dir).expect("ler").expect("presente"),
        proposto
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn arquivo_ilegivel_nao_vira_pretexto_para_validar() {
    let dir = dir_teste("ilegivel");
    std::fs::write(super::arquivo_checkpoint(&dir), b"{ isto nao e json").expect("lixo");

    let forjado = com(Etapa::TesteConversa, EstadoEtapa::Validado);
    assert!(matches!(
        gravar_checkpoint_da_tela(&dir, &forjado),
        Err(ErroCheckpointDaTela::Recusa(
            RecusaDaTela::EtapaPromovida { .. }
        ))
    ));
    // Recomecar continua possivel.
    gravar_checkpoint_da_tela(&dir, &novo()).expect("jornada nova por cima do arquivo quebrado");
    std::fs::remove_dir_all(&dir).ok();
}
