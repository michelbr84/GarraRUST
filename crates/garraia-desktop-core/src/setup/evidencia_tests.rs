//! Testes do documento de evidencia do teste de conversa (#2092, S09).
//!
//! A evidencia e **observada pelo canal** e gravada em disco; a tela so pede a
//! validacao. Estes testes travam o contrato do arquivo: ausente e ausencia
//! (nao erro), documento adulterado e recusa, e o que sai do disco e
//! exatamente o que [`EvidenciaConversa`] espera.

use super::conversa::{Desfecho, EvidenciaConversa};
use super::escolhas::{Backend, Canal};
use super::evidencia::*;

fn backend() -> Backend {
    Backend::online("openai/gpt-4o-mini").expect("modelo valido")
}

fn evidencia() -> EvidenciaGravada {
    EvidenciaGravada::novo(
        "garra-setup-0000000000000001",
        Canal::Telegram,
        "chat-42",
        &backend(),
        "0.6.0",
        "inst-1",
        "rev-a",
        990,
        Desfecho::Entregue {
            eco_do_id: Some("garra-setup-0000000000000001".to_string()),
            resposta_vazia: false,
        },
    )
    .expect("evidencia valida")
}

/// Diretorio descartavel, sem tocar no config real do produto.
fn dir_tmp(nome: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("garra-evidencia-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("criar diretorio de teste");
    dir
}

#[test]
fn arquivo_ausente_e_ausencia_e_nao_erro() {
    let dir = dir_tmp("ausente");
    let lido = ler_evidencia(&dir).expect("ausente nao e erro");
    assert!(lido.is_none(), "sem arquivo nao ha evidencia");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn grava_e_le_a_mesma_evidencia() {
    let dir = dir_tmp("redondo");
    let ev = evidencia();
    gravar_evidencia(&dir, &ev).expect("gravar");
    let lido = ler_evidencia(&dir).expect("ler").expect("presente");
    assert_eq!(lido, ev, "o disco devolve o que foi gravado");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn o_disco_entrega_o_tipo_que_o_aceite_avalia() {
    let dir = dir_tmp("conversao");
    gravar_evidencia(&dir, &evidencia()).expect("gravar");
    let conv: EvidenciaConversa = ler_evidencia(&dir)
        .expect("ler")
        .expect("presente")
        .para_conversa();
    assert_eq!(conv.id_teste, "garra-setup-0000000000000001");
    assert_eq!(conv.canal, Canal::Telegram);
    assert_eq!(conv.chat, "chat-42");
    assert_eq!(conv.coletada_em, 990);
    assert_eq!(
        conv.desfecho,
        Desfecho::Entregue {
            eco_do_id: Some("garra-setup-0000000000000001".to_string()),
            resposta_vazia: false,
        }
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn campo_desconhecido_no_arquivo_e_recusa() {
    let dir = dir_tmp("desconhecido");
    let mut ev = serde_json::to_value(evidencia()).expect("json");
    ev["token"] = serde_json::json!("segredo-colado-a-mao");
    std::fs::write(arquivo_evidencia(&dir), serde_json::to_vec(&ev).unwrap()).unwrap();
    let lido = ler_evidencia(&dir);
    assert!(lido.is_err(), "campo desconhecido nao entra em vigor");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn versao_incompativel_e_recusa() {
    let dir = dir_tmp("versao");
    let mut ev = serde_json::to_value(evidencia()).expect("json");
    ev["versao"] = serde_json::json!(99);
    std::fs::write(arquivo_evidencia(&dir), serde_json::to_vec(&ev).unwrap()).unwrap();
    let lido = ler_evidencia(&dir);
    assert!(lido.is_err(), "documento de outra versao nao vale");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn identidade_vazia_no_arquivo_e_recusa() {
    let dir = dir_tmp("vazio");
    let mut ev = serde_json::to_value(evidencia()).expect("json");
    ev["instalacao"] = serde_json::json!("   ");
    std::fs::write(arquivo_evidencia(&dir), serde_json::to_vec(&ev).unwrap()).unwrap();
    let lido = ler_evidencia(&dir);
    assert!(lido.is_err(), "instalacao em branco nao identifica nada");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn gravacao_invalida_nao_apaga_o_arquivo_anterior() {
    let dir = dir_tmp("intacto");
    gravar_evidencia(&dir, &evidencia()).expect("gravar a boa");
    let antes = std::fs::read(arquivo_evidencia(&dir)).expect("ler bytes");
    let invalida = EvidenciaGravada::novo(
        "sem-prefixo",
        Canal::Telegram,
        "chat-42",
        &backend(),
        "0.6.0",
        "inst-1",
        "rev-a",
        990,
        Desfecho::SemResposta,
    );
    assert!(invalida.is_err(), "id sem prefixo e recusado na montagem");
    let depois = std::fs::read(arquivo_evidencia(&dir)).expect("ler bytes de novo");
    assert_eq!(antes, depois, "recusa nao toca no disco");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn evidencia_so_de_canal_externo() {
    assert!(
        EvidenciaGravada::novo(
            "garra-setup-0000000000000002",
            Canal::Nenhum,
            "chat-42",
            &backend(),
            "0.6.0",
            "inst-1",
            "rev-a",
            990,
            Desfecho::SemResposta,
        )
        .is_err(),
        "o chat do app nao produz evidencia de canal externo"
    );
}

// ---------------------------------------------------------------------------
// Produtor: o canal observa a resposta e grava a evidencia (#2092, S09)
// ---------------------------------------------------------------------------

fn ctx() -> super::conversa::Contexto {
    super::conversa::Contexto {
        canal: Canal::Telegram,
        chat: "chat-42".to_string(),
        backend: backend(),
        versao_programa: "0.6.0".to_string(),
        instalacao: "inst-1".to_string(),
        revisao_config: "rev-a".to_string(),
        agora: 990,
    }
}

/// Prova de transporte ate a fase pedida, no canal e chat do contexto.
fn prova_ate(fase: crate::instalacao::canais::Fase) -> crate::instalacao::canais::Prova {
    use crate::instalacao::canais::{Evento, Fase, Prova, TELEGRAM};
    let id = "garra-setup-0000000000000001";
    let mut prova = Prova::abrir(TELEGRAM, id, "chat-42").expect("prova abre");
    let mut fases = vec![Fase::Recebida, Fase::Processada, Fase::Respondida];
    while let Some(f) = fases.first().copied() {
        prova
            .registrar(&Evento {
                canal: TELEGRAM.to_string(),
                correlacao: id.to_string(),
                chat: "chat-42".to_string(),
                fase: f,
            })
            .expect("evento em ordem");
        fases.remove(0);
        if f == fase {
            break;
        }
    }
    prova
}

fn obs(eco: Option<&str>) -> Observacao {
    Observacao {
        canal: Canal::Telegram,
        chat: "chat-42".to_string(),
        eco_do_id: eco.map(str::to_string),
        resposta_vazia: false,
    }
}

#[test]
fn observacao_correlacionada_do_canal_grava_entregue() {
    use crate::instalacao::canais::Fase;
    let dir = dir_tmp("observacao-entregue");
    let id = "garra-setup-0000000000000001";
    let ev = registrar_observacao(
        &dir,
        &ctx(),
        id,
        &prova_ate(Fase::Respondida),
        &obs(Some(id)),
    )
    .expect("observacao correlacionada grava");
    assert_eq!(ev.id_teste, id);
    assert_eq!(ev.canal, Canal::Telegram);
    assert_eq!(ev.chat, "chat-42");
    assert_eq!(ev.coletada_em, 990);
    assert_eq!(
        ev.desfecho,
        Desfecho::Entregue {
            eco_do_id: Some(id.to_string()),
            resposta_vazia: false,
        }
    );
    let lido = ler_evidencia(&dir).expect("ler").expect("arquivo escrito");
    assert_eq!(lido, ev, "o disco guarda o que o canal observou");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn resposta_em_outro_chat_nao_vira_evidencia() {
    use crate::instalacao::canais::Fase;
    let dir = dir_tmp("observacao-outro-chat");
    let id = "garra-setup-0000000000000001";
    let mut o = obs(Some(id));
    o.chat = "chat-intruso".to_string();
    let r = registrar_observacao(&dir, &ctx(), id, &prova_ate(Fase::Respondida), &o);
    match r {
        Err(ErroObservacao::ChatDiferente { esperado, recebido }) => {
            assert_eq!(esperado, "chat-42");
            assert_eq!(recebido, "chat-intruso");
        }
        other => panic!("resposta de outro chat nao pode gravar: {other:?}"),
    }
    assert!(
        ler_evidencia(&dir).expect("ler").is_none(),
        "recusa nao cria arquivo"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn resposta_em_outro_canal_nao_vira_evidencia() {
    use crate::instalacao::canais::Fase;
    let dir = dir_tmp("observacao-outro-canal");
    let id = "garra-setup-0000000000000001";
    let mut o = obs(Some(id));
    o.canal = Canal::Whatsapp;
    let r = registrar_observacao(&dir, &ctx(), id, &prova_ate(Fase::Respondida), &o);
    match r {
        Err(ErroObservacao::CanalDiferente { esperado, recebido }) => {
            assert_eq!(esperado, Canal::Telegram);
            assert_eq!(recebido, Canal::Whatsapp);
        }
        other => panic!("resposta de outro canal nao pode gravar: {other:?}"),
    }
    assert!(
        ler_evidencia(&dir).expect("ler").is_none(),
        "recusa nao cria arquivo"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sem_eco_grava_resposta_sem_correlacao() {
    use crate::instalacao::canais::Fase;
    let dir = dir_tmp("observacao-sem-eco");
    let id = "garra-setup-0000000000000001";
    let ev = registrar_observacao(&dir, &ctx(), id, &prova_ate(Fase::Respondida), &obs(None))
        .expect("sem eco ainda e uma observacao");
    assert_eq!(ev.desfecho, Desfecho::RespostaSemCorrelacao);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn prova_incompleta_grava_sem_resposta() {
    use crate::instalacao::canais::Fase;
    let dir = dir_tmp("observacao-incompleta");
    let id = "garra-setup-0000000000000001";
    let ev = registrar_observacao(&dir, &ctx(), id, &prova_ate(Fase::Recebida), &obs(Some(id)))
        .expect("prova incompleta ainda grava o que houve");
    assert_eq!(ev.desfecho, Desfecho::SemResposta);
    let _ = std::fs::remove_dir_all(&dir);
}
