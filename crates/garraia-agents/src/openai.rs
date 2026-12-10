use std::pin::Pin;

use async_trait::async_trait;
use futures::StreamExt;
use futures::stream::Stream;
use garraia_common::{Error, Result};
use serde::{Deserialize, Serialize};
use tracing::{debug, info, instrument};

use crate::providers::{
    ChatMessage, ChatRole, ContentBlock, LlmProvider, LlmRequest, LlmResponse, MessagePart,
    StreamEvent, Usage, ValidacaoDeModelo, erro_de_envio, preset_do_openrouter,
    variante_do_openrouter,
};

const DEFAULT_MODEL: &str = "gpt-4o";
const DEFAULT_BASE_URL: &str = "https://api.openai.com";

/// OpenAI Chat Completions provider.
/// Also works with OpenAI-compatible APIs (Azure, local models) via `base_url`.
/// For OpenRouter, it automatically adds the required HTTP-Referer header.
pub struct OpenAiProvider {
    client: reqwest::Client,
    api_key: String,
    model: String,
    base_url: String,
    name: Option<String>,
    is_openrouter: bool,
}

/// O `Display` do `reqwest::Error` para no rotulo: qualquer falha lendo o
/// corpo (conexao fechada no meio, corpo truncado) sai como "error decoding
/// response body", e a causa real fica em `source()`. Sem ela o erro nao da
/// para agir (#1228: o dogfood do `max-power` parou nesse texto e nao havia
/// como saber se o servidor caiu ou mandou lixo).
fn com_causa(e: &dyn std::error::Error) -> String {
    let mut texto = e.to_string();
    let mut causa = e.source();
    while let Some(c) = causa {
        let parte = c.to_string();
        // hyper e reqwest as vezes repetem a mensagem da camada de baixo.
        if !texto.ends_with(&parte) {
            texto.push_str(": ");
            texto.push_str(&parte);
        }
        causa = c.source();
    }
    texto
}

impl OpenAiProvider {
    pub fn new(
        api_key: impl Into<String>,
        model: Option<String>,
        base_url: Option<String>,
    ) -> Self {
        let base_url_str = base_url.unwrap_or_else(|| DEFAULT_BASE_URL.to_string());
        let is_openrouter = base_url_str.contains("openrouter.ai");
        // connect_timeout only: responses stream for minutes, but a dead
        // host must fail fast instead of hanging the caller indefinitely.
        // Redirects are off by default (issue #1248, rule 14): an LLM
        // endpoint never legitimately 302s to another host, and following
        // one would bypass the SSRF gate that `add_provider` applies. A
        // pinned client supplied via `with_client` already has this; the
        // default covers providers built from config at boot.
        // #1792: a politica vem de `cliente_llm`, sem o reserva
        // `Client::new()` que voltava seguindo redirect se o builder falhasse.
        let client =
            crate::cliente_llm::cliente_padrao(None).expect(crate::cliente_llm::SEM_CLIENTE_HTTP);
        Self {
            client,
            api_key: api_key.into(),
            model: model.unwrap_or_else(|| DEFAULT_MODEL.to_string()),
            base_url: base_url_str,
            name: None,
            is_openrouter,
        }
    }

    pub fn with_client(mut self, client: reqwest::Client) -> Self {
        self.client = client;
        self
    }

    /// Override the provider ID returned by `provider_id()`.
    /// Useful for OpenAI-compatible APIs (e.g. Sansa) that should register
    /// under a distinct name.
    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        let name_str = name.into();
        // Also detect OpenRouter from the name
        if name_str.to_lowercase().contains("openrouter") {
            self.is_openrouter = true;
        }
        self.name = Some(name_str);
        self
    }

    fn endpoint(&self) -> String {
        // Remove /v1 or /v1/ from end of base_url if present, to avoid duplication
        let base = self.base_url.trim_end_matches('/');
        // Remove /v1 from end if present (e.g., api/v1 -> api)
        let base = base.strip_suffix("/v1").unwrap_or(base);
        format!("{}/v1/chat/completions", base)
    }

    /// Catálogo COMPLETO do OpenRouter (`GET /models`), sem o filtro de
    /// populares — é contra esta lista que uma rota se valida (#1298): a
    /// curada de `/models` anuncia só os populares e esconderia namespaces
    /// válidos como `z-ai/...` (o default da ADR 0022 vive fora dela).
    async fn catalogo_openrouter(&self) -> Result<Vec<String>> {
        let base = self.base_url.trim_end_matches('/');
        let url = format!("{}/models", base);

        tracing::info!("Fetching models from OpenRouter: {}", url);

        let mut req = self
            .client
            .get(&url)
            .header("authorization", format!("Bearer {}", self.api_key))
            .header("content-type", "application/json");

        if self.is_openrouter {
            req = req
                .header("HTTP-Referer", "https://garraia.org")
                .header("X-Title", "GarraIA");
        }

        let response = req
            .send()
            .await
            .map_err(|e| Error::Agent(format!("failed to list models: {e}")))?;

        if !response.status().is_success() {
            let status = response.status();
            // #1779: 3xx nao tem corpo que explique — a explicacao e o
            // `Location`, e o redirect nao e seguido (regra 14).
            if status.is_redirection() {
                let diagnostico = crate::providers::diagnostico_de_redirecionamento(
                    status,
                    response.headers(),
                    "a base_url do provider",
                );
                tracing::warn!("Failed to list models: {diagnostico}");
                return Err(Error::Agent(format!(
                    "failed to list models: {diagnostico}"
                )));
            }
            let body = response.text().await.unwrap_or_default();
            // #1726: mesma sanitizacao do chat — o corpo do OpenRouter traz o
            // `user_id` da conta do operador.
            let corpo = crate::providers::corpo_de_erro_sanitizado(&body);
            tracing::warn!("Failed to list models: status={}, body={}", status, corpo);
            return Err(Error::Agent(format!(
                "failed to list models: status={status}, body={corpo}"
            )));
        }

        #[derive(Deserialize)]
        struct OpenRouterModelsResponse {
            data: Vec<OpenRouterModel>,
        }

        #[derive(Deserialize)]
        struct OpenRouterModel {
            id: String,
        }

        let models_response: OpenRouterModelsResponse = response
            .json()
            .await
            .map_err(|e| Error::Agent(format!("failed to parse models response: {e}")))?;

        Ok(models_response.data.into_iter().map(|m| m.id).collect())
    }

    /// List models available from OpenRouter API
    /// Returns a curated list of popular models to avoid overwhelming the UI
    async fn list_models(&self) -> Result<Vec<String>> {
        if !self.is_openrouter {
            return Ok(Vec::new());
        }

        let all_models = self.catalogo_openrouter().await?;

        tracing::info!("OpenRouter total models: {}", all_models.len());

        // Return popular models for UI display
        let models = curada_do_catalogo(&all_models);

        tracing::info!("OpenRouter popular models count: {}", models.len());

        Ok(models)
    }

    fn build_request(&self, request: &LlmRequest) -> OpenAiRequest {
        let model = if request.model.is_empty() {
            self.model.clone()
        } else {
            request.model.clone()
        };

        let mut messages: Vec<OpenAiMessage> = Vec::new();

        // System message from the request
        if let Some(system) = &request.system {
            messages.push(OpenAiMessage {
                role: "system".to_string(),
                content: Some(system.clone()),
                tool_calls: None,
                tool_call_id: None,
            });
        }

        // Convert chat messages
        for msg in &request.messages {
            match (&msg.role, &msg.content) {
                // User messages with tool results expand to multiple "tool" messages
                (ChatRole::User, MessagePart::Parts(blocks))
                    if blocks
                        .iter()
                        .any(|b| matches!(b, ContentBlock::ToolResult { .. })) =>
                {
                    for block in blocks {
                        if let ContentBlock::ToolResult {
                            tool_use_id,
                            content,
                        } = block
                        {
                            messages.push(OpenAiMessage {
                                role: "tool".to_string(),
                                content: Some(content.clone()),
                                tool_calls: None,
                                tool_call_id: Some(tool_use_id.clone()),
                            });
                        }
                    }
                }
                // Assistant messages with tool_use blocks
                (ChatRole::Assistant, MessagePart::Parts(blocks)) => {
                    let text_content: String = blocks
                        .iter()
                        .filter_map(|b| match b {
                            ContentBlock::Text { text } => Some(text.as_str()),
                            _ => None,
                        })
                        .collect::<Vec<_>>()
                        .join("\n");

                    let tool_calls: Vec<OpenAiToolCall> = blocks
                        .iter()
                        .filter_map(|b| match b {
                            ContentBlock::ToolUse { id, name, input } => Some(OpenAiToolCall {
                                id: id.clone(),
                                r#type: "function".to_string(),
                                function: OpenAiFunctionCall {
                                    name: name.clone(),
                                    arguments: serde_json::to_string(input).unwrap_or_default(),
                                },
                            }),
                            _ => None,
                        })
                        .collect();

                    messages.push(OpenAiMessage {
                        role: "assistant".to_string(),
                        content: if text_content.is_empty() {
                            None
                        } else {
                            Some(text_content)
                        },
                        tool_calls: if tool_calls.is_empty() {
                            None
                        } else {
                            Some(tool_calls)
                        },
                        tool_call_id: None,
                    });
                }
                // Simple text messages
                (role, MessagePart::Text(text)) => {
                    let role_str = match role {
                        ChatRole::User => "user",
                        ChatRole::Assistant => "assistant",
                        ChatRole::System => "system",
                        ChatRole::Tool => "tool",
                    };
                    messages.push(OpenAiMessage {
                        role: role_str.to_string(),
                        content: Some(text.clone()),
                        tool_calls: None,
                        tool_call_id: None,
                    });
                }
                // User messages with non-tool-result parts
                (role, MessagePart::Parts(blocks)) => {
                    let text: String = blocks
                        .iter()
                        .filter_map(|b| match b {
                            ContentBlock::Text { text } => Some(text.as_str()),
                            _ => None,
                        })
                        .collect::<Vec<_>>()
                        .join("\n");

                    let role_str = match role {
                        ChatRole::User => "user",
                        ChatRole::Assistant => "assistant",
                        ChatRole::System => "system",
                        ChatRole::Tool => "tool",
                    };
                    messages.push(OpenAiMessage {
                        role: role_str.to_string(),
                        content: if text.is_empty() { None } else { Some(text) },
                        tool_calls: None,
                        tool_call_id: None,
                    });
                }
            }
        }

        let tools: Vec<OpenAiTool> = request
            .tools
            .iter()
            .map(|t| OpenAiTool {
                r#type: "function".to_string(),
                function: OpenAiFunction {
                    name: t.name.clone(),
                    description: t.description.clone(),
                    parameters: t.input_schema.clone(),
                },
            })
            .collect();

        OpenAiRequest {
            model,
            messages,
            max_tokens: request.max_tokens,
            temperature: request.temperature,
            tools: if tools.is_empty() { None } else { Some(tools) },
        }
    }
}

#[async_trait]
impl LlmProvider for OpenAiProvider {
    fn provider_id(&self) -> &str {
        self.name.as_deref().unwrap_or("openai")
    }

    fn configured_model(&self) -> Option<&str> {
        Some(&self.model)
    }

