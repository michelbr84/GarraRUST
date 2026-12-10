//! #2138: duas chamadas de ferramenta no MESMO lote de streaming.
//!
//! O `/v1/chat/completions` em streaming nao delimita bloco. Um servidor
//! OpenAI-compativel pode abrir a segunda chamada sem ter fechado a
//! primeira — e um `ToolUseStart` atras do outro era exatamente o que o
//! acumulador do turno nao sabia tratar: ele guarda UMA chamada por vez, e
//! a segunda sobrescrevia a primeira. So a ultima rodava.

use super::*;

/// Provider que emite, num unico turno de streaming, duas chamadas de
/// ferramenta **sem `ContentBlockStop` entre elas** — o pior formato que um
/// servidor OpenAI-compativel produz. Na segunda volta encerra com texto.
pub(super) struct DuasChamadasSemFecho {
    voltas: std::sync::atomic::AtomicUsize,
}

impl DuasChamadasSemFecho {
    fn nova() -> Self {
        Self {
            voltas: std::sync::atomic::AtomicUsize::new(0),
        }
    }
}

#[async_trait::async_trait]
impl LlmProvider for DuasChamadasSemFecho {
    fn provider_id(&self) -> &str {
        "duas_chamadas_sem_fecho"
    }

    async fn complete(&self, _request: &LlmRequest) -> Result<LlmResponse> {
        Err(Error::Agent(
            "o teste e do caminho de streaming".to_string(),
        ))
    }

    async fn stream_complete(
        &self,
        _request: &LlmRequest,
    ) -> Result<Pin<Box<dyn Stream<Item = Result<StreamEvent>> + Send>>> {
        let volta = self
            .voltas
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let eventos: Vec<Result<StreamEvent>> = if volta == 0 {
            vec![
                Ok(StreamEvent::ToolUseStart {
                    index: 0,
                    id: "call_a".to_string(),
                    name: "sonda_a".to_string(),
                }),
                Ok(StreamEvent::InputJsonDelta("{}".to_string())),
                Ok(StreamEvent::ToolUseStart {
                    index: 1,
                    id: "call_b".to_string(),
                    name: "sonda_b".to_string(),
                }),
                Ok(StreamEvent::InputJsonDelta("{}".to_string())),
                Ok(StreamEvent::MessageDelta {
                    stop_reason: Some("tool_use".to_string()),
                    usage: None,
                }),
                Ok(StreamEvent::MessageStop),
            ]
        } else {
            vec![
                Ok(StreamEvent::TextDelta("as duas rodaram".to_string())),
                Ok(StreamEvent::MessageDelta {
                    stop_reason: Some("end_turn".to_string()),
                    usage: None,
                }),
                Ok(StreamEvent::MessageStop),
            ]
        };
        Ok(Box::pin(futures::stream::iter(eventos)))
    }

    async fn health_check(&self) -> Result<bool> {
        Ok(true)
    }
}

/// #2138 (b): as DUAS chamadas rodam. Antes do fix a `sonda_a` sumia — o
/// `ToolUseStart` da `sonda_b` tomava o lugar dela no acumulador.
#[tokio::test]
async fn duas_chamadas_no_mesmo_lote_executam_as_duas() {
    let runtime = AgentRuntime::new();
    runtime.register_provider(std::sync::Arc::new(DuasChamadasSemFecho::nova()));

    let rodou_a = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let rodou_b = Arc::new(std::sync::atomic::AtomicBool::new(false));
    runtime.register_tool(Box::new(SondaComNome {
        nome: "sonda_a".to_string(),
        executou: rodou_a.clone(),
    }));
    runtime.register_tool(Box::new(SondaComNome {
        nome: "sonda_b".to_string(),
        executou: rodou_b.clone(),
    }));

    let resposta = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        turno_de_streaming(&runtime, "sessao-2138"),
    )
    .await
    .expect("sem giro infinito")
    .expect("o turno tem de completar");

    assert!(resposta.contains("as duas rodaram"), "veio: {resposta:?}");
    assert!(
        rodou_a.load(std::sync::atomic::Ordering::SeqCst),
        "a PRIMEIRA chamada do lote foi engolida pelo acumulador"
    );
    assert!(
        rodou_b.load(std::sync::atomic::Ordering::SeqCst),
        "a segunda chamada do lote nao rodou"
    );
}
