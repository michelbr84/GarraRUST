//! `POST /v1/chat/completions` diz por que a resposta parou (#1915).
//!
//! O handler respondia `finish_reason: "stop"` sempre. Uma resposta cortada
//! pelo limite de tokens chegava ao cliente (SDK da OpenAI, Continue, Cline)
//! igual a uma completa. Estes testes sobem o handler real, com um provider
//! que para pelo motivo pedido, nos tres caminhos do runtime: sem streaming,
//! com streaming e com streaming que cai no batch.

use std::sync::{Arc, LazyLock};

use async_trait::async_trait;
use futures::Stream;
use garraia_agents::{AgentRuntime, LlmProvider, LlmRequest, LlmResponse, StreamEvent};
use garraia_channels::ChannelRegistry;
use garraia_config::AppConfig;
use garraia_db::{ChatSessionManager, SessionStore};
use garraia_gateway::state::AppState;
use serde_json::{Value, json};
use tokio::sync::Mutex;

/// `AppState::new` le e grava no diretorio de config, entao o binario inteiro
/// aponta para um tempdir.
static TEST_ENV: LazyLock<tempfile::TempDir> = LazyLock::new(|| {
    let dir = tempfile::tempdir().expect("temp config dir");
    // SAFETY: o `LazyLock` serializa isto contra as outras threads de teste
    // deste binario; todo teste chama `subir()` primeiro.
    unsafe {
        std::env::set_var("GARRAIA_CONFIG_DIR", dir.path());
        std::env::set_var(
            garraia_gateway::mcp::McpPersistenceService::DISABLE_AUTOPROVISION_ENV,
            "1",
        );
    }
    dir
});

/// Responde um texto e para pelo `motivo`.
struct ParaPor {
    motivo: Option<&'static str>,
    /// `false`: a abertura do stream falha e o runtime refaz em batch.
    faz_streaming: bool,
}

#[async_trait]
impl LlmProvider for ParaPor {
    fn provider_id(&self) -> &str {
        "para-por"
    }

    async fn complete(&self, _request: &LlmRequest) -> garraia_common::Result<LlmResponse> {
        Ok(LlmResponse {
            content: vec![garraia_agents::ContentBlock::Text {
                text: "texto".to_string(),
            }],
            model: "m".to_string(),
            stop_reason: self.motivo.map(str::to_string),
            usage: None,
        })
    }

    async fn stream_complete(
        &self,
        _request: &LlmRequest,
    ) -> garraia_common::Result<
        std::pin::Pin<Box<dyn Stream<Item = garraia_common::Result<StreamEvent>> + Send>>,
    > {
        if !self.faz_streaming {
            return Err(garraia_common::Error::Agent("sem streaming".to_string()));
        }
        Ok(Box::pin(futures::stream::iter(vec![
            Ok(StreamEvent::TextDelta("texto".to_string())),
            Ok(StreamEvent::MessageDelta {
                stop_reason: self.motivo.map(str::to_string),
                usage: None,
            }),
            // Um segundo delta so com contagem nao apaga o motivo ja visto.
            Ok(StreamEvent::MessageDelta {
                stop_reason: None,
                usage: None,
            }),
            Ok(StreamEvent::MessageStop),
        ])))
    }

    async fn health_check(&self) -> garraia_common::Result<bool> {
        Ok(true)
    }
}

struct Gateway {
    base: String,
    /// Mantem o diretorio do `sessions.db` vivo enquanto o teste roda.
    _dados: tempfile::TempDir,
}

async fn subir(provider: ParaPor) -> Gateway {
    LazyLock::force(&TEST_ENV);
    let rt = AgentRuntime::new();
    rt.register_provider(Arc::new(provider));

    let mut config = AppConfig::default();
    config.memory.enabled = false;
    let mut state = AppState::new(config, Arc::new(rt), ChannelRegistry::new());
    state.allowlist = Arc::new(std::sync::Mutex::new(
        garraia_security::Allowlist::restricted(Vec::<String>::new()),
    ));
    let dados = tempfile::tempdir().expect("tempdir dos dados");
    let store = SessionStore::open(&dados.path().join("sessions.db")).expect("abrir store");
    let store = Arc::new(Mutex::new(store));
    state.set_session_store(Arc::clone(&store));
    state.set_chat_session_manager(Arc::new(ChatSessionManager::new(store)));

    let app = garraia_gateway::openai_api::build_openai_router(Arc::new(state));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    Gateway {
        base: format!("http://127.0.0.1:{}", addr.port()),
        _dados: dados,
    }
}