    #[instrument(skip(self, request), fields(model))]
    async fn complete(&self, request: &LlmRequest) -> Result<LlmResponse> {
        let body = self.build_request(request);
        // Capturado antes de o corpo da resposta sombrear `body` no caminho
        // de erro (#1299).
        let modelo = body.model.clone();

        tracing::Span::current().record("model", body.model.as_str());
        debug!("openai request: model={}", body.model);

        let mut req = self
            .client
            .post(self.endpoint())
            .header("authorization", format!("Bearer {}", self.api_key))
            .header("content-type", "application/json");

        // Debug log the request details
        tracing::debug!(
            "openai request: endpoint={}, is_openrouter={}, model={}, provider_id={}",
            self.endpoint(),
            self.is_openrouter,
            body.model,
            self.provider_id()
        );

        // OpenRouter requires Referer header
        if self.is_openrouter {
            req = req
                .header("HTTP-Referer", "https://garraia.org")
                .header("X-Title", "GarraIA");
        }

        let response = req
            .json(&body)
            .send()
            .await
            // #1249: rede caida vira `Error::Transport`, que o runtime trata
            // como elegivel a fallback na primeira tentativa.
            .map_err(|e| erro_de_envio("openai request failed", &e))?;

        let status = response.status();

        if !status.is_success() {
            // #1779: 3xx chegava aqui e saia como `body=` vazio — o corpo de um
            // redirect nao explica nada, quem explica e o `Location`. Ele sai
            // CITADO, nunca seguido (regra 14): o cliente tem
            // `Policy::none()`, e seguir um 3xx do provider contornaria o
            // pinning de IP que o guard de SSRF aplicou.
            if status.is_redirection() {
                let diagnostico = crate::providers::diagnostico_de_redirecionamento(
                    status,
                    response.headers(),
                    "a base_url do provider",
                );
                tracing::warn!(
                    "openai API error: {diagnostico}, endpoint={}",
                    self.endpoint()
                );
                return Err(Error::Agent(format!("openai API error: {diagnostico}")));
            }
            let body = response.text().await.unwrap_or_default();
            // Log more details for debugging
            tracing::warn!(
                "openai API error: status={}, body={}, endpoint={}",
                status,
                // #1726/#1752: o corpo cru do OpenRouter carrega o `user_id` da
                // conta; a sonda de preset torna este caminho rotineiro, entao o
                // log recebe a mesma redacao que o erro devolvido.
                crate::providers::corpo_de_erro_sanitizado(&body),
                self.endpoint()
            );
            // #1299: roteamento impossível é determinístico — sai classificado
            // como configuração, com modelo, restrição e recuperação, em vez
            // de erro cru que o operador não consegue agir.
            if let Some(e) =
                erro_de_roteamento_openrouter(self.is_openrouter, status.as_u16(), &body, &modelo)
            {
                return Err(e);
            }
            // #1726: so a frase do provider sai daqui — o corpo inteiro do
            // OpenRouter carrega o `user_id` da conta do operador.
            return Err(Error::Agent(format!(
                "openai API error: status={status}, body={}",
                crate::providers::corpo_de_erro_sanitizado(&body)
            )));
        }

        // Get status code before consuming the response
        let status_code = status;

        // Check Content-Type to handle SSE vs JSON responses
        let content_type = response
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();

        let body_bytes = response.bytes().await.map_err(|e| {
            Error::Agent(format!("failed to read response body: {}", com_causa(&e)))
        })?;

        let body_str = String::from_utf8_lossy(&body_bytes);

        // If Content-Type indicates SSE but we expected JSON, this might be an error
        // Some providers return text/event-stream even for non-streaming requests
        // OpenRouter can also send comment payloads like ": OPENROUTER PROCESSING"
        if content_type.contains("text/event-stream") {
            // First check for comment payloads (lines starting with colon)
            let has_only_comments = body_str
                .lines()
                .all(|line| line.trim().is_empty() || line.trim().starts_with(':'));

            if has_only_comments {
                // All lines are comments - this is likely a processing message, not an error
                tracing::debug!(
                    "openai response contains only SSE comments, treating as empty response: endpoint={}",
                    self.endpoint()
                );
            } else if body_str.starts_with("data: ") {
                // Parse SSE to extract potential error
                for line in body_str.lines() {
                    // Skip comment lines (OpenRouter can send ": OPENROUTER PROCESSING")
                    let trimmed = line.trim();
                    if trimmed.starts_with(':') {
                        continue;
                    }

                    if let Some(data) = trimmed.strip_prefix("data: ")
                        && !data.is_empty()
                        && data != "[DONE]"
                        && let Some(frase) = erro_no_corpo_sse(data)
                    {
                        // `frase` ja vem sanitizada e truncada por caractere:
                        // nem `user_id` do OpenRouter, nem panico em fronteira
                        // multibyte (#1737 F5).
                        tracing::warn!(
                            "openai API returned SSE error: status={}, error={}, endpoint={}",
                            status_code,
                            frase,
                            self.endpoint()
                        );
                        return Err(Error::Agent(format!(
                            "openai API error (SSE): status={}, error={}",
                            status_code, frase
                        )));
                    }
                }
            }
        }

        // Some providers (e.g. OpenRouter) return 200 OK with Content-Type:
        // application/json but send an error object instead of a completion.
        // The body may also have leading whitespace/newlines (leftover SSE
        // keep-alive events). Detect this before attempting full parse.
        let trimmed_body = body_str.trim();
        if let Ok(json_val) = serde_json::from_str::<serde_json::Value>(trimmed_body)
            && let Some(error) = json_val.get("error")
        {
            let mensagem = mensagem_de_erro_no_corpo_200(error);
            tracing::warn!(
                "openai API returned error body with 200 status: {}, endpoint={}",
                mensagem,
                self.endpoint()
            );
            return Err(Error::Agent(mensagem));
        }

        // Try to parse as JSON, with detailed error logging
        match serde_json::from_slice::<OpenAiResponse>(&body_bytes) {
            Ok(resp) => Ok(from_openai_response(resp)),
            Err(e) => {
                // Corte por caractere, nunca por byte: o corpo pode terminar
                // numa fronteira multibyte e `&s[..n]` entraria em panico
                // (#1737 F5).
                // #1769 item 3: nunca o corpo cru no log — resumo redigido,
                // sem controle e com no maximo 200 caracteres.
                let resumo = crate::providers::resumo_de_corpo_para_log(&body_str, &content_type);
                tracing::warn!(
                    "failed to parse openai response: {} (status={}, {})",
                    e,
                    status_code,
                    resumo
                );
                Err(Error::Agent(format!(
                    "failed to parse openai response: {}",
                    e
                )))
            }
        }
    }

    #[instrument(skip(self, request), fields(model))]
    async fn stream_complete(
        &self,
        request: &LlmRequest,
    ) -> Result<Pin<Box<dyn Stream<Item = Result<StreamEvent>> + Send>>> {
        let body = self.build_request(request);
        // Capturado antes de o corpo da resposta sombrear `body` no caminho
        // de erro (#1299).
        let modelo = body.model.clone();

        tracing::Span::current().record("model", body.model.as_str());
        debug!("openai stream request: model={}", body.model);

        // Inject stream=true into the serialized request
        let mut body_value = serde_json::to_value(&body)
            .map_err(|e| Error::Agent(format!("failed to serialize request: {e}")))?;
        body_value["stream"] = serde_json::Value::Bool(true);

        let mut req = self
            .client
            .post(self.endpoint())
            .header("authorization", format!("Bearer {}", self.api_key))
            .header("content-type", "application/json");

        // OpenRouter requires Referer header
        if self.is_openrouter {
            req = req
                .header("HTTP-Referer", "https://garraia.org")
                .header("X-Title", "GarraIA");
        }

        let response = req
            .json(&body_value)
            .send()
            .await
            // #1249: mesmo tratamento do caminho batch — o braco de streaming
            // do fallback e separado e ficou de fora do fix anterior.
            .map_err(|e| erro_de_envio("openai stream request failed", &e))?;

        if !response.status().is_success() {
            let status = response.status();
            // #1779: mesma classificacao do caminho batch — o braco de
            // streaming nao fica com o `body=` vazio de um 3xx.
            if status.is_redirection() {
                let diagnostico = crate::providers::diagnostico_de_redirecionamento(
                    status,
                    response.headers(),
                    "a base_url do provider",
                );
                tracing::warn!(
                    "openai API error: {diagnostico}, endpoint={}",
                    self.endpoint()
                );
                return Err(Error::Agent(format!("openai API error: {diagnostico}")));
            }
            let body = response.text().await.unwrap_or_default();
            // #1299: mesma classificação do caminho batch — o braço de
            // streaming não fica com a mensagem pior.
            if let Some(e) =
                erro_de_roteamento_openrouter(self.is_openrouter, status.as_u16(), &body, &modelo)
            {
                return Err(e);
            }
            // #1726: so a frase do provider sai daqui — o corpo inteiro do
            // OpenRouter carrega o `user_id` da conta do operador.
            return Err(Error::Agent(format!(
                "openai API error: status={status}, body={}",
                crate::providers::corpo_de_erro_sanitizado(&body)
            )));
        }

        // `fuse`: depois da drenagem das chamadas pendentes (#2138) o fim do
        // corpo pode ser consultado mais de uma vez.
        let byte_stream: Pin<
            Box<dyn Stream<Item = std::result::Result<bytes::Bytes, reqwest::Error>> + Send>,
        > = Box::pin(response.bytes_stream().fuse());

        let event_stream = futures::stream::unfold(
            (byte_stream, String::new(), MontagemDeToolCalls::default()),
            |(mut stream, mut buffer, mut montagem)| async move {
                loop {
                    // Try to consume a complete SSE event from the buffer
                    if let Some(pos) = buffer.find("\n\n") {
                        let event_str = buffer[..pos].to_string();
                        buffer = buffer[pos + 2..].to_string();

                        // Extract the data: line
                        // Skip comment lines (OpenRouter can send ": OPENROUTER PROCESSING")
                        let mut data_line = None;
                        for line in event_str.lines() {
                            let trimmed = line.trim();
                            // Skip empty lines and comment lines (starting with colon)
                            if trimmed.is_empty() || trimmed.starts_with(':') {
                                continue;
                            }
                            if let Some(d) = trimmed.strip_prefix("data: ") {
                                data_line = Some(d.to_string());
                            }
                        }

                        if let Some(data) = data_line {
                            // OpenAI sends "data: [DONE]" as the final event
                            if data == "[DONE]" {
                                // Servidor que fecha sem `finish_reason` nao
                                // pode engolir o que ja foi montado (#2138).
                                let mut eventos = montagem.drenar();
                                eventos.push(StreamEvent::MessageStop);
                                if let Some(primeiro) =
                                    primeiro_e_resto_no_buffer(eventos, &mut buffer)
                                {
                                    return Some((Ok(primeiro), (stream, buffer, montagem)));
                                }
                                return None;
                            }

                            if let Some(events) = parse_stream_chunk(&data, &mut montagem) {
                                // Yield the first event; remaining events get pushed back
                                // into the buffer as synthetic SSE blocks so the loop
                                // picks them up on the next iteration.
                                if let Some(first) = primeiro_e_resto_no_buffer(events, &mut buffer)
                                {
                                    return Some((Ok(first), (stream, buffer, montagem)));
                                }
                            }
                            continue;
                        }
                        continue;
                    }

                    // Need more data from the byte stream
                    match stream.next().await {
                        Some(Ok(bytes)) => {
                            buffer.push_str(&String::from_utf8_lossy(&bytes));
                        }
                        Some(Err(e)) => {
                            return Some((
                                Err(crate::providers::erro_de_leitura("stream read error", &e)),
                                (stream, buffer, montagem),
                            ));
                        }
                        None => {
                            // Corpo acabou sem `[DONE]` nem `finish_reason`:
                            // drena o que estava montado antes de encerrar.
                            if montagem.vazia() {
                                return None;
                            }
                            let eventos = montagem.drenar();
                            let primeiro = primeiro_e_resto_no_buffer(eventos, &mut buffer)?;
                            return Some((Ok(primeiro), (stream, buffer, montagem)));
                        }
                    }
                }
            },
        );

        Ok(Box::pin(event_stream))
    }

    async fn health_check(&self) -> Result<bool> {
        let request = LlmRequest {
            model: self.model.clone(),
            messages: vec![ChatMessage {
                role: ChatRole::User,
                content: MessagePart::Text("ping".to_string()),
            }],
            system: None,
            max_tokens: Some(1),
            temperature: None,
            tools: vec![],
        };

        match self.complete(&request).await {
            Ok(_) => Ok(true),
            Err(e) => {
                info!("openai health check failed: {e}");
                Ok(false)
            }
        }
    }

    async fn available_models(&self) -> Result<Vec<String>> {
        if self.is_openrouter {
            self.list_models().await
        } else {
            Ok(Vec::new())
        }
    }

    /// #1298: valida contra o catálogo COMPLETO do OpenRouter. A curada de
    /// `/models` esconde namespaces válidos — o default `z-ai/glm-5.3-flash`
    /// da ADR 0022 não está nela — e não pode ser o gate do `/model`.
    ///
    /// #1752: um preset do OpenRouter (`@preset/<slug>`) não aparece em
    /// `GET /models`, então o catálogo não serve de gate. Fora do OpenRouter o
    /// preset é inválido (`Ausente`); no OpenRouter, com base `<autor>/<modelo>`
    /// a base é checada no catálogo (grátis) antes de gastar uma chamada — base
    /// ausente recusa sem sondar — e o preset puro vai direto à sonda mínima.
    ///
    /// #1764: os sufixos de roteamento (`:floor`/`:nitro`/`:online`/`:exacto`)
    /// também não aparecem em `GET /models`. A igualdade no catálogo vem
    /// primeiro (mantém `:free`/`:thinking`/`:extended` sem custo); só um
    /// `Ausente` entra no parser de variante: base ausente recusa sem POST,
    /// base presente é validada por uma sonda da string inteira.
    async fn validar_modelo(&self, model: &str) -> Result<ValidacaoDeModelo> {
        if !self.is_openrouter {
            // Preset só existe no OpenRouter; aqui é recusa, sem catálogo. Uma
            // variante de roteamento não é recusada (o default `SemListagem`
            // deixa o `:` passar, como nas tags do Ollama).
            if preset_do_openrouter(model).is_some() {
                return Ok(ValidacaoDeModelo::Ausente);
            }
            return Ok(ValidacaoDeModelo::SemListagem);
        }
        if let Some(preset) = preset_do_openrouter(model) {
            if let Some(base) = preset.base {
                // Base `<autor>/<modelo>`: se o catálogo não a tem, o preset
                // também não vale — recusa sem sondar (sem custo). A base pode
                // trazer uma variante de roteamento (`...:floor`): o catálogo
                // tem o id-base, não a string com sufixo, então descasca antes.
                let base_no_catalogo = variante_do_openrouter(base).map(|v| v.base).unwrap_or(base);
                let completa = self.catalogo_openrouter().await?;
                if classificar_no_catalogo(
                    &curada_do_catalogo(&completa),
                    &completa,
                    base_no_catalogo,
                ) == ValidacaoDeModelo::Ausente
                {
                    return Ok(ValidacaoDeModelo::Ausente);
                }
            }
            return self.sondar_modelo(model).await;
        }
        let completa = self.catalogo_openrouter().await?;
        let por_catalogo =
            classificar_no_catalogo(&curada_do_catalogo(&completa), &completa, model);
        if por_catalogo != ValidacaoDeModelo::Ausente {
            return Ok(por_catalogo);
        }
        // #1764: não está no catálogo por igualdade. Se for `<base>:<variante>`
        // com sufixo de roteamento conhecido, a base decide: ausente recusa sem
        // POST, presente valida com uma sonda da string inteira. Sufixo fora da
        // lista (ou sem base válida) não casa e o veredito segue `Ausente`.
        if let Some(variante) = variante_do_openrouter(model) {
            if classificar_no_catalogo(&curada_do_catalogo(&completa), &completa, variante.base)
                == ValidacaoDeModelo::Ausente
            {
                return Ok(ValidacaoDeModelo::Ausente);
            }
            return self.sondar_modelo(model).await;
        }
        Ok(ValidacaoDeModelo::Ausente)
    }
}

