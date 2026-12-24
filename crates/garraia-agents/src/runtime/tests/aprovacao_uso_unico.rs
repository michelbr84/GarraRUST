//! #1912: a aprovacao pontual vale para UMA chamada, nao para o turno.
//!
//! O registro de pendentes ja impedia o segundo "sim" de aprovar de novo.
//! Faltava o outro lado: dentro do turno do "sim", o modelo repetia o mesmo
//! pedido e ele rodava outra vez, sem perguntar. Aqui o modelo pede a tool
//! duas vezes no mesmo turno — em sequencia e no mesmo lote — nos tres
//! caminhos com pausa.

use super::aprovacao_entre_turnos::*;
use super::{AgentRuntime, ToolQuePedeConfirmacao};
use crate::providers::{
    ChatMessage, ChatRole, ContentBlock, LlmProvider, LlmRequest, LlmResponse, MessagePart,
    StreamEvent,
};
use futures::Stream;
use garraia_common::{ApprovalLevel, Result};
use std::pin::Pin;
use std::sync::Arc;

#[derive(Clone, Copy, Debug)]
enum Repeticao {
    /// Uma chamada por volta: a segunda depois de ver o resultado da primeira.
    EmSequencia,
    /// As duas na mesma resposta do modelo.
    NoMesmoLote,
}

/// Pede `precisa_confirmar { alvo: "x" }` duas vezes por turno.
struct PedeDuasVezes {
    repeticao: Repeticao,
    streaming: bool,
}

impl PedeDuasVezes {
    /// Os ids das chamadas desta volta; vazio encerra o turno com texto.
    fn chamadas(&self, request: &LlmRequest) -> Vec<&'static str> {
        // Mensagens depois da ultima fala humana que trazem resultado de tool.
        let voltas = request
            .messages
            .iter()
            .rev()
            .take_while(|m| {
                !(matches!(m.role, ChatRole::User) && matches!(m.content, MessagePart::Text(_)))
            })
            .filter(|m| matches!(m.role, ChatRole::User))
            .count();
        match (self.repeticao, voltas) {
            (Repeticao::EmSequencia, 0) => vec!["t-1"],
            (Repeticao::EmSequencia, 1) => vec!["t-2"],
            (Repeticao::NoMesmoLote, 0) => vec!["t-1", "t-2"],
            _ => Vec::new(),
        }
    }
}

#[async_trait::async_trait]
impl LlmProvider for PedeDuasVezes {
    fn provider_id(&self) -> &str {
        "pede_duas_vezes"
    }

    async fn complete(&self, request: &LlmRequest) -> Result<LlmResponse> {
        let mut content: Vec<ContentBlock> = self
            .chamadas(request)
            .into_iter()
            .map(|id| ContentBlock::ToolUse {
                id: id.to_string(),
                name: "precisa_confirmar".to_string(),
                input: serde_json::json!({ "alvo": "x" }),
            })
            .collect();
        if content.is_empty() {
            content.push(ContentBlock::Text {
                text: "concluido".to_string(),
            });
        }
        Ok(LlmResponse {
            content,
            model: "m".to_string(),
            stop_reason: None,
            usage: None,
        })
    }

    async fn stream_complete(
        &self,
        request: &LlmRequest,
    ) -> Result<Pin<Box<dyn Stream<Item = Result<StreamEvent>> + Send>>> {
        if !self.streaming {
            return Err(garraia_common::Error::Agent("sem streaming".into()));
        }
        let mut eventos = Vec::new();
        for (index, id) in self.chamadas(request).into_iter().enumerate() {
            eventos.push(Ok(StreamEvent::ToolUseStart {
                index,
                id: id.to_string(),
                name: "precisa_confirmar".to_string(),
            }));
            eventos.push(Ok(StreamEvent::InputJsonDelta(
                serde_json::json!({ "alvo": "x" }).to_string(),
            )));
            eventos.push(Ok(StreamEvent::ContentBlockStop { index }));
        }
        if eventos.is_empty() {
            eventos.push(Ok(StreamEvent::TextDelta("concluido".to_string())));
        }
        eventos.push(Ok(StreamEvent::MessageStop));
        Ok(Box::pin(futures::stream::iter(eventos)))
    }

