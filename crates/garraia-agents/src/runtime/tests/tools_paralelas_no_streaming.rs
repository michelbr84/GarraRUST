use super::super::AgentRuntime;
use super::{EcoInteiroTool, inicios_casados_com_fins, turno_de_streaming_com_eventos};
use crate::exec_context::ExecContext;
use crate::providers::{
    ChatRole, ContentBlock, LlmProvider, LlmRequest, LlmResponse, MessagePart, StreamEvent,
};
use futures::Stream;
use garraia_common::Result;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Volta 0: DUAS chamadas no mesmo turno, na forma que um stream
/// OpenAI-compatible entrega (visto no fio com llama-server): inicio e
/// argumentos da chamada 0, inicio e argumentos da chamada 1, e um unico
/// `ContentBlockStop` no fim, vindo do `finish_reason: "tool_calls"`.
/// Volta 1: texto. O `complete()` falha para o teste nao passar pelo batch.
struct DuasChamadasEmStreaming {
    /// `true`: o servidor repete o inicio (mesmo `index`, mesmo `id`) antes de
    /// cada pedaco de argumento, como fazem alguns backends OpenAI-compatible.
    repete_inicio: bool,
    intercalado: bool,
    mesmo_indice: bool,
    voltas: AtomicUsize,
    resultados: std::sync::Mutex<Vec<String>>,
}

#[async_trait::async_trait]
impl LlmProvider for DuasChamadasEmStreaming {
    fn provider_id(&self) -> &str {
        "duas_chamadas_em_streaming"
    }

    async fn complete(&self, _request: &LlmRequest) -> Result<LlmResponse> {
        Err(garraia_common::Error::Agent(
            "o teste exige o ramo de streaming; o batch nao pode rodar".into(),
        ))
    }