impl OpenAiProvider {
    /// #1752/#1764: valida com uma chamada real mínima (`POST /chat/completions`,
    /// `max_tokens: 1`) uma string que o catálogo não tem — um preset do
    /// OpenRouter (`@preset/<slug>`) ou uma variante de roteamento
    /// (`<base>:floor`). A string do modelo vai **intacta** — ela é o
    /// identificador, e o OpenRouter resolve qual modelo ela aponta. Sucesso
    /// devolve `ValidadoPorSonda` com o modelo resolvido (campo `model` da
    /// resposta, quando não vazio); a falha é classificada por
    /// [`classificar_erro_da_sonda`]. Nunca loga a chave — `complete` já
    /// sanitiza o corpo da resposta de erro.
    async fn sondar_modelo(&self, model: &str) -> Result<ValidacaoDeModelo> {
        let request = LlmRequest {
            model: model.to_string(),
            messages: vec![ChatMessage {
                role: ChatRole::User,
                content: MessagePart::Text("ping".into()),
            }],
            system: None,
            max_tokens: Some(1),
            temperature: None,
            tools: vec![],
        };
        match self.complete(&request).await {
            Ok(r) => Ok(ValidacaoDeModelo::ValidadoPorSonda {
                modelo_resolvido: Some(r.model).filter(|m| !m.is_empty()),
            }),
            Err(e) => classificar_erro_da_sonda(model, e),
        }
    }
}

/// #1752/#1764: classifica o erro da sonda (preset ou variante de roteamento)
/// num veredito transacional.
///
/// Função pura (o status sai do texto por [`crate::providers::status_http_do_erro`]).
/// O OpenRouter ecoa o nome do modelo na mensagem (`<model> is not a valid
/// model ID`), então o nome pedido é tirado do texto antes de procurar sinais:
/// um preset inexistente chamado `@preset/max_tokens-x` não pode passar por
/// "modelo existe, só o teto é baixo".
/// - `400`/`404` cuja mensagem diz que o modelo não é válido ou não tem
///   endpoint: o OpenRouter não reconhece o preset/variante — recusa (`Ausente`);
/// - `400` cuja mensagem (sem o nome do modelo) cita `max_tokens` /
///   `max_completion_tokens`: o modelo existe, só o teto de 1 token é baixo
///   demais — valida sem nome resolvido;
/// - qualquer outro `400`/`404`: recusa;
/// - o resto (401/403/429/5xx, `Error::Transport`, `Error::Config` do
///   roteamento do #1299, ou erro sem `status=`): não dá para afirmar nada;
///   propaga o erro, e o handler mantém o estado ("não consegui validar").
fn classificar_erro_da_sonda(model: &str, e: Error) -> Result<ValidacaoDeModelo> {
    let status = crate::providers::status_http_do_erro(&e);
    let mensagem = e
        .to_string()
        .to_lowercase()
        .replace(&model.to_lowercase(), "");
    let modelo_invalido = mensagem.contains("not a valid model")
        || mensagem.contains("no valid model")
        || mensagem.contains("no endpoints found");
    let teto_baixo = mensagem.contains("max_tokens") || mensagem.contains("max_completion_tokens");
    match status {
        Some(400) | Some(404) if modelo_invalido => Ok(ValidacaoDeModelo::Ausente),
        Some(400) if teto_baixo => Ok(ValidacaoDeModelo::ValidadoPorSonda {
            modelo_resolvido: None,
        }),
        Some(400) | Some(404) => Ok(ValidacaoDeModelo::Ausente),
        _ => Err(e),
    }
}

// --- OpenAI Wire Types (private) ---

#[derive(Debug, Serialize)]
struct OpenAiRequest {
    model: String,
    messages: Vec<OpenAiMessage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_tokens: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    temperature: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tools: Option<Vec<OpenAiTool>>,
}

#[derive(Debug, Serialize, Deserialize)]
struct OpenAiMessage {
    role: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tool_calls: Option<Vec<OpenAiToolCall>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tool_call_id: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct OpenAiToolCall {
    id: String,
    r#type: String,
    function: OpenAiFunctionCall,
}

#[derive(Debug, Serialize, Deserialize)]
struct OpenAiFunctionCall {
    name: String,
    arguments: String,
}

#[derive(Debug, Serialize)]
struct OpenAiTool {
    r#type: String,
    function: OpenAiFunction,
}

#[derive(Debug, Serialize)]
struct OpenAiFunction {
    name: String,
    description: String,
    parameters: serde_json::Value,
}

#[derive(Debug, Deserialize)]
struct OpenAiResponse {
    choices: Vec<OpenAiChoice>,
    model: String,
    usage: Option<OpenAiUsage>,
}

#[derive(Debug, Deserialize)]
struct OpenAiChoice {
    message: OpenAiMessage,
    finish_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
struct OpenAiUsage {
    prompt_tokens: u32,
    completion_tokens: u32,
}

// --- OpenAI Streaming Wire Types (private) ---

#[derive(Debug, Deserialize)]
struct OpenAiStreamChunk {
    choices: Vec<OpenAiStreamChoice>,
    #[allow(dead_code)]
    model: Option<String>,
    usage: Option<OpenAiUsage>,
}

#[derive(Debug, Deserialize)]
struct OpenAiStreamChoice {
    #[allow(dead_code)]
    index: usize,
    delta: OpenAiStreamDelta,
    finish_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
struct OpenAiStreamDelta {
    #[allow(dead_code)]
    role: Option<String>,
    content: Option<String>,
    #[serde(default)]
    tool_calls: Option<Vec<OpenAiStreamToolCallDelta>>,
}

#[derive(Debug, Deserialize)]
struct OpenAiStreamToolCallDelta {
    index: usize,
    id: Option<String>,
    #[allow(dead_code)]
    r#type: Option<String>,
    function: Option<OpenAiStreamFunctionDelta>,
}

#[derive(Debug, Deserialize)]
struct OpenAiStreamFunctionDelta {
    name: Option<String>,
    arguments: Option<String>,
}

/// Wrapper to allow serializing a StreamEvent back into a synthetic SSE data line
/// when a single chunk produces multiple events.
struct SyntheticEvent(StreamEvent);

impl serde::Serialize for SyntheticEvent {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let mut map = serializer.serialize_map(None)?;
        match &self.0 {
            StreamEvent::TextDelta(text) => {
                map.serialize_entry("_synthetic", "text_delta")?;
                map.serialize_entry("text", text)?;
            }
            StreamEvent::ToolUseStart { index, id, name } => {
                map.serialize_entry("_synthetic", "tool_use_start")?;
                map.serialize_entry("index", index)?;
                map.serialize_entry("id", id)?;
                map.serialize_entry("name", name)?;
            }
            StreamEvent::InputJsonDelta(json) => {
                map.serialize_entry("_synthetic", "input_json_delta")?;
                map.serialize_entry("json", json)?;
            }
            StreamEvent::ContentBlockStop { index } => {
                map.serialize_entry("_synthetic", "content_block_stop")?;
                map.serialize_entry("index", index)?;
            }
            StreamEvent::MessageDelta { stop_reason, .. } => {
                map.serialize_entry("_synthetic", "message_delta")?;
                map.serialize_entry("stop_reason", stop_reason)?;
            }
            StreamEvent::MessageStop => {
                map.serialize_entry("_synthetic", "message_stop")?;
            }
        }
        map.end()
    }
}

fn parse_synthetic_event(value: &serde_json::Value) -> Option<StreamEvent> {
    let kind = value.get("_synthetic")?.as_str()?;
    match kind {
        "text_delta" => Some(StreamEvent::TextDelta(
            value.get("text")?.as_str()?.to_string(),
        )),
        "tool_use_start" => Some(StreamEvent::ToolUseStart {
            index: value.get("index")?.as_u64()? as usize,
            id: value.get("id")?.as_str()?.to_string(),
            name: value.get("name")?.as_str()?.to_string(),
        }),
        "input_json_delta" => Some(StreamEvent::InputJsonDelta(
            value.get("json")?.as_str()?.to_string(),
        )),
        "content_block_stop" => Some(StreamEvent::ContentBlockStop {
            index: value.get("index")?.as_u64()? as usize,
        }),
        "message_delta" => Some(StreamEvent::MessageDelta {
            stop_reason: value
                .get("stop_reason")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string()),
            usage: None,
        }),
        "message_stop" => Some(StreamEvent::MessageStop),
        _ => None,
    }
}

/// Uma chamada de ferramenta em montagem, enquanto os pedacos chegam.
#[derive(Debug)]
struct ChamadaEmMontagem {
    id: String,
    name: String,
    arguments: String,
}

/// Monta as chamadas de ferramenta de um stream OpenAI-compativel (#2138).
///
/// # Por que montar aqui, e nao no runtime
///
/// O `/v1/chat/completions` em streaming nao delimita bloco: nao ha
/// `content_block_start`/`stop` como no Anthropic. As chamadas paralelas
/// chegam em sequencia, os pedacos de argumento podem vir intercalados, e o
/// unico fim e o `finish_reason: "tool_calls"` — um so, para todas. O
/// acumulador do runtime guarda **uma** chamada por vez, entao, emitindo os
/// eventos crus, a segunda `ToolUseStart` sobrescrevia a primeira e so a
/// ultima chamada era executada.
///
/// Aqui os pedacos sao absorvidos e, na drenagem, saem ja delimitados:
/// `ToolUseStart` → `InputJsonDelta` → `ContentBlockStop` por chamada, na
/// ordem de chegada. O runtime (e o `/v1/messages` do gateway, que repassa os
/// mesmos eventos) continua lendo o formato que ja lia.
///
/// # A chave
///
/// O `index` do delta e a chave normal, mas nao da sozinho:
/// - servidor que **repete o id** a cada pedaco tem de render UMA chamada,
///   com os argumentos concatenados;
/// - servidor que manda **toda chamada com `index: 0`** e so distingue pelo
///   id tem de render uma chamada por id.
///
/// Por isso o id, quando vem, manda: id ja visto reaproveita a chamada; id
/// novo abre outra e passa a ser o dono daquele indice. Sem id, o indice
/// decide.
#[derive(Debug, Default)]
struct MontagemDeToolCalls {
    chamadas: Vec<ChamadaEmMontagem>,
    /// `index` do delta → posicao em `chamadas`.
    por_indice: std::collections::HashMap<usize, usize>,
}

impl MontagemDeToolCalls {
    fn vazia(&self) -> bool {
        self.chamadas.is_empty()
    }

    fn absorver(&mut self, tc: &OpenAiStreamToolCallDelta) {
        let posicao = match tc.id.as_deref().filter(|id| !id.is_empty()) {
            Some(id) => match self.chamadas.iter().position(|c| c.id == id) {
                Some(p) => {
                    self.por_indice.insert(tc.index, p);
                    p
                }
                None => {
                    self.chamadas.push(ChamadaEmMontagem {
                        id: id.to_string(),
                        name: String::new(),
                        arguments: String::new(),
                    });
                    let p = self.chamadas.len() - 1;
                    self.por_indice.insert(tc.index, p);
                    p
                }
            },
            None => match self.por_indice.get(&tc.index) {
                Some(p) => *p,
                // Pedaco sem id e sem indice conhecido: sem id a chamada nao
                // e executavel, mas guardar o que chegou mantem os pedacos
                // seguintes do mesmo indice juntos.
                None => {
                    self.chamadas.push(ChamadaEmMontagem {
                        id: String::new(),
                        name: String::new(),
                        arguments: String::new(),
                    });
                    let p = self.chamadas.len() - 1;
                    self.por_indice.insert(tc.index, p);
                    p
                }
            },
        };

        let Some(chamada) = self.chamadas.get_mut(posicao) else {
            return;
        };
        if let Some(func) = &tc.function {
            if let Some(nome) = &func.name
                && !nome.is_empty()
                && chamada.name.is_empty()
            {
                chamada.name = nome.clone();
            }
            if let Some(args) = &func.arguments {
                chamada.arguments.push_str(args);
            }
        }
    }