    async fn health_check(&self) -> Result<bool> {
        Ok(true)
    }
}

fn cenario(caminho: Caminho, repeticao: Repeticao, nivel: ApprovalLevel) -> Cenario {
    let mut rt = AgentRuntime::new();
    rt.set_approval_level(nivel);
    let (tool, rodou) = ToolQuePedeConfirmacao::nova();
    rt.register_tool(Box::new(tool));
    rt.register_provider(Arc::new(PedeDuasVezes {
        repeticao,
        streaming: matches!(caminho, Caminho::Streaming),
    }));
    Cenario {
        rt,
        rodou,
        caminho,
        historico: Vec::new(),
    }
}

/// Um "sim" roda o pedido uma vez; a repeticao no mesmo turno pausa, fica
/// pendente, e so outro "sim" a libera — tambem uma vez.
#[tokio::test]
async fn um_sim_roda_uma_vez_mesmo_com_o_pedido_repetido_no_turno() {
    for caminho in CAMINHOS {
        for repeticao in [Repeticao::EmSequencia, Repeticao::NoMesmoLote] {
            let caso = format!("{caminho:?}/{repeticao:?}");
            let mut c = cenario(caminho, repeticao, ApprovalLevel::Always);
            let e = || escopo("web", "s1", "conn-a");

            assert!(e_pedido(&c.turno("s1", "apaga x", e()).await), "{caso}");
            assert!(c.rodou().is_empty(), "{caso}");

            for rodadas in 1..=2 {
                let r = c.turno("s1", "sim", e()).await;
                assert_eq!(c.rodou().len(), rodadas, "{caso}: um sim, uma execucao");
                assert!(e_pedido(&r), "{caso}: a repeticao pergunta: {r}");
                assert_eq!(c.rt.pending_approvals.len(), 1, "{caso}");
            }
        }
    }
}

/// Sem escopo, a aprovacao sai do `ToolResult` do historico — e tambem vale
/// para uma chamada so.
#[tokio::test]
async fn aprovacao_pelo_historico_tambem_vale_uma_chamada() {
    let marcador = crate::tools::approval::ApprovalFingerprint::of("precisa_confirmar", "x");
    let historico = vec![ChatMessage {
        role: ChatRole::User,
        content: MessagePart::Parts(vec![ContentBlock::ToolResult {
            tool_use_id: "t-0".to_string(),
            content: marcador.marker(),
        }]),
    }];
    for caminho in CAMINHOS {
        let mut c = cenario(caminho, Repeticao::EmSequencia, ApprovalLevel::Always);
        let r = c.turno_com_historico("s1", "sim", None, &historico).await;
        assert_eq!(c.rodou(), vec!["x".to_string()], "{caminho:?}");
        assert!(e_pedido(&r), "{caminho:?}: {r}");
    }
}

/// `agent.approval: session` promete o contrario, e continua assim: aprovado
/// uma vez, o mesmo pedido repete sem perguntar.
#[tokio::test]
async fn no_nivel_session_a_repeticao_roda_sem_perguntar() {
    for caminho in CAMINHOS {
        for repeticao in [Repeticao::EmSequencia, Repeticao::NoMesmoLote] {
            let caso = format!("{caminho:?}/{repeticao:?}");
            let mut c = cenario(caminho, repeticao, ApprovalLevel::Session);
            let e = || escopo("web", "s1", "conn-a");
            assert!(e_pedido(&c.turno("s1", "apaga x", e()).await), "{caso}");
            let r = c.turno("s1", "sim", e()).await;
            assert_eq!(c.rodou().len(), 2, "{caso}: {r}");
            assert!(!e_pedido(&r), "{caso}: {r}");
        }
    }
}
