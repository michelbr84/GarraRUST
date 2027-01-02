use std::collections::HashMap;
use std::time::Instant;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use futures::{FutureExt, SinkExt, StreamExt};
/// WebSocket handler for the Garra Desktop overlay — GET /ws/parrot
///
/// Protocol (all messages are JSON):
///
///   Client → Server:
///     { "type": "message", "text": "..." }
///
///   Server → Client:
///     { "type": "connected" }
///     { "type": "thinking" }
///     { "type": "chunk",    "text": "..." }   // streaming deltas, in order
///     { "type": "response", "text": "..." }   // final full text, authoritative
///     { "type": "error",    "message": "..." }
///
/// Streaming: each LLM delta becomes one "chunk" frame; the closing
/// "response" always carries the complete accumulated text, so a client that
/// ignores (or misses) chunks still renders the same conversation.
///
/// The desktop always uses the fixed session ID "parrot-desktop" so history
/// persists across gateway restarts and overlay reconnections.
use tracing::{info, warn};

use crate::state::SharedState;

const SESSION_ID: &str = "parrot-desktop";
const CHANNEL: &str = "desktop";

pub async fn parrot_ws_handler(
    Query(params): Query<HashMap<String, String>>,
    headers: HeaderMap,
    uri: Uri,
    State(state): State<SharedState>,
    ws: WebSocketUpgrade,
) -> Response {
    // #1182: anti-CSRF do handshake. O gate de `api_key` (logo abaixo) mora
    // dentro deste handler, e nao no middleware, entao antes daqui QUALQUER
    // pagina visitada pelo dono abria
    // `new WebSocket("ws://localhost:3888/ws/parrot")`, mandava
    // `{"type":"message"}` e recebia um turno completo do agente — com as
    // tools, com a chave de LLM do dono, e escrevendo na sessao persistente
    // do desktop. O cliente legitimo e a webview Tauri (`ORIGENS_TAURI`) ou
    // um cliente sem `Origin`; pagina web nenhuma consegue apresentar essas
    // origens. O `cross_origin_guard` do router ja julgou o handshake (e e
    // ele quem loga `gateway: cross-origin request refused` com
    // `path=/ws/parrot` se o desktop nao conectar); repetir aqui e defesa em
    // profundidade, para o handler nao depender da montagem.
    if !crate::origin_guard::ws_upgrade_permitido(
        &crate::origin_guard::Pedido::de(&headers, &uri),
        crate::origin_guard::esquema_efetivo(&state.config.gateway),
        &crate::origin_guard::origens_validas_silenciosa(&state.config.gateway),
    ) {
        // Nada do pedido e ecoado.
        warn!(
            "Garra Desktop WebSocket upgrade rejected: cross-origin (see origin_guard::ORIGENS_TAURI)"
        );
        return (StatusCode::FORBIDDEN, crate::origin_guard::CORPO_WS).into_response();
    }

    // #1240 (auditoria R4 do PR #1251): o gate de `gateway.api_key`.
    //
    // O `ws_upgrade_permitido` acima passa **de proposito** quando nao ha
    // header `Origin` — cliente nao-navegador (app, CLI, `curl`) nao manda
    // um. Ate aqui essa era a unica guarda desta rota, e um
    // `websocat ws://host:3888/ws/parrot` dirigia um turno completo do
    // agente (com as tools e a chave de LLM do dono) sem credencial nenhuma,
    // mesmo com `gateway.api_key` configurada e o gateway em `0.0.0.0`. Para
    // o cliente sem `Origin` o gate e a barreira; e ele nao existia. Este e o
    // mesmo bloco de `ws.rs`, pela mesma razao.
    //
    // **Por que nao em `is_gated_path`.** O middleware so aceita a chave por
    // header, e `new WebSocket(...)` nao consegue mandar header nenhum — nem
    // na webview Tauri, nem no navegador. Por isso os dois clientes legitimos
    // mandam o token pela **query string** do handshake:
    //
    //   - Garra Desktop: `crates/garraia-desktop/ui/ws.js` monta
    //     `?token=${encodeURIComponent(chave)}`, com a chave vinda do comando
    //     Tauri `gateway_api_key` (`src-tauri/src/commands.rs`), que a le do
    //     mesmo `config.yml` que este gateway carregou.
    //   - Web Console: `webchat.html` faz o mesmo com `State.gatewayKey`.
    //
    // Gatear a rota no middleware generico de `/api/*` recusaria os dois,
    // porque la a query nao e olhada. Como no `/ws`, a query e aceita **aqui**
    // e so aqui. Quem mover esta decisao para o middleware quebra os dois
    // clientes; quem a apagar reabre o buraco.
    let gate = crate::gateway_auth::ApiKeyGate::from_config(&state.config.gateway);
    if gate.is_enabled() {
        let token_from_query = params.get("token").or_else(|| params.get("api_key"));
        let token_from_header = crate::auth_common::extract_bearer(&headers);
        let token = token_from_query.map(|s| s.as_str()).or(token_from_header);

        // `admits` compara em tempo constante tambem no comprimento (o helper
        // passa os dois por SHA-256 antes do `ct_eq`); nada do pedido e
        // ecoado no corpo nem no log.
        if !gate.admits(token) {
            warn!("Garra Desktop WebSocket connection rejected: invalid API key");
            return StatusCode::UNAUTHORIZED.into_response();
        }
    }

    ws.on_upgrade(move |socket| handle_parrot_socket(socket, state))
}