    /// Esvazia a montagem e devolve os eventos ja delimitados.
    ///
    /// Chamada sem id fica de fora: sem id nao ha como casar o
    /// `ToolResult` de volta, e era o que acontecia antes (o runtime so
    /// abria chamada no `ToolUseStart`, que so existia com id).
    fn drenar(&mut self) -> Vec<StreamEvent> {
        self.por_indice.clear();
        let mut eventos = Vec::new();
        for (posicao, chamada) in std::mem::take(&mut self.chamadas).into_iter().enumerate() {
            if chamada.id.is_empty() {
                continue;
            }
            eventos.push(StreamEvent::ToolUseStart {
                index: posicao,
                id: chamada.id,
                name: chamada.name,
            });
            if !chamada.arguments.is_empty() {
                eventos.push(StreamEvent::InputJsonDelta(chamada.arguments));
            }
            eventos.push(StreamEvent::ContentBlockStop { index: posicao });
        }
        eventos
    }
}

/// Devolve o primeiro evento e empurra o resto de volta no buffer como blocos
/// SSE sinteticos, preservando a ordem.
fn primeiro_e_resto_no_buffer(
    eventos: Vec<StreamEvent>,
    buffer: &mut String,
) -> Option<StreamEvent> {
    let mut iter = eventos.into_iter();
    let primeiro = iter.next()?;
    for extra in iter.rev() {
        if let Ok(json) = serde_json::to_string(&SyntheticEvent(extra)) {
            *buffer = format!("data: {json}\n\n{buffer}");
        }
    }
    Some(primeiro)
}

/// Parse an OpenAI streaming chunk into one or more StreamEvents.
///
/// Os deltas de tool call nao viram evento na hora: sao absorvidos por
/// `montagem` e saem na drenagem (`finish_reason`, `[DONE]` ou fim do corpo).
fn parse_stream_chunk(data: &str, montagem: &mut MontagemDeToolCalls) -> Option<Vec<StreamEvent>> {
    let value: serde_json::Value = serde_json::from_str(data).ok()?;

    // Handle synthetic events we pushed back into the buffer
    if value.get("_synthetic").is_some() {
        return parse_synthetic_event(&value).map(|e| vec![e]);
    }

    let chunk: OpenAiStreamChunk = serde_json::from_value(value).ok()?;

    let choice = chunk.choices.first()?;
    let mut events = Vec::new();

    // Text content delta
    if let Some(content) = &choice.delta.content
        && !content.is_empty()
    {
        events.push(StreamEvent::TextDelta(content.clone()));
    }

    // Tool call deltas
    if let Some(tool_calls) = &choice.delta.tool_calls {
        for tc in tool_calls {
            montagem.absorver(tc);
        }
    }

    // finish_reason signals end of generation
    if let Some(reason) = &choice.finish_reason {
        let stop_reason = match reason.as_str() {
            "stop" => "end_turn".to_string(),
            "tool_calls" => "tool_use".to_string(),
            other => other.to_string(),
        };

        let usage = chunk.usage.map(|u| Usage {
            input_tokens: u.prompt_tokens,
            output_tokens: u.completion_tokens,
        });

        // O fim da geracao e o unico fim que este formato da para as
        // chamadas: tudo que estava em montagem sai aqui, delimitado.
        events.extend(montagem.drenar());

        events.push(StreamEvent::MessageDelta {
            stop_reason: Some(stop_reason),
            usage,
        });
    }

    if events.is_empty() {
        None
    } else {
        Some(events)
    }
}

// --- Conversion ---

fn from_openai_response(response: OpenAiResponse) -> LlmResponse {
    let choice = response.choices.into_iter().next();

    let (content, stop_reason) = match choice {
        Some(c) => {
            let mut blocks = Vec::new();

            if let Some(text) = &c.message.content
                && !text.is_empty()
            {
                blocks.push(ContentBlock::Text { text: text.clone() });
            }

            if let Some(tool_calls) = c.message.tool_calls {
                for tc in tool_calls {
                    let input: serde_json::Value =
                        serde_json::from_str(&tc.function.arguments).unwrap_or_default();
                    blocks.push(ContentBlock::ToolUse {
                        id: tc.id,
                        name: tc.function.name,
                        input,
                    });
                }
            }

            // Map OpenAI finish_reason to Anthropic-style stop_reason
            let stop = c.finish_reason.map(|r| match r.as_str() {
                "stop" => "end_turn".to_string(),
                "tool_calls" => "tool_use".to_string(),
                other => other.to_string(),
            });

            (blocks, stop)
        }
        None => (vec![], None),
    };

    LlmResponse {
        content,
        model: response.model,
        usage: response.usage.map(|u| Usage {
            input_tokens: u.prompt_tokens,
            output_tokens: u.completion_tokens,
        }),
        stop_reason,
    }
}

/// Os populares anunciados na lista curada de `/models` (#1298).
fn modelos_populares() -> Vec<&'static str> {
    vec![
        "openai/gpt-4o",
        "openai/gpt-4o-mini",
        "openai/gpt-4",
        "openai/gpt-3.5-turbo",
        "anthropic/claude-sonnet-4.5",
        "anthropic/claude-opus-4.5",
        "anthropic/claude-haiku-4.5",
        "google/gemini-2.5-pro",
        "google/gemini-2.5-flash",
        "meta-llama/llama-3.1-70b-instruct",
        "meta-llama/llama-3.3-70b-instruct",
        "deepseek/deepseek-r1",
        "mistralai/mistral-large",
        "qwen/qwen-plus",
        "moonshotai/kimi-k2",
        "openrouter/auto",
    ]
}

/// Os populares que o catálogo completo confirma — a lista curada que
/// `available_models` anuncia.
fn curada_do_catalogo(completa: &[String]) -> Vec<String> {
    modelos_populares()
        .into_iter()
        .filter(|m| completa.iter().any(|c| c.as_str() == *m))
        .map(str::to_string)
        .collect()
}

/// #1298: classificação pura do identificador contra os dois níveis de
/// catálogo — a regra que o `validar_modelo` do OpenRouter aplica. O modelo
/// pode estar nos dois (anunciado), só no completo (rota válida com nome não
/// anunciado) ou em nenhum (recusa).
fn classificar_no_catalogo(
    curada: &[String],
    completa: &[String],
    model: &str,
) -> ValidacaoDeModelo {
    if !completa.iter().any(|m| m == model) {
        return ValidacaoDeModelo::Ausente;
    }
    if curada.iter().any(|m| m == model) {
        ValidacaoDeModelo::Listado
    } else {
        ValidacaoDeModelo::ListadoForaDaCurada
    }
}

/// Assinatura do 404 determinístico de roteamento do OpenRouter (#1299): a
/// preferência `provider.only` em vigor não tem interseção com os providers
/// que servem o modelo. Repetir não muda nada — não é condição transitória.
const ASSINATURA_ROTEAMENTO_404: &str = "No allowed providers are available";

/// Trecho do corpo que segue a um marcador, colapsado em uma linha. O corpo
/// da falha de roteamento delimita os segmentos `Providers serving <model>:`
/// e `permits only:` com linha em branco — é deles que a mensagem da #1299
/// tira a restrição efetiva e a lista de providers compatíveis.
fn segmento_apos(body: &str, marcador: &str) -> Option<String> {
    let idx = body.find(marcador)? + marcador.len();
    let resto = &body[idx..];
    let fim = resto.find("\n\n").unwrap_or(resto.len());
    Some(
        resto[..fim]
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" "),
    )
}

/// #1299: classifica o 404 `No allowed providers are available` do OpenRouter
/// como erro de configuração de roteamento — não-transitório — e devolve a
/// mensagem acionável: modelo, restrição efetiva, providers compatíveis e
/// caminho de recuperação. Qualquer outro caso devolve `None` e segue para o
/// erro cru.
///
/// Política de segurança da issue: o Garra **não** relaxa `provider.only`.
/// A correção é detectar e explicar; afrouxar a preferência é decisão do
/// operador. O gate `is_openrouter` evita dar orientação de OpenRouter a um
/// endpoint compatível qualquer que devolva o mesmo texto.
fn erro_de_roteamento_openrouter(
    is_openrouter: bool,
    status: u16,
    body: &str,
    model: &str,
) -> Option<Error> {
    if !is_openrouter || status != 404 || !body.contains(ASSINATURA_ROTEAMENTO_404) {
        return None;
    }
    let mut msg = format!(
        "O modelo '{model}' não pode ser servido por nenhum provider permitido \
         pela preferência `provider.only` em vigor — erro de configuração de \
         roteamento (não-transitório; não será retriado)."
    );
    if let Some(permitido) = segmento_apos(body, "permits only:") {
        msg.push_str(&format!("\n\nPermitido atualmente: {permitido}"));
    }
    if let Some(compativeis) = segmento_apos(body, &format!("Providers serving {model}:")) {
        msg.push_str(&format!("\nProviders compatíveis: {compativeis}"));
    }
    msg.push_str(
        "\n\nTente:\n  /model <outro-modelo> — troca o modelo no mesmo turno\n  \
         ajuste a preferência de providers (`provider.only`) na sua conta \
         OpenRouter — o Garra não altera essa preferência por conta própria",
    );
    Some(Error::Agent(msg))
}

/// Frase de erro de um evento SSE `data:` JSON, ja sanitizada (#1737 F5).
///
/// Devolve `None` quando `data` nao e JSON ou nao carrega erro (nem `error`
/// string/objeto, nem `message` no topo) — o evento nao e um erro e o loop
/// de parsing segue para a proxima linha.
///
/// `{"error":{"message":..}}` e `{"error":"texto"}` passam por
/// [`crate::providers::corpo_de_erro_sanitizado`], que extrai so a frase do
/// provider (fora o `user_id` do OpenRouter) e trunca por caractere. Era por
/// aqui que o objeto `{"error":{..}}` escapava sem ser reconhecido e o corpo
/// cru acabava no `warn!` de fallback. So `{"message":".."}` no topo trunca
/// direto com [`crate::providers::truncar`].
fn erro_no_corpo_sse(data: &str) -> Option<String> {
    let json_val = serde_json::from_str::<serde_json::Value>(data).ok()?;
    match json_val.get("error") {
        Some(e) if e.is_string() || e.is_object() => {
            Some(crate::providers::corpo_de_erro_sanitizado(data))
        }
        _ => {
            let message = json_val.get("message")?.as_str()?;
            Some(crate::providers::frase_do_provider(message, 200))
        }
    }
}