    async fn stream_complete(
        &self,
        request: &LlmRequest,
    ) -> Result<Pin<Box<dyn Stream<Item = Result<StreamEvent>> + Send>>> {
        for m in &request.messages {
            if let (ChatRole::User, MessagePart::Parts(blocos)) = (&m.role, &m.content) {
                for b in blocos {
                    if let ContentBlock::ToolResult { content, .. } = b {
                        self.resultados.lock().expect("lock").push(content.clone());
                    }
                }
            }
        }
        let volta = self.voltas.fetch_add(1, Ordering::SeqCst);
        let inicio_a = || {
            Ok(StreamEvent::ToolUseStart {
                index: 0,
                id: "chamada-a".to_string(),
                name: "eco_inteiro".to_string(),
            })
        };
        let de = |index: usize, id: &str, nome: &str| {
            Ok(StreamEvent::ToolUseStart {
                index,
                id: id.to_string(),
                name: nome.to_string(),
            })
        };
        let arg = |j: &str| Ok(StreamEvent::InputJsonDelta(j.to_string()));
        let eventos = if volta == 0 && self.intercalado {
            // Duas chamadas com os argumentos intercalados, como o parser do
            // `openai.rs` as entrega: cada pedaco sem id vem depois do
            // marcador de retomada do seu indice.
            vec![
                de(0, "chamada-a", "eco_inteiro"),
                de(1, "chamada-b", "eco_inteiro"),
                de(0, "", ""),
                arg(r#"{"n":"#),
                de(1, "", ""),
                arg(r#"{"n":2"#),
                de(0, "", ""),
                arg("11}"),
                de(1, "", ""),
                arg("2}"),
                Ok(StreamEvent::MessageStop),
            ]
        } else if volta == 0 && self.mesmo_indice {
            // Servidor que manda toda chamada com `index: 0` e ids diferentes.
            vec![
                de(0, "chamada-a", "eco_inteiro"),
                arg(r#"{"n":11}"#),
                de(0, "chamada-b", "eco_inteiro"),
                arg(r#"{"n":22}"#),
                // Retomada de um indice que nunca teve inicio: descartada.
                de(7, "", ""),
                arg(r#"{"lixo":1}"#),
                Ok(StreamEvent::MessageStop),
            ]
        } else if volta == 0 && self.repete_inicio {
            vec![
                inicio_a(),
                Ok(StreamEvent::InputJsonDelta(r#"{"n":"#.to_string())),
                inicio_a(),
                Ok(StreamEvent::InputJsonDelta("1".to_string())),
                inicio_a(),
                Ok(StreamEvent::InputJsonDelta("1}".to_string())),
                Ok(StreamEvent::ContentBlockStop { index: 0 }),
                Ok(StreamEvent::MessageStop),
            ]
        } else if volta == 0 {
            vec![
                Ok(StreamEvent::ToolUseStart {
                    index: 0,
                    id: "chamada-a".to_string(),
                    name: "eco_inteiro".to_string(),
                }),
                Ok(StreamEvent::InputJsonDelta(r#"{"n":"#.to_string())),
                Ok(StreamEvent::InputJsonDelta("11}".to_string())),
                Ok(StreamEvent::ToolUseStart {
                    index: 1,
                    id: "chamada-b".to_string(),
                    name: "eco_inteiro".to_string(),
                }),
                Ok(StreamEvent::InputJsonDelta(r#"{"n":22}"#.to_string())),
                Ok(StreamEvent::ContentBlockStop { index: 0 }),
                Ok(StreamEvent::MessageStop),
            ]
        } else {
            vec![
                Ok(StreamEvent::TextDelta("concluido".to_string())),
                Ok(StreamEvent::MessageStop),
            ]
        };
        Ok(Box::pin(futures::stream::iter(eventos)))
    }

    async fn health_check(&self) -> Result<bool> {
        Ok(true)
    }
}

/// Antes da correcao o inicio da segunda chamada apagava a primeira: so a
/// `chamada-b` rodava e o modelo nunca recebia o resultado da `chamada-a`.
#[tokio::test]
async fn duas_chamadas_no_mesmo_turno_de_streaming_rodam_as_duas() {
    let rt = AgentRuntime::new();
    rt.register_tool(Box::new(EcoInteiroTool));
    let provider = Arc::new(DuasChamadasEmStreaming {
        repete_inicio: false,
        intercalado: false,
        mesmo_indice: false,
        voltas: AtomicUsize::new(0),
        resultados: std::sync::Mutex::new(Vec::new()),
    });
    rt.register_provider(provider.clone());

    let (resultado, eventos) =
        turno_de_streaming_com_eventos(&rt, "sessao-paralelas", &ExecContext::default()).await;
    let resposta = resultado.expect("turno");
    assert!(resposta.contains("concluido"), "{resposta}");

    assert_eq!(
        inicios_casados_com_fins(&eventos),
        ["eco_inteiro", "eco_inteiro"],
        "as duas chamadas tem de rodar: {eventos:?}"
    );
    let resultados = provider.resultados.lock().expect("lock").clone();
    assert!(
        resultados.iter().any(|r| r == "11") && resultados.iter().any(|r| r == "22"),
        "o modelo tem de receber os dois resultados: {resultados:?}"
    );
}

/// Servidor que repete o inicio da MESMA chamada a cada pedaco de argumento:
/// continua sendo uma chamada so, com os argumentos inteiros. Fechar a pendente
/// a cada inicio transformava os tres pedacos em tres chamadas de JSON partido.
#[tokio::test]
async fn inicio_repetido_da_mesma_chamada_nao_vira_varias() {
    let rt = AgentRuntime::new();
    rt.register_tool(Box::new(EcoInteiroTool));
    let provider = Arc::new(DuasChamadasEmStreaming {
        repete_inicio: true,
        intercalado: false,
        mesmo_indice: false,
        voltas: AtomicUsize::new(0),
        resultados: std::sync::Mutex::new(Vec::new()),
    });
    rt.register_provider(provider.clone());

    let (resultado, eventos) =
        turno_de_streaming_com_eventos(&rt, "sessao-inicio-repetido", &ExecContext::default())
            .await;
    resultado.expect("turno");
    assert_eq!(
        inicios_casados_com_fins(&eventos),
        ["eco_inteiro"],
        "uma chamada so: {eventos:?}"
    );
    let resultados = provider.resultados.lock().expect("lock").clone();
    assert_eq!(resultados, ["11"], "argumentos inteiros: {resultados:?}");
}

/// Argumentos de chamadas intercaladas (0,1,0,1) vao cada um para a sua
/// chamada. Antes, `InputJsonDelta` ia sempre para a ultima iniciada, e as duas
/// saiam com JSON partido.
#[tokio::test]
async fn argumentos_intercalados_vao_para_a_chamada_do_seu_indice() {
    for (intercalado, mesmo_indice) in [(true, false), (false, true)] {
        let rt = AgentRuntime::new();
        rt.register_tool(Box::new(EcoInteiroTool));
        let provider = Arc::new(DuasChamadasEmStreaming {
            repete_inicio: false,
            intercalado,
            mesmo_indice,
            voltas: AtomicUsize::new(0),
            resultados: std::sync::Mutex::new(Vec::new()),
        });
        rt.register_provider(provider.clone());
        let (resultado, eventos) =
            turno_de_streaming_com_eventos(&rt, "sessao-intercalada", &ExecContext::default())
                .await;
        resultado.expect("turno");
        assert_eq!(
            inicios_casados_com_fins(&eventos),
            ["eco_inteiro", "eco_inteiro"],
            "duas chamadas: {eventos:?}"
        );
        let resultados = provider.resultados.lock().expect("lock").clone();
        assert_eq!(resultados, ["11", "22"], "cada uma com os seus argumentos");
    }
}