async fn handle_parrot_socket(socket: WebSocket, state: SharedState) {
    let (mut sender, mut receiver) = socket.split();

    // #1343: a sessao do desktop e fixa (`SESSION_ID`) e qualquer socket que
    // passe pelo gate a usa, entao quem aprova um pedido pausado e esta
    // CONEXAO — um nonce do servidor que o cliente nunca ve.
    let conexao = crate::approval_scope::nonce_de_conexao();

    // Hydrate persistent history for the desktop session
    state
        .hydrate_session_history(SESSION_ID, Some(CHANNEL), None)
        .await;

    info!("Garra Desktop connected: session={SESSION_ID}");

    // Greet the overlay
    let _ = sender
        .send(Message::Text(
            serde_json::json!({ "type": "connected" })
                .to_string()
                .into(),
        ))
        .await;

    // #1912: este socket nao e lido durante o turno, entao o que chega nele
    // espera no buffer. `na_espera` e o quadro que ja estava la quando o turno
    // acabou; ele herda a hora da mensagem que abriu a sequencia, anterior a
    // qualquer pedido de confirmacao que os turnos dela tenham feito.
    let mut na_espera: Option<Message> = None;
    let mut recebida_em = Instant::now();

    loop {
        let msg = match na_espera.take() {
            Some(msg) => msg,
            None => match receiver.next().await {
                Some(Ok(msg)) => {
                    recebida_em = Instant::now();
                    msg
                }
                _ => break,
            },
        };
        let text = match msg {
            Message::Text(t) => t,
            Message::Close(_) => break,
            _ => continue,
        };

        let user_text = match parse_message(&text) {
            Some(t) => t,
            None => {
                na_espera = quadro_na_espera(&mut receiver);
                continue;
            }
        };

        // Security: sanitize and check prompt injection
        let user_text = garraia_security::InputValidator::sanitize(&user_text);
        if garraia_security::InputValidator::check_prompt_injection(&user_text) {
            warn!("prompt injection blocked: session={SESSION_ID}");
            let _ = sender
                .send(Message::Text(
                    serde_json::json!({
                        "type": "error",
                        "message": "input rejected: potential prompt injection"
                    })
                    .to_string()
                    .into(),
                ))
                .await;
            na_espera = quadro_na_espera(&mut receiver);
            continue;
        }

        // Notify the overlay that the agent is thinking
        if sender
            .send(Message::Text(
                serde_json::json!({ "type": "thinking" }).to_string().into(),
            ))
            .await
            .is_err()
        {
            break;
        }

        // Build history and call the agent (streaming: deltas viram frames
        // "chunk"; o texto final segue num "response" autoritativo).
        let history = state.session_history(SESSION_ID);
        let continuity_key = state.continuity_key();

        let (delta_tx, delta_rx) = tokio::sync::mpsc::channel::<String>(100);
        let agents = state.agents.clone();
        let text_for_agent = user_text.clone();
        // Lido **antes** do `spawn`: dentro da task seguraria o lock do store
        // pelo tempo do turno inteiro.
        let exec = crate::approval_scope::com_escopo(
            state
                .exec_context_for(SESSION_ID, None)
                .await
                .com_mensagem_recebida_em(recebida_em),
            crate::approval_scope::CANAL_PARROT,
            crate::approval_scope::INSTANCIA_UNICA,
            SESSION_ID,
            &conexao,
        );
        let task = tokio::spawn(async move {
            agents
                .process_message_streaming_with_agent_config(
                    SESSION_ID,
                    &text_for_agent,
                    &history,
                    delta_tx,
                    continuity_key.as_deref(),
                    None,
                    None, // use default provider
                    None, // use default model
                    None,
                    None,
                    &exec,
                )
                .await
        });

        // Drena os deltas ENQUANTO o agente roda: o canal é limitado, então
        // esperar o task terminar antes de ler deadlockaria o produtor — a
        // mesma lição do stream_turn documentada em garraia-cli/src/chat.rs.
        forward_deltas(&mut sender, delta_rx).await;

        let reply_payload = match task.await {
            Ok(Ok(response_text)) => {
                state
                    .persist_turn(SESSION_ID, Some(CHANNEL), None, &user_text, &response_text)
                    .await;
                response_payload(&response_text)
            }
            Ok(Err(e)) => {
                warn!("agent error: session={SESSION_ID}, error={e}");
                error_payload(&e.to_string())
            }
            Err(e) => {
                warn!("agent task failed: session={SESSION_ID}, error={e}");
                error_payload("internal agent task failure")
            }
        };

        // Antes de o cliente receber a resposta: o que ja chegou, chegou sem ve-la.
        na_espera = quadro_na_espera(&mut receiver);

        if sender
            .send(Message::Text(reply_payload.into()))
            .await
            .is_err()
        {
            break;
        }
    }

    state.disconnect_session(SESSION_ID);
    info!("Garra Desktop disconnected: session={SESSION_ID}");
}