async fn pedir(gw: &Gateway, stream: bool) -> String {
    let resp = reqwest::Client::new()
        .post(format!("{}/v1/chat/completions", gw.base))
        .json(&json!({
            "messages": [{"role": "user", "content": "oi"}],
            "stream": stream
        }))
        .send()
        .await
        .expect("post");
    assert_eq!(resp.status().as_u16(), 200);
    resp.text().await.expect("corpo")
}

/// Os `finish_reason` nao nulos do SSE, na ordem.
fn motivos_do_sse(corpo: &str) -> Vec<String> {
    corpo
        .lines()
        .filter_map(|l| l.strip_prefix("data: "))
        .filter_map(|d| serde_json::from_str::<Value>(d).ok())
        .filter_map(|v| {
            v["choices"][0]["finish_reason"]
                .as_str()
                .map(str::to_string)
        })
        .collect()
}

/// Motivo do provider -> `finish_reason` que o cliente deve ler.
const CASOS: [(Option<&str>, &str); 8] = [
    (Some("length"), "length"),
    (Some("max_tokens"), "length"),
    // A Anthropic usa este quando o contexto acaba; o provider o repassa cru.
    (Some("model_context_window_exceeded"), "length"),
    (Some("content_filter"), "content_filter"),
    (Some("refusal"), "content_filter"),
    (Some("end_turn"), "stop"),
    (Some("stop_sequence"), "stop"),
    (None, "stop"),
];

/// Os nomes sao os da OpenAI. Saiam em camelCase (`finishReason`,
/// `promptTokens`), e nenhum SDK lia esses campos.
#[tokio::test]
async fn os_campos_saem_com_os_nomes_da_openai() {
    let gw = subir(ParaPor {
        motivo: None,
        faz_streaming: true,
    })
    .await;
    let corpo: Value = serde_json::from_str(&pedir(&gw, false).await).expect("json");
    for campo in ["prompt_tokens", "completion_tokens", "total_tokens"] {
        assert!(corpo["usage"][campo].is_number(), "{campo}: {corpo}");
    }

    let sse = pedir(&gw, true).await;
    assert!(
        sse.contains(r#""finish_reason":null"#),
        "chunk intermediario traz o campo nulo:\n{sse}"
    );
    for texto in [corpo.to_string(), sse] {
        assert!(!texto.contains("finishReason"), "{texto}");
        assert!(!texto.contains("Tokens"), "{texto}");
    }
}

#[tokio::test]
async fn sem_streaming_repassa_o_motivo() {
    for (motivo, esperado) in CASOS {
        let gw = subir(ParaPor {
            motivo,
            faz_streaming: true,
        })
        .await;
        let corpo: Value = serde_json::from_str(&pedir(&gw, false).await).expect("json");
        assert_eq!(
            corpo["choices"][0]["finish_reason"], esperado,
            "{motivo:?}: {corpo}"
        );
        assert_eq!(corpo["choices"][0]["message"]["content"], "texto");
    }
}

#[tokio::test]
async fn com_streaming_o_chunk_final_repassa_o_motivo() {
    for (motivo, esperado) in CASOS {
        let gw = subir(ParaPor {
            motivo,
            faz_streaming: true,
        })
        .await;
        let corpo = pedir(&gw, true).await;
        assert_eq!(motivos_do_sse(&corpo), [esperado], "{motivo:?}:\n{corpo}");
    }
}

#[tokio::test]
async fn streaming_que_cai_no_batch_repassa_o_motivo() {
    for (motivo, esperado) in CASOS {
        let gw = subir(ParaPor {
            motivo,
            faz_streaming: false,
        })
        .await;
        let corpo = pedir(&gw, true).await;
        assert_eq!(motivos_do_sse(&corpo), [esperado], "{motivo:?}:\n{corpo}");
    }
}