/// Mensagem para um objeto de erro entregue com HTTP 200 (#1726).
///
/// O OpenRouter responde `200` com `{"error":{"message":..,"code":400}}` em
/// vez de `400` em alguns caminhos. Quando `error.code` e um status HTTP, ele
/// vai como `status=NNN` na mensagem para a classificacao de quem le o texto
/// (`status_http_do_erro` no gateway, `is_retryable_error` no runtime) ser a
/// mesma do caminho nao-200 — antes, um modelo invalido entregue assim
/// continuava virando 500. So a frase do provider entra; nunca o corpo.
fn mensagem_de_erro_no_corpo_200(error: &serde_json::Value) -> String {
    // `error` pode ser o objeto `{"message":..}` ou uma string crua
    // (`{"error":"texto"}`). Em ambos os casos truncamos por caractere para
    // nao repassar um corpo arbitrariamente longo (#1737 F5).
    let bruto = error
        .get("message")
        .and_then(|m| m.as_str())
        .or_else(|| error.as_str())
        .unwrap_or("unknown error");
    let msg = crate::providers::frase_do_provider(bruto, 200);
    match error
        .get("code")
        .and_then(|c| c.as_u64())
        .filter(|c| (100..600).contains(c))
    {
        Some(code) => {
            format!("openai API error: status={code} (no corpo, com HTTP 200), body={msg}")
        }
        None => format!("openai API error: {msg}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::ToolDefinition;

    /// #1726: erro no corpo com HTTP 200 carrega `status=` quando o `code` e
    /// um status HTTP, e so a frase do provider — o `user_id` fica de fora.
    #[test]
    fn erro_no_corpo_200_leva_status_quando_o_code_e_http() {
        let corpo: serde_json::Value = serde_json::from_str(
            r#"{"error":{"message":"garraia is not a valid model ID","code":400},"user_id":"user_30DUSuPezaeY1jmnFqymmg2ApXf"}"#,
        )
        .expect("json");
        let msg = mensagem_de_erro_no_corpo_200(&corpo["error"]);
        assert_eq!(
            msg,
            "openai API error: status=400 (no corpo, com HTTP 200), body=garraia is not a valid model ID"
        );
        assert_eq!(
            crate::providers::status_http_do_erro(&Error::Agent(msg.clone())),
            Some(400)
        );
        assert!(!msg.contains("user_"), "{msg}");

        // `code` que nao e status HTTP (string, ou numero fora da faixa) nao
        // vira `status=`; sem `message`, a frase generica.
        let sem_status = mensagem_de_erro_no_corpo_200(
            &serde_json::json!({"message": "x", "code": "invalid_request_error"}),
        );
        assert_eq!(sem_status, "openai API error: x");
        let fora = mensagem_de_erro_no_corpo_200(&serde_json::json!({"message": "x", "code": 7}));
        assert_eq!(fora, "openai API error: x");
        assert_eq!(
            mensagem_de_erro_no_corpo_200(&serde_json::json!({})),
            "openai API error: unknown error"
        );
    }

    /// #1737 F5: erro SSE entregue como objeto `{"error":{...}}` agora e
    /// reconhecido e sai sanitizado. Antes o `.as_str()` sobre o objeto dava
    /// `None`, o evento passava batido, e o corpo cru — com o `user_id` do
    /// OpenRouter — vazava no `warn!` de fallback.
    #[test]
    fn erro_sse_com_objeto_e_user_id_sai_sanitizado() {
        let data = r#"{"error":{"message":"bad","code":400},"user_id":"user_30DUSuPezaeY1jmnFqymmg2ApXf"}"#;
        let frase = erro_no_corpo_sse(data).expect("erro reconhecido");
        assert_eq!(frase, "bad (code=400)");
        assert!(!frase.contains("user_"), "{frase}");
    }

    /// #1737 F5: erro SSE com `error` string de caracteres multibyte nao entra
    /// em panico — o corte por byte (`&s[..200]`) quebrava na fronteira do `é`
    /// — e sai truncado por caractere.
    #[test]
    fn erro_sse_multibyte_nao_entra_em_panico() {
        let valor = format!("a{}", "é".repeat(300));
        let data = format!(r#"{{"error":"{valor}"}}"#);
        let frase = erro_no_corpo_sse(&data).expect("erro reconhecido");
        assert_eq!(frase.chars().count(), 201, "200 + o marcador: {frase}");
        assert!(frase.ends_with('…'), "{frase}");
    }

    /// #1737 F5: `message` longa no corpo com HTTP 200 e truncada, e o
    /// contrato `status=` que `status_http_do_erro` le continua intacto.
    #[test]
    fn corpo_200_com_message_longa_e_truncado_e_mantem_status() {
        let erro = serde_json::json!({"message": "m".repeat(300), "code": 400});
        let msg = mensagem_de_erro_no_corpo_200(&erro);
        assert_eq!(
            crate::providers::status_http_do_erro(&Error::Agent(msg.clone())),
            Some(400)
        );
        let corpo = msg.split_once("body=").expect("prefixo body=").1;
        assert_eq!(corpo.chars().count(), 201, "200 + o marcador: {corpo}");
        assert!(corpo.ends_with('…'), "{msg}");
    }

    #[derive(Debug)]
    struct Camada(&'static str, Option<Box<Camada>>);
    impl std::fmt::Display for Camada {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str(self.0)
        }
    }
    impl std::error::Error for Camada {
        fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
            self.1
                .as_deref()
                .map(|c| c as &(dyn std::error::Error + 'static))
        }
    }

    #[test]
    fn com_causa_desce_a_cadeia_sem_repetir() {
        let erro = Camada(
            "error decoding response body",
            Some(Box::new(Camada(
                "connection closed before message completed",
                Some(Box::new(Camada(
                    "connection closed before message completed",
                    None,
                ))),
            ))),
        );
        assert_eq!(
            com_causa(&erro),
            "error decoding response body: connection closed before message completed"
        );
        assert_eq!(com_causa(&Camada("sozinho", None)), "sozinho");
    }

    /// Servidor que promete um corpo e fecha a conexao no meio: o erro que o
    /// provider devolve tem de trazer a causa, nao so o rotulo do reqwest.
    #[tokio::test]
    async fn corpo_truncado_diz_a_causa() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind efemero");
        let porta = listener.local_addr().expect("endereco local").port();
        let servidor = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.expect("accept");
            let mut buf = vec![0u8; 16 * 1024];
            let mut lido = Vec::new();
            while !lido.windows(4).any(|w| w == b"\r\n\r\n") {
                let n = sock.read(&mut buf).await.expect("read");
                if n == 0 {
                    break;
                }
                lido.extend_from_slice(&buf[..n]);
            }
            sock.write_all(
                b"HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: 500\r\n\r\n{\"id\":",
            )
            .await
            .expect("write");
            sock.flush().await.expect("flush");
            drop(sock);
        });

        let provider = OpenAiProvider::new(
            "chave-de-teste",
            Some("modelo".to_string()),
            Some(format!("http://127.0.0.1:{porta}/v1")),
        );
        let request = LlmRequest {
            model: String::new(),
            messages: vec![ChatMessage {
                role: ChatRole::User,
                content: MessagePart::Text("oi".to_string()),
            }],
            system: None,
            max_tokens: Some(16),
            temperature: None,
            tools: vec![],
        };
        let erro = provider
            .complete(&request)
            .await
            .expect_err("corpo truncado tem de falhar")
            .to_string();
        servidor.await.expect("servidor");
        assert!(erro.contains("failed to read response body"), "{erro}");
        let depois = erro
            .split("error decoding response body")
            .nth(1)
            .unwrap_or_default();
        assert!(
            depois.starts_with(": ") && depois.len() > 2,
            "o erro tem de trazer a causa depois do rotulo: {erro}"
        );
    }

    #[test]
    fn builds_request_with_default_model() {
        let provider = OpenAiProvider::new("test-key", None, None);
        let request = LlmRequest {
            model: String::new(),
            messages: vec![ChatMessage {
                role: ChatRole::User,
                content: MessagePart::Text("hello".to_string()),
            }],
            system: Some("You are helpful".to_string()),
            max_tokens: Some(1024),
            temperature: None,
            tools: vec![],
        };

        let openai_req = provider.build_request(&request);
        assert_eq!(openai_req.model, DEFAULT_MODEL);
        // System message should be first
        assert_eq!(openai_req.messages[0].role, "system");
        assert_eq!(
            openai_req.messages[0].content,
            Some("You are helpful".to_string())
        );
        assert_eq!(openai_req.messages[1].role, "user");
        assert!(openai_req.tools.is_none());
    }

    #[test]
    fn serializes_request_correctly() {
        let req = OpenAiRequest {
            model: "gpt-4o".to_string(),
            messages: vec![OpenAiMessage {
                role: "user".to_string(),
                content: Some("Hello".to_string()),
                tool_calls: None,
                tool_call_id: None,
            }],
            max_tokens: Some(1024),
            temperature: None,
            tools: None,
        };

        let json = serde_json::to_value(&req).unwrap();
        assert_eq!(json["model"], "gpt-4o");
        assert_eq!(json["max_tokens"], 1024);
        assert_eq!(json["messages"][0]["role"], "user");
        assert_eq!(json["messages"][0]["content"], "Hello");
        assert!(json.get("temperature").is_none());
        assert!(json.get("tools").is_none());
    }

    #[test]
    fn deserializes_text_response() {
        let json = r#"{
            "choices": [{
                "message": {
                    "role": "assistant",
                    "content": "Hello! How can I help?"
                },
                "finish_reason": "stop"
            }],
            "model": "gpt-4o",
            "usage": {
                "prompt_tokens": 10,
                "completion_tokens": 20
            }
        }"#;

        let response: OpenAiResponse = serde_json::from_str(json).unwrap();
        let llm_response = from_openai_response(response);

        assert_eq!(llm_response.content.len(), 1);
        match &llm_response.content[0] {
            ContentBlock::Text { text } => assert_eq!(text, "Hello! How can I help?"),
            _ => panic!("expected text block"),
        }
        assert_eq!(llm_response.stop_reason, Some("end_turn".to_string()));
        assert_eq!(llm_response.usage.as_ref().unwrap().input_tokens, 10);
        assert_eq!(llm_response.usage.as_ref().unwrap().output_tokens, 20);
    }

    #[test]
    fn deserializes_tool_call_response() {
        let json = r#"{
            "choices": [{
                "message": {
                    "role": "assistant",
                    "content": "Let me check that.",
                    "tool_calls": [{
                        "id": "call_123",
                        "type": "function",
                        "function": {
                            "name": "bash",
                            "arguments": "{\"command\":\"echo hello\"}"
                        }
                    }]
                },
                "finish_reason": "tool_calls"
            }],
            "model": "gpt-4o",
            "usage": {"prompt_tokens": 50, "completion_tokens": 30}
        }"#;

        let response: OpenAiResponse = serde_json::from_str(json).unwrap();
        let llm_response = from_openai_response(response);

        assert_eq!(llm_response.content.len(), 2);
        assert_eq!(llm_response.stop_reason, Some("tool_use".to_string()));

        match &llm_response.content[1] {
            ContentBlock::ToolUse { id, name, input } => {
                assert_eq!(id, "call_123");
                assert_eq!(name, "bash");
                assert_eq!(input["command"], "echo hello");
            }
            _ => panic!("expected tool_use block"),
        }
    }

    #[test]
    fn converts_tool_result_to_tool_messages() {
        let provider = OpenAiProvider::new("test-key", None, None);
        let request = LlmRequest {
            model: String::new(),
            messages: vec![
                ChatMessage {
                    role: ChatRole::Assistant,
                    content: MessagePart::Parts(vec![ContentBlock::ToolUse {
                        id: "call_123".to_string(),
                        name: "bash".to_string(),
                        input: serde_json::json!({"command": "echo hi"}),
                    }]),
                },
                ChatMessage {
                    role: ChatRole::User,
                    content: MessagePart::Parts(vec![ContentBlock::ToolResult {
                        tool_use_id: "call_123".to_string(),
                        content: "hi\n".to_string(),
                    }]),
                },
            ],
            system: None,
            max_tokens: None,
            temperature: None,
            tools: vec![],
        };

        let openai_req = provider.build_request(&request);
        // Assistant message with tool_calls
        assert_eq!(openai_req.messages[0].role, "assistant");
        assert!(openai_req.messages[0].tool_calls.is_some());
        // Tool result as role=tool message
        assert_eq!(openai_req.messages[1].role, "tool");
        assert_eq!(
            openai_req.messages[1].tool_call_id,
            Some("call_123".to_string())
        );
        assert_eq!(openai_req.messages[1].content, Some("hi\n".to_string()));
    }

    #[test]
    fn endpoint_openrouter_no_duplication() {
        let provider = OpenAiProvider::new(
            "test-key",
            None,
            Some("https://openrouter.ai/api/v1".to_string()),
        );
        let endpoint = provider.endpoint();
        assert!(
            !endpoint.contains("/v1/v1/"),
            "endpoint should not have /v1/v1/ duplication: {}",
            endpoint
        );
        assert_eq!(endpoint, "https://openrouter.ai/api/v1/chat/completions");
    }

    #[test]
    fn endpoint_strips_trailing_slash() {
        let provider =
            OpenAiProvider::new("key", None, Some("https://api.example.com/".to_string()));
        assert_eq!(
            provider.endpoint(),
            "https://api.example.com/v1/chat/completions"
        );
    }

    #[test]
    fn parses_text_stream_chunk() {
        let data = r#"{"id":"chatcmpl-abc","object":"chat.completion.chunk","model":"gpt-4o","choices":[{"index":0,"delta":{"role":"assistant","content":"Hello"},"finish_reason":null}]}"#;
        let events = eventos_do_stream(&[data]);
        assert_eq!(events.len(), 1);
        assert!(matches!(&events[0], StreamEvent::TextDelta(t) if t == "Hello"));
    }

    /// Roda uma sequencia de chunks pela MESMA montagem, como o stream de
    /// producao faz, e devolve todos os eventos na ordem (#2138).
    fn eventos_do_stream(chunks: &[&str]) -> Vec<StreamEvent> {
        let mut montagem = MontagemDeToolCalls::default();
        let mut eventos = Vec::new();
        for chunk in chunks {
            if let Some(lote) = parse_stream_chunk(chunk, &mut montagem) {
                eventos.extend(lote);
            }
        }
        eventos.extend(montagem.drenar());
        eventos
    }

    /// As chamadas montadas, na ordem: `(id, nome, argumentos)`. Exige que
    /// cada `ToolUseStart` feche com o seu `ContentBlockStop` antes do
    /// proximo comecar — o contrato de que o acumulador do runtime depende.
    fn chamadas_montadas(eventos: &[StreamEvent]) -> Vec<(String, String, String)> {
        let mut chamadas = Vec::new();
        let mut atual: Option<(String, String, String)> = None;
        for e in eventos {
            match e {
                StreamEvent::ToolUseStart { id, name, .. } => {
                    assert!(
                        atual.is_none(),
                        "ToolUseStart de `{id}` com outra chamada ainda aberta: {eventos:?}"
                    );
                    atual = Some((id.clone(), name.clone(), String::new()));
                }
                StreamEvent::InputJsonDelta(json) => {
                    let (_, _, args) = atual.as_mut().unwrap_or_else(|| {
                        panic!("InputJsonDelta sem chamada aberta: {eventos:?}")
                    });
                    args.push_str(json);
                }
                StreamEvent::ContentBlockStop { .. } => {
                    if let Some(c) = atual.take() {
                        chamadas.push(c);
                    }
                }
                _ => {}
            }
        }
        assert!(atual.is_none(), "chamada aberta sem fim: {eventos:?}");
        chamadas
    }

    #[test]
    fn parses_tool_call_stream_chunks() {
        // Primeiro chunk: abre a chamada com id e nome; o segundo traz os
        // argumentos. Os eventos so saem no fim, ja montados.
        let eventos = eventos_do_stream(&[
            r#"{"id":"chatcmpl-abc","object":"chat.completion.chunk","model":"gpt-4o","choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"call_123","type":"function","function":{"name":"bash","arguments":""}}]},"finish_reason":null}]}"#,
            r#"{"id":"chatcmpl-abc","object":"chat.completion.chunk","model":"gpt-4o","choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"function":{"arguments":"{\"cmd\":1}"}}]},"finish_reason":null}]}"#,
            r#"{"id":"chatcmpl-abc","object":"chat.completion.chunk","model":"gpt-4o","choices":[{"index":0,"delta":{},"finish_reason":"tool_calls"}]}"#,
        ]);
        assert_eq!(
            chamadas_montadas(&eventos),
            vec![(
                "call_123".to_string(),
                "bash".to_string(),
                r#"{"cmd":1}"#.to_string()
            )]
        );
    }

    /// #2138 (b): duas chamadas paralelas chegam em sequencia, com um unico
    /// `finish_reason: tool_calls` no fim. Antes do fix o stream emitia
    /// `ToolUseStart` da segunda com a primeira ainda aberta e um unico
    /// `ContentBlockStop`, entao so a ultima era executada.
    #[test]
    fn duas_chamadas_paralelas_em_sequencia_viram_duas_chamadas() {
        let eventos = eventos_do_stream(&[
            r#"{"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"call_a","type":"function","function":{"name":"file_read","arguments":""}}]},"finish_reason":null}]}"#,
            r#"{"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"function":{"arguments":"{\"path\":\"a\"}"}}]},"finish_reason":null}]}"#,
            r#"{"choices":[{"index":0,"delta":{"tool_calls":[{"index":1,"id":"call_b","type":"function","function":{"name":"file_write","arguments":""}}]},"finish_reason":null}]}"#,
            r#"{"choices":[{"index":0,"delta":{"tool_calls":[{"index":1,"function":{"arguments":"{\"path\":\"b\"}"}}]},"finish_reason":null}]}"#,
            r#"{"choices":[{"index":0,"delta":{},"finish_reason":"tool_calls"}]}"#,
        ]);
        assert_eq!(
            chamadas_montadas(&eventos),
            vec![
                (
                    "call_a".to_string(),
                    "file_read".to_string(),
                    r#"{"path":"a"}"#.to_string()
                ),
                (
                    "call_b".to_string(),
                    "file_write".to_string(),
                    r#"{"path":"b"}"#.to_string()
                ),
            ]
        );
    }

    /// #2138 (c): fragmentos de argumento das duas chamadas INTERCALADOS —
    /// cada pedaco tem de ir para a chamada do seu indice, nunca para a
    /// ultima aberta.
    #[test]
    fn argumentos_intercalados_vao_para_a_chamada_do_indice() {
        let eventos = eventos_do_stream(&[
            r#"{"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"call_a","function":{"name":"somar","arguments":"{\"x\":"}},{"index":1,"id":"call_b","function":{"name":"subtrair","arguments":"{\"y\":"}}]},"finish_reason":null}]}"#,
            r#"{"choices":[{"index":0,"delta":{"tool_calls":[{"index":1,"function":{"arguments":"2"}}]},"finish_reason":null}]}"#,
            r#"{"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"function":{"arguments":"1"}}]},"finish_reason":null}]}"#,
            r#"{"choices":[{"index":0,"delta":{"tool_calls":[{"index":1,"function":{"arguments":"}"}},{"index":0,"function":{"arguments":"}"}}]},"finish_reason":null}]}"#,
            r#"{"choices":[{"index":0,"delta":{},"finish_reason":"tool_calls"}]}"#,
        ]);
        assert_eq!(
            chamadas_montadas(&eventos),
            vec![
                (
                    "call_a".to_string(),
                    "somar".to_string(),
                    r#"{"x":1}"#.to_string()
                ),
                (
                    "call_b".to_string(),
                    "subtrair".to_string(),
                    r#"{"y":2}"#.to_string()
                ),
            ]
        );
    }

    /// #2138 (d): servidor que REPETE o id em todo pedaco. Isso e uma
    /// chamada so, com os argumentos concatenados — nao uma por pedaco.
    #[test]
    fn id_repetido_em_todo_pedaco_vira_uma_chamada_so() {
        let eventos = eventos_do_stream(&[
            r#"{"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"call_a","function":{"name":"bash","arguments":"{\"cmd\":"}}]},"finish_reason":null}]}"#,
            r#"{"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"call_a","function":{"name":"bash","arguments":"\"ls\""}}]},"finish_reason":null}]}"#,
            r#"{"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"call_a","function":{"arguments":"}"}}]},"finish_reason":null}]}"#,
            r#"{"choices":[{"index":0,"delta":{},"finish_reason":"tool_calls"}]}"#,
        ]);
        assert_eq!(
            chamadas_montadas(&eventos),
            vec![(
                "call_a".to_string(),
                "bash".to_string(),
                r#"{"cmd":"ls"}"#.to_string()
            )]
        );
    }

    /// #2138 (e): servidor que manda TODA chamada com `index: 0` e so
    /// distingue pelo id. Sao duas chamadas, nao uma com os argumentos
    /// grudados.
    #[test]
    fn mesmo_indice_com_ids_distintos_vira_duas_chamadas() {
        let eventos = eventos_do_stream(&[
            r#"{"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"call_1","function":{"name":"somar","arguments":"{\"x\":1}"}}]},"finish_reason":null}]}"#,
            r#"{"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"call_2","function":{"name":"subtrair","arguments":"{\"y\":2}"}}]},"finish_reason":null}]}"#,
            r#"{"choices":[{"index":0,"delta":{},"finish_reason":"tool_calls"}]}"#,
        ]);
        assert_eq!(
            chamadas_montadas(&eventos),
            vec![
                (
                    "call_1".to_string(),
                    "somar".to_string(),
                    r#"{"x":1}"#.to_string()
                ),
                (
                    "call_2".to_string(),
                    "subtrair".to_string(),
                    r#"{"y":2}"#.to_string()
                ),
            ]
        );
    }

    /// Servidor que fecha o corpo sem nenhum `finish_reason`: o que ja foi
    /// montado nao pode evaporar.
    #[test]
    fn stream_sem_finish_reason_ainda_drena_o_que_montou() {
        let eventos = eventos_do_stream(&[
            r#"{"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"call_a","function":{"name":"bash","arguments":"{}"}}]},"finish_reason":null}]}"#,
        ]);
        assert_eq!(
            chamadas_montadas(&eventos),
            vec![("call_a".to_string(), "bash".to_string(), "{}".to_string())]
        );
    }

    #[test]
    fn parses_finish_reason_stop() {
        let data = r#"{"id":"chatcmpl-abc","object":"chat.completion.chunk","model":"gpt-4o","choices":[{"index":0,"delta":{},"finish_reason":"stop"}]}"#;
        let events = eventos_do_stream(&[data]);
        assert!(
            matches!(&events[0], StreamEvent::MessageDelta { stop_reason: Some(r), .. } if r == "end_turn")
        );
    }

    #[test]
    fn parses_finish_reason_tool_calls() {
        let data = r#"{"id":"chatcmpl-abc","object":"chat.completion.chunk","model":"gpt-4o","choices":[{"index":0,"delta":{},"finish_reason":"tool_calls"}]}"#;
        let events = eventos_do_stream(&[data]);
        // Sem nenhuma chamada montada nao ha o que fechar: so o fim do
        // turno. O `ContentBlockStop` agora sai por chamada, na drenagem.
        assert_eq!(events.len(), 1, "{events:?}");
        assert!(
            matches!(&events[0], StreamEvent::MessageDelta { stop_reason: Some(r), .. } if r == "tool_use")
        );
    }

    #[test]
    fn done_sentinel_returns_none() {
        // [DONE] is not valid JSON, so parse_stream_chunk returns None
        assert!(parse_stream_chunk("[DONE]", &mut MontagemDeToolCalls::default()).is_none());
    }

    #[test]
    fn request_includes_tools_when_provided() {
        let provider = OpenAiProvider::new("test-key", None, None);
        let request = LlmRequest {
            model: String::new(),
            messages: vec![],
            system: None,
            max_tokens: None,
            temperature: None,
            tools: vec![ToolDefinition {
                name: "bash".to_string(),
                description: "Run a command".to_string(),
                input_schema: serde_json::json!({
                    "type": "object",
                    "properties": {"command": {"type": "string"}}
                }),
            }],
        };

        let openai_req = provider.build_request(&request);
        let tools = openai_req.tools.unwrap();
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0].function.name, "bash");
        assert_eq!(tools[0].r#type, "function");
    }

    #[test]
    fn error_body_json_is_detected_before_choices_parse() {
        // Reproduces the OpenRouter case: 200 OK but body is an error object,
        // possibly preceded by SSE keep-alive newlines.
        let bodies = [
            r#"{"error":{"message":"Internal Server Error","code":500}}"#,
            "\n\n\n{\"error\":{\"message\":\"rate limited\",\"code\":429}}",
            "   \n{\"error\":{\"message\":\"model not found\"}}  ",
        ];
        for raw in &bodies {
            let trimmed = raw.trim();
            let val: serde_json::Value = serde_json::from_str(trimmed).unwrap();
            assert!(
                val.get("error").is_some(),
                "body should contain error field: {raw}"
            );
            let msg = val["error"]
                .get("message")
                .and_then(|m| m.as_str())
                .unwrap_or("");
            assert!(!msg.is_empty(), "error message should not be empty");
        }
    }

    /// #1298: classificação do `/model` contra os dois níveis de catálogo do
    /// OpenRouter — a lista curada de `/models` anuncia só os populares, e o
    /// próprio default da ADR 0022 (`z-ai/glm-5.3-flash`) vive fora dela.
    /// Namespace de terceiro servido pelo OpenRouter é rota VÁLIDA com nome
    /// não anunciado, não erro.
    #[test]
    fn classificar_no_catalogo_distingue_curada_de_completa() {
        let curada = vec!["openai/gpt-4o".to_string()];
        let completa = vec![
            "openai/gpt-4o".to_string(),
            "z-ai/glm-5.3-flash".to_string(),
        ];
        assert_eq!(
            classificar_no_catalogo(&curada, &completa, "openai/gpt-4o"),
            ValidacaoDeModelo::Listado
        );
        // Namespace de terceiro via OpenRouter: rota válida, fora da curada.
        assert_eq!(
            classificar_no_catalogo(&curada, &completa, "z-ai/glm-5.3-flash"),
            ValidacaoDeModelo::ListadoForaDaCurada
        );
        // Nem no catálogo completo: recusa transacional.
        assert_eq!(
            classificar_no_catalogo(&curada, &completa, "vendor/inexistente"),
            ValidacaoDeModelo::Ausente
        );
    }

    /// Corpo real do 404 observado na #1299: `provider.only` sem interseção
    /// com os providers que servem o modelo.
    fn corpo_roteamento_1299() -> String {
        "No allowed providers are available for the selected model.\n\n\
         Providers serving deepseek/deepseek-v4-flash-20260731:\n\
         relace, streamlake, baidu, deepinfra, together, fireworks\n\n\
         but your request's provider.only preference permits only:\n\
         open-inference\n\n\
         failed_routing_step: Filter by Allowed Providers"
            .to_string()
    }

    /// #1299: o 404 determinístico de roteamento sai classificado — mensagem
    /// com modelo, restrição efetiva, providers compatíveis e caminho de
    /// recuperação, e sem nenhum segredo.
    #[test]
    fn roteamento_404_e_classificado_com_orientacao() {
        let model = "deepseek/deepseek-v4-flash-20260731";
        let e = erro_de_roteamento_openrouter(true, 404, &corpo_roteamento_1299(), model)
            .expect("404 de roteamento deve ser classificado");
        let msg = e.to_string();
        assert!(msg.contains(model), "{msg}");
        assert!(msg.contains("não-transitório"), "{msg}");
        assert!(
            msg.contains("Permitido atualmente: open-inference"),
            "{msg}"
        );
        assert!(msg.contains("deepinfra"), "{msg}");
        assert!(msg.contains("/model"), "{msg}");
        assert!(msg.contains("provider.only"), "{msg}");
        // O corpo do OpenRouter não carrega credenciais e o trecho repassado
        // não pode introduzir uma.
        assert!(!msg.contains("sk-"), "{msg}");
    }

    /// #1299: nenhum falso positivo — outro 404 (data policy, modelo
    /// inexistente), a mesma assinatura com status de sucesso e a assinatura
    /// fora do OpenRouter seguem para o erro cru. Configuração VÁLIDA de
    /// `provider.only` nunca gera essa assinatura, então não muda de caminho.
    #[test]
    fn outros_404_nao_sao_roteamento() {
        let model = "deepseek/deepseek-v4-flash-20260731";
        assert!(
            erro_de_roteamento_openrouter(
                true,
                404,
                "No endpoints found matching your data policy",
                model
            )
            .is_none()
        );
        assert!(erro_de_roteamento_openrouter(true, 404, "", model).is_none());
        assert!(
            erro_de_roteamento_openrouter(true, 200, &corpo_roteamento_1299(), model).is_none()
        );
        assert!(
            erro_de_roteamento_openrouter(false, 404, &corpo_roteamento_1299(), model).is_none()
        );
    }

    /// #1752: o parser de preset aceita as duas formas (pura e com base) e
    /// recusa tudo que nao for um `@preset/<slug>` bem formado.
    #[test]
    fn preset_do_openrouter_aceita_as_duas_formas_e_recusa_o_resto() {
        let p = preset_do_openrouter("@preset/foo").expect("preset puro");
        assert_eq!(p.base, None);
        assert_eq!(p.slug, "foo");

        let p = preset_do_openrouter("z-ai/glm-5.3-flash@preset/foo").expect("preset com base");
        assert_eq!(p.base, Some("z-ai/glm-5.3-flash"));
        assert_eq!(p.slug, "foo");

        // Base com sufixo `:free` (um `:` e valido no id do OpenRouter).
        let p = preset_do_openrouter("meta-llama/x:free@preset/y").expect("base com sufixo");
        assert_eq!(p.base, Some("meta-llama/x:free"));
        assert_eq!(p.slug, "y");

        for ruim in [
            "@preset/",           // slug vazio
            "x@preset/y",         // base sem barra
            "a/b/c@preset/y",     // base com duas barras
            "@preset/x@preset/y", // dois marcadores
            "@preset/a b",        // slug com espaco
            "@PRESET/x",          // marcador maiusculo
            "a@b",                // `@` fora de um preset
        ] {
            assert!(
                preset_do_openrouter(ruim).is_none(),
                "{ruim} deveria ser recusado"
            );
        }
    }

    /// #1752: a classificacao do erro da sonda, pura, por status e mensagem.
    #[test]
    fn classificar_erro_da_sonda_por_status_e_mensagem() {
        // 400 "is not a valid model ID": o preset nao existe -> recusa.
        assert_eq!(
            classificar_erro_da_sonda("@preset/x", Error::Agent(
                "openai API error: status=400 Bad Request, body=@preset/x is not a valid model ID"
                    .into()
            ))
            .unwrap(),
            ValidacaoDeModelo::Ausente
        );
        // 404 -> recusa.
        assert_eq!(
            classificar_erro_da_sonda(
                "@preset/x",
                Error::Agent("openai API error: status=404 Not Found, body=no such model".into())
            )
            .unwrap(),
            ValidacaoDeModelo::Ausente
        );
        // Falso positivo que a revisao pegou: preset INEXISTENTE cujo nome
        // contem "max_tokens". O OpenRouter ecoa o nome na mensagem, entao
        // o nome e tirado do texto antes de procurar o sinal -> recusa.
        assert_eq!(
            classificar_erro_da_sonda(
                "@preset/max_tokens-fantasma",
                Error::Agent(
                    "openai API error: status=400 Bad Request, body=@preset/max_tokens-fantasma is not a valid model ID"
                        .into()
                )
            )
            .unwrap(),
            ValidacaoDeModelo::Ausente
        );
        // 400 citando max_tokens: o modelo existe, so o teto de 1 token e baixo
        // demais -> validado, sem nome resolvido.
        assert_eq!(
            classificar_erro_da_sonda(
                "@preset/x",
                Error::Agent(
                    "openai API error: status=400 Bad Request, body=max_tokens must be at least 16"
                        .into()
                )
            )
            .unwrap(),
            ValidacaoDeModelo::ValidadoPorSonda {
                modelo_resolvido: None
            }
        );
        // 429, transporte e erro sem `status=` -> propaga (estado mantido).
        assert!(
            classificar_erro_da_sonda(
                "@preset/x",
                Error::Agent("openai API error: status=429, body=rate limit".into())
            )
            .is_err()
        );
        assert!(
            classificar_erro_da_sonda(
                "@preset/x",
                Error::Transport("openai request failed: error sending request".into())
            )
            .is_err()
        );
        assert!(
            classificar_erro_da_sonda("@preset/x", Error::Agent("sem status nenhum".into()))
                .is_err()
        );
    }

    /// #1752: a sonda de preset conta requisicoes e classifica 200/400/429 com
    /// um servidor falso. Preset puro nao consulta o catalogo (0 GET + 1 POST);
    /// com base listada consulta e sonda (1 GET + 1 POST); base ausente recusa
    /// sem sondar (1 GET + 0 POST); fora do OpenRouter recusa sem request.
    #[tokio::test]
    async fn sonda_de_preset_conta_requisicoes_e_classifica_200_400_429() {
        use axum::{
            Json, Router,
            extract::State,
            http::StatusCode,
            routing::{get, post},
        };
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::{Arc, Mutex};

        #[derive(Clone)]
        struct Estado {
            gets: Arc<AtomicUsize>,
            posts: Arc<AtomicUsize>,
            corpos: Arc<Mutex<Vec<serde_json::Value>>>,
        }

        let estado = Estado {
            gets: Arc::new(AtomicUsize::new(0)),
            posts: Arc::new(AtomicUsize::new(0)),
            corpos: Arc::new(Mutex::new(Vec::new())),
        };

        let app = Router::new()
            .route(
                "/api/v1/models",
                get(|State(st): State<Estado>| async move {
                    st.gets.fetch_add(1, Ordering::SeqCst);
                    Json(serde_json::json!({ "data": [ { "id": "z-ai/glm-5.3-flash" } ] }))
                }),
            )
            .route(
                "/api/v1/chat/completions",
                post(
                    |State(st): State<Estado>, Json(body): Json<serde_json::Value>| async move {
                        st.posts.fetch_add(1, Ordering::SeqCst);
                        st.corpos.lock().unwrap().push(body.clone());
                        let modelo = body.get("model").and_then(|m| m.as_str()).unwrap_or_default();
                        let slug = modelo.rsplit("@preset/").next().unwrap_or_default();
                        match slug {
                            "ok" => (
                                StatusCode::OK,
                                Json(serde_json::json!({
                                    "choices": [ { "message": { "role": "assistant", "content": "ok" }, "finish_reason": "stop" } ],
                                    "model": "z-ai/glm-5.3-flash",
                                    "usage": { "prompt_tokens": 1, "completion_tokens": 1 }
                                })),
                            ),
                            "min-tokens" => (
                                StatusCode::BAD_REQUEST,
                                Json(serde_json::json!({ "error": { "message": "max_tokens must be at least 16", "code": 400 } })),
                            ),
                            "limite" => (
                                StatusCode::TOO_MANY_REQUESTS,
                                Json(serde_json::json!({ "error": { "message": "rate limited", "code": 429 } })),
                            ),
                            // Quirk do #1726: erro entregue com HTTP 200.
                            "erro-no-200" => (
                                StatusCode::OK,
                                Json(serde_json::json!({ "error": { "message": format!("{modelo} is not a valid model ID"), "code": 400 }, "user_id": "user_x" })),
                            ),
                            // #1299: roteamento impossivel (404 deterministico).
                            "roteamento-1299" => (
                                StatusCode::NOT_FOUND,
                                Json(serde_json::from_str::<serde_json::Value>(&corpo_roteamento_1299()).unwrap()),
                            ),
                            _ => (
                                StatusCode::BAD_REQUEST,
                                Json(serde_json::json!({ "error": { "message": format!("{modelo} is not a valid model ID"), "code": 400 }, "user_id": "user_x" })),
                            ),
                        }
                    },
                ),
            )
            .with_state(estado.clone());

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let url = format!("http://{addr}");
        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        let servidor = tokio::spawn(async move {
            axum::serve(listener, app)
                .with_graceful_shutdown(async {
                    let _ = rx.await;
                })
                .await
                .unwrap();
        });

        let provider = OpenAiProvider::new("sk-test", None, Some(format!("{url}/api/v1")))
            .with_name("openrouter");

        // Preset puro: 0 GET + 1 POST, validado com o modelo resolvido.
        let g0 = estado.gets.load(Ordering::SeqCst);
        let p0 = estado.posts.load(Ordering::SeqCst);
        let v = provider.validar_modelo("@preset/ok").await.unwrap();
        assert_eq!(
            estado.gets.load(Ordering::SeqCst) - g0,
            0,
            "preset puro nao consulta o catalogo"
        );
        assert_eq!(
            estado.posts.load(Ordering::SeqCst) - p0,
            1,
            "preset puro sonda uma vez"
        );
        assert_eq!(
            v,
            ValidacaoDeModelo::ValidadoPorSonda {
                modelo_resolvido: Some("z-ai/glm-5.3-flash".to_string())
            }
        );
        {
            let corpos = estado.corpos.lock().unwrap();
            let ultimo = corpos.last().expect("um corpo registrado");
            assert_eq!(
                ultimo["model"], "@preset/ok",
                "a string do modelo vai intacta"
            );
            assert_eq!(ultimo["max_tokens"], 1, "a sonda pede 1 token");
            let stream = ultimo.get("stream");
            assert!(
                stream.is_none() || stream == Some(&serde_json::json!(false)),
                "a sonda nao faz streaming"
            );
        }

        // Preset com base listada: 1 GET (catalogo) + 1 POST (sonda).
        let g0 = estado.gets.load(Ordering::SeqCst);
        let p0 = estado.posts.load(Ordering::SeqCst);
        let v = provider
            .validar_modelo("z-ai/glm-5.3-flash@preset/ok")
            .await
            .unwrap();
        assert_eq!(estado.gets.load(Ordering::SeqCst) - g0, 1);
        assert_eq!(estado.posts.load(Ordering::SeqCst) - p0, 1);
        assert!(matches!(v, ValidacaoDeModelo::ValidadoPorSonda { .. }));

        // Base ausente do catalogo: 1 GET + 0 POST -> Ausente, sem sondar.
        let g0 = estado.gets.load(Ordering::SeqCst);
        let p0 = estado.posts.load(Ordering::SeqCst);
        let v = provider
            .validar_modelo("vendor/inexistente@preset/ok")
            .await
            .unwrap();
        assert_eq!(estado.gets.load(Ordering::SeqCst) - g0, 1);
        assert_eq!(
            estado.posts.load(Ordering::SeqCst) - p0,
            0,
            "base ausente nao sonda"
        );
        assert_eq!(v, ValidacaoDeModelo::Ausente);

        // 400 "is not a valid model ID" -> recusa.
        let v = provider.validar_modelo("@preset/nao-existe").await.unwrap();
        assert_eq!(v, ValidacaoDeModelo::Ausente);

        // 429 -> propaga (o handler mantem o estado).
        assert!(provider.validar_modelo("@preset/limite").await.is_err());

        // 400 citando max_tokens -> validado, sem nome resolvido.
        let v = provider.validar_modelo("@preset/min-tokens").await.unwrap();
        assert_eq!(
            v,
            ValidacaoDeModelo::ValidadoPorSonda {
                modelo_resolvido: None
            }
        );

        // Preset inexistente cujo nome contem "max_tokens" (o OpenRouter ecoa
        // o nome no erro): continua recusa, nao "teto baixo".
        let v = provider
            .validar_modelo("@preset/max_tokens-fantasma")
            .await
            .unwrap();
        assert_eq!(v, ValidacaoDeModelo::Ausente);

        // Erro entregue com HTTP 200 (#1726): classificado pelo codigo do corpo.
        let v = provider
            .validar_modelo("@preset/erro-no-200")
            .await
            .unwrap();
        assert_eq!(v, ValidacaoDeModelo::Ausente);

        // 404 de roteamento (#1299): nao e "preset ausente", e erro de config
        // -> propaga, estado mantido.
        assert!(
            provider
                .validar_modelo("@preset/roteamento-1299")
                .await
                .is_err()
        );

        // Provider que NAO e OpenRouter: preset recusado sem request nenhuma.
        let g0 = estado.gets.load(Ordering::SeqCst);
        let p0 = estado.posts.load(Ordering::SeqCst);
        let nativo = OpenAiProvider::new("sk-test", None, Some(format!("{url}/api/v1")));
        let v = nativo.validar_modelo("@preset/ok").await.unwrap();
        assert_eq!(v, ValidacaoDeModelo::Ausente);
        assert_eq!(estado.gets.load(Ordering::SeqCst) - g0, 0);
        assert_eq!(estado.posts.load(Ordering::SeqCst) - p0, 0);

        let _ = tx.send(());
        let _ = servidor.await;
    }

    /// #1764: a sonda de variante de roteamento conta requisicoes com um
    /// servidor falso. Variante valida (`:floor`) sobre base listada: 1 GET
    /// (catalogo) + 1 POST (sonda), string intacta e `max_tokens` 1. Base
    /// ausente: 1 GET + 0 POST. Sufixo fora da lista: 0 POST (so o catalogo).
    /// Id de catalogo com `:` (`:free` listado): pelo catalogo, 0 POST. Fora do
    /// OpenRouter: `SemListagem` sem request.
    #[tokio::test]
    async fn sonda_de_variante_conta_requisicoes_e_respeita_o_catalogo() {
        use axum::{
            Json, Router,
            extract::State,
            http::StatusCode,
            routing::{get, post},
        };
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::{Arc, Mutex};

        #[derive(Clone)]
        struct Estado {
            gets: Arc<AtomicUsize>,
            posts: Arc<AtomicUsize>,
            corpos: Arc<Mutex<Vec<serde_json::Value>>>,
        }

        let estado = Estado {
            gets: Arc::new(AtomicUsize::new(0)),
            posts: Arc::new(AtomicUsize::new(0)),
            corpos: Arc::new(Mutex::new(Vec::new())),
        };

        let app = Router::new()
            .route(
                "/api/v1/models",
                get(|State(st): State<Estado>| async move {
                    st.gets.fetch_add(1, Ordering::SeqCst);
                    Json(serde_json::json!({ "data": [
                        { "id": "z-ai/glm-5.3-flash" },
                        { "id": "meta-llama/x:free" }
                    ] }))
                }),
            )
            .route(
                "/api/v1/chat/completions",
                post(
                    |State(st): State<Estado>, Json(body): Json<serde_json::Value>| async move {
                        st.posts.fetch_add(1, Ordering::SeqCst);
                        st.corpos.lock().unwrap().push(body.clone());
                        let modelo =
                            body.get("model").and_then(|m| m.as_str()).unwrap_or_default();
                        // So a variante sobre a base listada e aceita; o OpenRouter
                        // informa o modelo resolvido (a base, sem o sufixo).
                        if modelo == "z-ai/glm-5.3-flash:floor" {
                            (
                                StatusCode::OK,
                                Json(serde_json::json!({
                                    "choices": [ { "message": { "role": "assistant", "content": "ok" }, "finish_reason": "stop" } ],
                                    "model": "z-ai/glm-5.3-flash",
                                    "usage": { "prompt_tokens": 1, "completion_tokens": 1 }
                                })),
                            )
                        } else {
                            (
                                StatusCode::BAD_REQUEST,
                                Json(serde_json::json!({ "error": { "message": format!("{modelo} is not a valid model ID"), "code": 400 }, "user_id": "user_x" })),
                            )
                        }
                    },
                ),
            )
            .with_state(estado.clone());

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let url = format!("http://{addr}");
        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        let servidor = tokio::spawn(async move {
            axum::serve(listener, app)
                .with_graceful_shutdown(async {
                    let _ = rx.await;
                })
                .await
                .unwrap();
        });

        let provider = OpenAiProvider::new("sk-test", None, Some(format!("{url}/api/v1")))
            .with_name("openrouter");

        // Variante valida sobre base listada: 1 GET + 1 POST, string intacta.
        let g0 = estado.gets.load(Ordering::SeqCst);
        let p0 = estado.posts.load(Ordering::SeqCst);
        let v = provider
            .validar_modelo("z-ai/glm-5.3-flash:floor")
            .await
            .unwrap();
        assert_eq!(
            estado.gets.load(Ordering::SeqCst) - g0,
            1,
            "1 GET do catalogo"
        );
        assert_eq!(
            estado.posts.load(Ordering::SeqCst) - p0,
            1,
            "1 POST da sonda"
        );
        assert_eq!(
            v,
            ValidacaoDeModelo::ValidadoPorSonda {
                modelo_resolvido: Some("z-ai/glm-5.3-flash".to_string())
            }
        );
        {
            let corpos = estado.corpos.lock().unwrap();
            let ultimo = corpos.last().expect("um corpo registrado");
            assert_eq!(
                ultimo["model"], "z-ai/glm-5.3-flash:floor",
                "a string da variante vai intacta"
            );
            assert_eq!(ultimo["max_tokens"], 1, "a sonda pede 1 token");
        }

        // Base ausente do catalogo: 1 GET + 0 POST -> Ausente, sem sondar.
        let g0 = estado.gets.load(Ordering::SeqCst);
        let p0 = estado.posts.load(Ordering::SeqCst);
        let v = provider
            .validar_modelo("vendor-inexistente/x:nitro")
            .await
            .unwrap();
        assert_eq!(estado.gets.load(Ordering::SeqCst) - g0, 1);
        assert_eq!(
            estado.posts.load(Ordering::SeqCst) - p0,
            0,
            "base ausente nao sonda"
        );
        assert_eq!(v, ValidacaoDeModelo::Ausente);

        // Sufixo fora da lista fechada: 0 POST (nao e variante, so o catalogo).
        let p0 = estado.posts.load(Ordering::SeqCst);
        let v = provider
            .validar_modelo("z-ai/glm-5.3-flash:bogus")
            .await
            .unwrap();
        assert_eq!(
            estado.posts.load(Ordering::SeqCst) - p0,
            0,
            "sufixo desconhecido nao sonda"
        );
        assert_eq!(v, ValidacaoDeModelo::Ausente);

        // Id de catalogo com `:` (`:free` listado): validado pelo catalogo, 0 POST.
        let p0 = estado.posts.load(Ordering::SeqCst);
        let v = provider.validar_modelo("meta-llama/x:free").await.unwrap();
        assert_eq!(
            estado.posts.load(Ordering::SeqCst) - p0,
            0,
            ":free vem do catalogo, sem sonda"
        );
        assert_eq!(v, ValidacaoDeModelo::ListadoForaDaCurada);

        // Provider que NAO e OpenRouter: `:floor` nao e recusado nem sondado.
        let g0 = estado.gets.load(Ordering::SeqCst);
        let p0 = estado.posts.load(Ordering::SeqCst);
        let nativo = OpenAiProvider::new("sk-test", None, Some(format!("{url}/api/v1")));
        let v = nativo
            .validar_modelo("z-ai/glm-5.3-flash:floor")
            .await
            .unwrap();
        assert_eq!(v, ValidacaoDeModelo::SemListagem);
        assert_eq!(estado.gets.load(Ordering::SeqCst) - g0, 0);
        assert_eq!(estado.posts.load(Ordering::SeqCst) - p0, 0);

        let _ = tx.send(());
        let _ = servidor.await;
    }

    /// #1779: um 3xx sai com o `Location` citado e **nenhum segundo request**.
    ///
    /// O contador do servidor falso e a prova da regra 14: cada caminho emite
    /// exatamente UMA requisicao, recebe o redirect e para — seguir o
    /// `Location` contornaria o pinning de IP do guard de SSRF. O corpo de um
    /// 3xx e vazio, entao o ramo escrito para 4xx/5xx (`body=`) nao pode mais
    /// ser o que responde: a asserção de que `body=` NAO aparece e o que trava
    /// a regressao.
    #[tokio::test]
    async fn redirect_do_provider_cita_o_location_e_nao_emite_segundo_request() {
        use axum::{
            Router,
            extract::State,
            http::{StatusCode, header},
            routing::{get, post},
        };
        use std::sync::Arc;
        use std::sync::atomic::{AtomicUsize, Ordering};

        /// `Location` com cara de real: o OpenRouter poe o `user_id` da conta
        /// na query, e o header vem do servidor remoto — e dado influenciavel.
        const LOCATION: &str =
            "https://host-novo.test/v1/chat/completions?user_id=user_x&token=segredo";
        /// Como ele sai no diagnostico: a credencial da query redigida (#1792).
        const LOCATION_CITADO: &str =
            "https://host-novo.test/v1/chat/completions?user_id=user_x&token=[REDACTED]";

        #[derive(Clone)]
        struct Estado {
            requests: Arc<AtomicUsize>,
        }

        let estado = Estado {
            requests: Arc::new(AtomicUsize::new(0)),
        };

        fn redireciona(
            st: &Estado,
            status: StatusCode,
        ) -> (
            StatusCode,
            [(header::HeaderName, &'static str); 1],
            &'static str,
        ) {
            st.requests.fetch_add(1, Ordering::SeqCst);
            // Corpo vazio, como todo 3xx de verdade.
            (status, [(header::LOCATION, LOCATION)], "")
        }

        let app = Router::new()
            .route(
                "/r308/v1/chat/completions",
                post(|State(st): State<Estado>| async move {
                    redireciona(&st, StatusCode::PERMANENT_REDIRECT)
                }),
            )
            .route(
                "/r301/v1/chat/completions",
                post(|State(st): State<Estado>| async move {
                    redireciona(&st, StatusCode::MOVED_PERMANENTLY)
                }),
            )
            .route(
                "/r307/v1/chat/completions",
                post(|State(st): State<Estado>| async move {
                    redireciona(&st, StatusCode::TEMPORARY_REDIRECT)
                }),
            )
            .route(
                "/r302/models",
                get(|State(st): State<Estado>| async move { redireciona(&st, StatusCode::FOUND) }),
            )
            .with_state(estado.clone());

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let url = format!("http://{addr}");
        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        let servidor = tokio::spawn(async move {
            axum::serve(listener, app)
                .with_graceful_shutdown(async {
                    let _ = rx.await;
                })
                .await
                .unwrap();
        });

        let request = LlmRequest {
            model: "z-ai/glm-5.3-flash".to_string(),
            messages: vec![ChatMessage {
                role: ChatRole::User,
                content: MessagePart::Text("oi".to_string()),
            }],
            system: None,
            max_tokens: Some(16),
            temperature: None,
            tools: vec![],
        };

        let confere = |msg: &str, codigo: u16| {
            assert!(msg.contains(&format!("status={codigo}")), "{msg}");
            assert!(
                msg.contains(LOCATION_CITADO),
                "o Location tem de ser citado: {msg}"
            );
            assert!(
                !msg.contains("segredo"),
                "a credencial da query vazou: {msg}"
            );
            assert!(
                msg.contains("redirects desligados por seguranca"),
                "a politica tem de aparecer: {msg}"
            );
            assert!(
                msg.contains("corrija a base_url do provider"),
                "a recuperacao tem de aparecer: {msg}"
            );
            // O ramo de 4xx/5xx (corpo vazio) nao responde mais por 3xx.
            assert!(!msg.contains("body="), "{msg}");
            assert_eq!(
                crate::providers::status_http_do_erro(&Error::Agent(msg.to_string())),
                Some(codigo),
                "o contrato `status=` continua legivel: {msg}"
            );
        };

        // 308 no caminho batch: 1 request, nada depois.
        let n0 = estado.requests.load(Ordering::SeqCst);
        let provider = OpenAiProvider::new("sk-test", None, Some(format!("{url}/r308")));
        let erro = provider
            .complete(&request)
            .await
            .expect_err("308 tem de virar erro, nao redirect seguido");
        confere(&erro.to_string(), 308);
        assert_eq!(
            estado.requests.load(Ordering::SeqCst) - n0,
            1,
            "o redirect nao pode ter sido seguido"
        );

        // 301 no caminho de streaming.
        let n0 = estado.requests.load(Ordering::SeqCst);
        let provider = OpenAiProvider::new("sk-test", None, Some(format!("{url}/r301")));
        let erro = provider
            .stream_complete(&request)
            .await
            .err()
            .expect("301 tem de virar erro no braco de streaming");
        confere(&erro.to_string(), 301);
        assert_eq!(estado.requests.load(Ordering::SeqCst) - n0, 1);

        // 307 (o redirect que preserva o metodo, e por isso o mais tentador).
        let n0 = estado.requests.load(Ordering::SeqCst);
        let provider = OpenAiProvider::new("sk-test", None, Some(format!("{url}/r307")));
        let erro = provider
            .complete(&request)
            .await
            .expect_err("307 tem de virar erro");
        confere(&erro.to_string(), 307);
        assert_eq!(estado.requests.load(Ordering::SeqCst) - n0, 1);

        // 302 na listagem de catalogo: o mesmo diagnostico, nao `body=` vazio.
        let n0 = estado.requests.load(Ordering::SeqCst);
        let provider = OpenAiProvider::new("sk-test", None, Some(format!("{url}/r302")))
            .with_name("openrouter");
        let erro = provider
            .available_models()
            .await
            .expect_err("302 no catalogo tem de virar erro");
        let msg = erro.to_string();
        assert!(msg.contains("failed to list models: status=302"), "{msg}");
        assert!(msg.contains(LOCATION_CITADO), "{msg}");
        assert!(!msg.contains("segredo"), "{msg}");
        assert!(!msg.contains("body="), "{msg}");
        assert_eq!(estado.requests.load(Ordering::SeqCst) - n0, 1);

        let _ = tx.send(());
        let _ = servidor.await;
    }

    /// #1708: o par ToolUse/ToolResult do historico vira `tool_calls` no
    /// assistant e `role=tool` com `tool_call_id`, o formato do provedor.
    #[test]
    fn historico_estruturado_vira_tool_calls_e_role_tool() {
        let provider = OpenAiProvider::new(
            "sk-test",
            Some("modelo".to_string()),
            Some("https://exemplo.invalid".to_string()),
        );
        let request = LlmRequest {
            model: "modelo".to_string(),
            messages: vec![
                ChatMessage {
                    role: ChatRole::User,
                    content: MessagePart::Text("crie pagina.html".to_string()),
                },
                ChatMessage {
                    role: ChatRole::Assistant,
                    content: MessagePart::Parts(vec![ContentBlock::ToolUse {
                        id: "call-1".to_string(),
                        name: "file_write".to_string(),
                        input: serde_json::json!({ "path": "pagina.html" }),
                    }]),
                },
                ChatMessage {
                    role: ChatRole::User,
                    content: MessagePart::Parts(vec![ContentBlock::ToolResult {
                        tool_use_id: "call-1".to_string(),
                        content: "escreveu 713 bytes".to_string(),
                    }]),
                },
                ChatMessage {
                    role: ChatRole::Assistant,
                    content: MessagePart::Text("Criei.".to_string()),
                },
            ],
            system: None,
            max_tokens: None,
            temperature: None,
            tools: vec![],
        };
        let out = provider.build_request(&request);
        assert_eq!(out.messages.len(), 4);
        let assist = &out.messages[1];
        assert_eq!(assist.role, "assistant");
        let calls = assist.tool_calls.as_ref().expect("tool_calls");
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].id, "call-1");
        assert!(calls[0].function.arguments.contains("pagina.html"));
        let tool = &out.messages[2];
        assert_eq!(tool.role, "tool");
        assert_eq!(tool.tool_call_id.as_deref(), Some("call-1"));
        assert_eq!(tool.content.as_deref(), Some("escreveu 713 bytes"));
    }
}