/// O proximo quadro de texto (ou de fechamento) que ja chegou, sem esperar.
fn quadro_na_espera<R>(receiver: &mut R) -> Option<Message>
where
    R: futures::Stream<Item = Result<Message, axum::Error>> + Unpin,
{
    while let Some(Some(Ok(msg))) = receiver.next().now_or_never() {
        if matches!(msg, Message::Text(_) | Message::Close(_)) {
            return Some(msg);
        }
    }
    None
}

/// Encaminha cada delta do agente como um frame `chunk` até o canal fechar
/// (produtor terminou). Genérico sobre o sink para ser testável sem socket.
/// Retorna `false` quando o socket morreu no meio do stream — nesse caso o
/// canal ainda é drenado até o fim, para o produtor (que usa `send().await`
/// num canal limitado) nunca ficar bloqueado.
async fn forward_deltas<S>(sender: &mut S, mut rx: tokio::sync::mpsc::Receiver<String>) -> bool
where
    S: futures::Sink<Message> + Unpin,
{
    while let Some(delta) = rx.recv().await {
        if sender
            .send(Message::Text(chunk_payload(&delta).into()))
            .await
            .is_err()
        {
            while rx.recv().await.is_some() {}
            return false;
        }
    }
    true
}

fn chunk_payload(text: &str) -> String {
    serde_json::json!({ "type": "chunk", "text": text }).to_string()
}

fn response_payload(text: &str) -> String {
    serde_json::json!({ "type": "response", "text": text }).to_string()
}

fn error_payload(message: &str) -> String {
    serde_json::json!({ "type": "error", "message": message }).to_string()
}

/// Extract `text` from `{"type":"message","text":"..."}`, or return None.
fn parse_message(raw: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(raw).ok()?;
    if v.get("type")?.as_str()? != "message" {
        return None;
    }
    v.get("text")?.as_str().map(|s| s.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_message_extracts_text() {
        let raw = r#"{"type":"message","text":"olá garra"}"#;
        assert_eq!(parse_message(raw).as_deref(), Some("olá garra"));
    }

    #[test]
    fn parse_message_rejects_other_types_and_missing_text() {
        assert_eq!(parse_message(r#"{"type":"ping","text":"x"}"#), None);
        assert_eq!(parse_message(r#"{"type":"message"}"#), None);
        assert_eq!(parse_message("not json"), None);
    }

    #[test]
    fn payloads_have_the_documented_shapes() {
        let chunk: serde_json::Value =
            serde_json::from_str(&chunk_payload("abc")).expect("chunk json");
        assert_eq!(chunk["type"], "chunk");
        assert_eq!(chunk["text"], "abc");

        let response: serde_json::Value =
            serde_json::from_str(&response_payload("done")).expect("response json");
        assert_eq!(response["type"], "response");
        assert_eq!(response["text"], "done");

        let error: serde_json::Value =
            serde_json::from_str(&error_payload("boom")).expect("error json");
        assert_eq!(error["type"], "error");
        assert_eq!(error["message"], "boom");
    }

    #[tokio::test]
    async fn forward_deltas_emits_one_chunk_frame_per_delta_in_order() {
        let (tx, rx) = tokio::sync::mpsc::channel::<String>(4);
        tx.send("olá ".to_string()).await.expect("send first delta");
        tx.send("mundo".to_string())
            .await
            .expect("send second delta");
        // Produtor termina: dropar o sender fecha o canal e encerra o loop.
        drop(tx);

        let (mut sink, mut collected) = futures::channel::mpsc::unbounded::<Message>();
        assert!(forward_deltas(&mut sink, rx).await);
        drop(sink);

        let mut frames = Vec::new();
        while let Ok(Message::Text(text)) = collected.try_recv() {
            frames.push(text.to_string());
        }
        assert_eq!(frames.len(), 2);
        let first: serde_json::Value = serde_json::from_str(&frames[0]).expect("frame json");
        assert_eq!(first["type"], "chunk");
        assert_eq!(first["text"], "olá ");
        let second: serde_json::Value = serde_json::from_str(&frames[1]).expect("frame json");
        assert_eq!(second["text"], "mundo");
    }
}
