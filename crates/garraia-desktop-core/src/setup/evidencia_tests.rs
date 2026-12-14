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
