//! GAR-583 — MCP server exposing `garra ask` as a stdio tool.
//!
//! Implements the `Model Context Protocol` (MCP) `ServerHandler` trait
//! from `rmcp 3.x` and exposes `garra_ask` — LLM-only — which calls
//! [`crate::ask::ask_oneshot`] **in-process** (no subprocess spawn, no
//! shell). Designed for Claude Desktop, Claude Code, and any MCP host
//! that speaks stdio JSON-RPC.
//!
//! Scope (locked-in MVP, user-approved 2026-05-11):
//!   - Stdio transport only. No HTTP / Streamable HTTP in this PR.
//!   - Tool: `garra_ask` (LLM-only). Optionally `garra_agent` — the
//!     full-agent sibling from [`crate::mcp_agent`] — advertised and
//!     dispatched ONLY when the operator starts the process with
//!     `GARRAIA_MCP_ENABLE_TOOLS` (see `ServerPolicy`). This file stays
//!     a pure dispatcher: it never registers runtime tools, never
//!     spawns subprocesses and never writes to stdout outside of
//!     `rmcp`'s JSON-RPC channel; the agent machinery (tool
//!     constructors, shell execution) lives entirely in
//!     `mcp_agent.rs`, which the audit tests below do NOT scan.
//!   - Default `z-ai/glm-5.3-flash` (issue #1180); `openrouter/auto` and
//!     `openrouter/free` only opt-in.
//!   - Response = full `garra.ask.v1` / `garra.agent.v1` envelope as
//!     MCP text content.
//!   - Two audit tests enforce the invariants at compile time by
//!     scanning the production code of this very file.

use garraia_gateway::agente_mcp::NivelDeAcesso;
use std::sync::Arc;

use anyhow::Result;
use garraia_config::AppConfig;
use rmcp::ErrorData as McpError;
use rmcp::model::{
    CacheScope, CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock,
    ListToolsResult, PaginatedRequestParams, ProtocolVersion, ServerCapabilities, ServerConfig,
    Tool,
};
use rmcp::service::RequestContext;
use rmcp::{RoleServer, ServerHandler, ServiceExt};
use serde::Deserialize;
use serde_json::{Map as JsonMap, Value as JsonValue, json};

use crate::ask::{self, AskOptions};
// #1612: os limites e a faixa de timeout moram em `garraia-ask`, para a ponte
// MCP HTTP do gateway aceitar exatamente o mesmo pedido.
use garraia_ask::{
    ARG_MESSAGE_MAX_BYTES, ARG_SYSTEM_PROMPT_MAX_BYTES, ARG_TIMEOUT_SECS_DEFAULT,
    ARG_TIMEOUT_SECS_MAX, ARG_TIMEOUT_SECS_MIN,
};

/// GAR-587 — Default provider applied when the MCP caller omits `provider`.
/// Matches the JSON-Schema `default` advertised by `garra_ask_tool`; the
/// schema's `default` is advisory, so MCP hosts do not synthesize it before
/// dispatching `tools/call`. The handler applies it explicitly to honor the
/// advertised contract.
const PROVIDER_DEFAULT: &str = crate::defaults::DEFAULT_CLOUD_PROVIDER;

/// GAR-587 / issue #1180 — Default model applied when the MCP caller omits
/// `model`. Now the project-wide default from [`crate::defaults`].
///
/// **The cost guardrail is intentional, not incidental.** This constant was
/// `openrouter/free` for one reason: an MCP host can call `garra_ask` in a
/// loop, unattended, and the default had to be a model that cannot run up a
/// bill. `z-ai/glm-5.3-flash` is chosen to keep exactly that property — a
/// flash-tier model cheap enough to be the unattended default — while being
/// good enough for real work, which `openrouter/free` was not. Whoever
/// changes this line is changing a spend guardrail: anything pricier stays
/// an explicit caller choice, and `openrouter/auto` in particular remains
/// opt-in. Operators who need a hard ceiling still have
/// `GARRAIA_MCP_MODEL_ALLOWLIST`.
const MODEL_DEFAULT: &str = crate::defaults::DEFAULT_CLOUD_MODEL;

/// Providers accepted at runtime. Mirrors the `enum` advertised in the
/// `garra_ask` JSON schema — which MCP hosts treat as advisory, so it must
/// be enforced here. Provider aliases defined in the user's `config.yml`
/// `llm:` section are additionally accepted (see `validate_policy`).
pub(crate) const PROVIDER_ENUM: [&str; 5] = garraia_ask::PROVEDORES_ASK;

/// Runtime limits for the MCP tools, resolved once at server startup.
///
/// All knobs are opt-in via env vars; when absent, behavior is unchanged
/// (any model accepted, caller timeout honored up to the schema max,
/// `garra_agent` not advertised). This is the operator-side "policy"
/// hook for pairing GarraIA with other agents (e.g. Hermes) without
/// handing them an unbounded spend button.
#[derive(Debug, Clone, Default)]
pub(crate) struct ServerPolicy {
    /// From `GARRAIA_MCP_MODEL_ALLOWLIST` (comma-separated). Empty = any
    /// model. When set, a caller-supplied (or defaulted) model outside the
    /// list is rejected with `invalid_params` — the operator's way to keep
    /// e.g. `openrouter/auto` unreachable from MCP callers.
    model_allowlist: Vec<String>,
    /// From `GARRAIA_MCP_MAX_TIMEOUT_SECS`, clamped to the schema max.
    /// `None` = schema max (600 for `garra_ask`, 1800 for `garra_agent`)
    /// applies.
    max_timeout_secs: Option<u64>,
    /// Same raw env value, clamped to the AGENT schema range [5, 1800]
    /// (wall clock covers the whole tool loop, so it needs headroom over
    /// the ask cap). Stored separately because the ask clamp above would
    /// truncate values like 9999 to 600 before the agent could clamp to
    /// its own max.
    agent_max_timeout_secs: Option<u64>,
    /// From `GARRAIA_MCP_ENABLE_TOOLS` (truthy: 1/true/yes, case-
    /// insensitive). `false` (the default) = the surface is byte-identical
    /// to the pre-`garra_agent` server: only `garra_ask` is advertised and
    /// any `garra_agent` call comes back as "unknown tool".
    tools_enabled: bool,
    /// From `GARRAIA_MCP_ACCESS_LEVEL` (`consultation` | `read_only` |
    /// `restricted_execution`). `None` = variable absent: the legacy
    /// `GARRAIA_MCP_ENABLE_TOOLS` switch decides. When present it wins, and an
    /// unknown value means `consultation` (fail closed).
    access_level: Option<NivelDeAcesso>,
}

/// Truthy set for `GARRAIA_MCP_ENABLE_TOOLS` — anything outside it (and
/// outside the falsy set) keeps the flag off; the operator opts in
/// explicitly.
fn parse_enable_tools(raw: &str) -> bool {
    matches!(
        raw.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes"
    )
}

impl ServerPolicy {
    /// Pure constructor so tests never mutate process env (module
    /// invariant: zero env-mutation in these tests).
    pub(crate) fn from_values(
        allowlist: Option<&str>,
        max_timeout: Option<&str>,
        enable_tools: Option<&str>,
    ) -> Self {
        let model_allowlist = allowlist
            .map(|raw| {
                raw.split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(String::from)
                    .collect()
            })
            .unwrap_or_default();
        let raw_timeout = max_timeout.and_then(|raw| raw.trim().parse::<u64>().ok());
        let max_timeout_secs =
            raw_timeout.map(|v| v.clamp(ARG_TIMEOUT_SECS_MIN, ARG_TIMEOUT_SECS_MAX));
        // The same raw value caps the agent tool, clamped to the agent
        // schema range [5, 1800].
        let agent_max_timeout_secs = raw_timeout.map(|v| {
            v.clamp(
                crate::mcp_agent::AGENT_TIMEOUT_SECS_MIN,
                crate::mcp_agent::AGENT_TIMEOUT_SECS_MAX,
            )
        });
        let tools_enabled = enable_tools.is_some_and(parse_enable_tools);
        Self {
            model_allowlist,
            max_timeout_secs,
            agent_max_timeout_secs,
            tools_enabled,
            access_level: None,
        }
    }

    /// Applies `GARRAIA_MCP_ACCESS_LEVEL`. Pure, like [`Self::from_values`].
    pub(crate) fn with_access_level(mut self, raw: Option<&str>) -> Self {
        self.access_level = raw.map(|r| {
            NivelDeAcesso::parse(r).unwrap_or_else(|| {
                tracing::warn!(
                    value = r,
                    "GARRAIA_MCP_ACCESS_LEVEL not recognised; using `consultation`"
                );
                NivelDeAcesso::Consulta
            })
        });
        self
    }

    /// The level an agent run gets. Without `GARRAIA_MCP_ACCESS_LEVEL` the
    /// legacy switch keeps its meaning: the full `garra_agent`.
    pub(crate) fn agent_level(&self) -> NivelDeAcesso {
        match self.access_level {
            Some(level) => level,
            None if self.tools_enabled => NivelDeAcesso::ExecucaoRestrita,
            None => NivelDeAcesso::Consulta,
        }
    }

    /// `true` when the operator named a level: the stricter root rules apply.
    pub(crate) fn level_is_explicit(&self) -> bool {
        self.access_level.is_some()
    }

    pub(crate) fn from_env() -> Self {
        Self::from_values(
            std::env::var("GARRAIA_MCP_MODEL_ALLOWLIST").ok().as_deref(),
            std::env::var("GARRAIA_MCP_MAX_TIMEOUT_SECS")
                .ok()
                .as_deref(),
            std::env::var("GARRAIA_MCP_ENABLE_TOOLS").ok().as_deref(),
        )
        .with_access_level(std::env::var("GARRAIA_MCP_ACCESS_LEVEL").ok().as_deref())
    }

    /// Whether `garra_agent` is part of the advertised surface. Off by
    /// default — the full-agent tool exists only behind the operator
    /// opt-in env.
    pub(crate) fn tools_enabled(&self) -> bool {
        self.agent_level() != NivelDeAcesso::Consulta
    }

    /// Effective timeout when the caller omits `timeout_secs`: the schema
    /// default, never above the operator cap.
    pub(crate) fn default_timeout_secs(&self) -> u64 {
        self.max_timeout_secs
            .map_or(ARG_TIMEOUT_SECS_DEFAULT, |cap| {
                cap.min(ARG_TIMEOUT_SECS_DEFAULT)
            })
    }

    /// Same contract for `garra_agent`: schema default (300) floored by
    /// the operator cap when one is set.
    pub(crate) fn agent_default_timeout_secs(&self) -> u64 {
        self.agent_max_timeout_secs()
            .map_or(crate::mcp_agent::AGENT_TIMEOUT_SECS_DEFAULT, |cap| {
                cap.min(crate::mcp_agent::AGENT_TIMEOUT_SECS_DEFAULT)
            })
    }

    /// The operator cap as it applies to `garra_agent` (schema max 1800);
    /// `None` = no env cap, agent schema max applies.
    fn agent_max_timeout_secs(&self) -> Option<u64> {
        self.agent_max_timeout_secs
    }
}

/// Enforce the runtime policy over the already-bounds-checked args.
/// `config` supplies the accepted provider set: the schema enum plus any
/// alias the operator defined under `llm:` in config.yml.
pub(crate) fn validate_policy(
    config: &AppConfig,
    policy: &ServerPolicy,
    provider: &str,
    model: &str,
    timeout_secs: u64,
) -> Result<(), String> {
    validate_policy_with_cap(
        config,
        policy,
        provider,
        model,
        timeout_secs,
        policy.max_timeout_secs,
    )
}

/// Same contract for `garra_agent`: identical checks, but the operator
/// cap clamps to the agent schema range [5, 1800] instead of the ask
/// range [1, 600]. The model allowlist applies unchanged — one env var,
/// both tools.
pub(crate) fn validate_agent_policy(
    config: &AppConfig,
    policy: &ServerPolicy,
    provider: &str,
    model: &str,
    timeout_secs: u64,
) -> Result<(), String> {
    validate_policy_with_cap(
        config,
        policy,
        provider,
        model,
        timeout_secs,
        policy.agent_max_timeout_secs(),
    )
}

/// Shared body of [`validate_policy`]/[`validate_agent_policy`]; the
/// only difference is which timeout cap the caller passes.
fn validate_policy_with_cap(
    config: &AppConfig,
    policy: &ServerPolicy,
    provider: &str,
    model: &str,
    timeout_secs: u64,
    cap: Option<u64>,
) -> Result<(), String> {
    // Dev/CI only: mirrors the feature-gated "echo" entry the schema enum
    // gains under `dev-echo-provider` (PR #859) — never in default builds.
    #[cfg(feature = "dev-echo-provider")]
    let feature_gated_ok = provider == "echo";
    #[cfg(not(feature = "dev-echo-provider"))]
    let feature_gated_ok = false;
    if !PROVIDER_ENUM.contains(&provider) && !feature_gated_ok && !config.llm.contains_key(provider)
    {
        return Err(format!(
            "provider '{provider}' not accepted (schema enum {PROVIDER_ENUM:?} or an alias \
             configured under llm: in config.yml)"
        ));
    }
    if !policy.model_allowlist.is_empty() && !policy.model_allowlist.iter().any(|m| m == model) {
        // #1180: the default is applied BEFORE this check (fail-closed, on
        // purpose), so an operator who pinned the retired default —
        // `GARRAIA_MCP_MODEL_ALLOWLIST=openrouter/free`, as the Hermes docs
        // used to say — sees every model-less call land here. When the
        // rejected model is the server default, say so and name the fix;
        // an explicit caller choice gets the plain message.
        let hint = if model == MODEL_DEFAULT {
            format!(
                " — this is the server default (issue #1180): add {MODEL_DEFAULT} to \
                 GARRAIA_MCP_MODEL_ALLOWLIST or pass an allowed model explicitly"
            )
        } else {
            String::new()
        };
        return Err(format!(
            "model '{model}' blocked by GARRAIA_MCP_MODEL_ALLOWLIST{hint}"
        ));
    }
    if let Some(cap) = cap
        && timeout_secs > cap
    {
        return Err(format!(
            "timeout_secs {timeout_secs} exceeds operator cap GARRAIA_MCP_MAX_TIMEOUT_SECS={cap}"
        ));
    }
    Ok(())
}

/// GAR-583 — Argument shape for the `garra_ask` MCP tool.
///
/// Deserialized from `CallToolRequestParam.arguments`. `deny_unknown_fields`
/// matches the `additionalProperties: false` constraint in the tool
/// descriptor's JSON schema.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct GarraAskArgs {
    pub message: String,
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub timeout_secs: Option<u64>,
    #[serde(default)]
    pub system_prompt: Option<String>,
}

/// GAR-587 — Apply MCP schema defaults to `(provider, model)` when the
/// caller omitted them. JSON-Schema `default` is advisory; MCP hosts do
/// **not** synthesize missing values, so the handler applies them
/// explicitly to honor the contract advertised by [`garra_ask_tool`].
///
/// Pure function — no I/O, no allocation when both fields are `Some`.
/// `openrouter/auto` (and `openrouter/free`) are **only** reachable when the
/// caller passes them explicitly; an absent `model` never resolves to either
/// — it resolves to [`MODEL_DEFAULT`].
pub(crate) fn resolve_overrides(
    provider: Option<String>,
    model: Option<String>,
) -> (String, String) {
    (
        provider.unwrap_or_else(|| PROVIDER_DEFAULT.to_string()),
        model.unwrap_or_else(|| MODEL_DEFAULT.to_string()),
    )
}

/// GAR-583 — Validate `GarraAskArgs` bounds. Returns the same error
/// shape that the MCP host will see in `CallToolResult` on rejection.
pub(crate) fn validate_args(args: &GarraAskArgs) -> Result<(), String> {
    garraia_ask::validar_argumentos(
        &args.message,
        args.timeout_secs,
        args.system_prompt.as_deref(),
    )
}

/// GAR-583 — Build the `garra_ask` tool descriptor (advertised in
/// response to `tools/list`).
///
/// Schema mirrors the documented contract: `message` required, defaults
/// for `provider`/`model`/`timeout_secs`, `additionalProperties: false`,
/// bounds for `timeout_secs` and string lengths.
pub(crate) fn garra_ask_tool() -> Tool {
    let schema_value = json!({
        "type": "object",
        "properties": {
            "message": {
                "type": "string",
                "description": "The question or instruction to send to GarraIA. Max 64 KiB.",
                "minLength": 1,
                "maxLength": ARG_MESSAGE_MAX_BYTES
            },
            "provider": {
                "type": "string",
                "enum": ["ollama", "anthropic", "openai", "openrouter", "openai-codex"],
                "default": PROVIDER_DEFAULT,
                "description": format!("LLM provider. Default '{PROVIDER_DEFAULT}'.")
            },
            "model": {
                "type": "string",
                "default": MODEL_DEFAULT,
                "description": format!("Model name. Default '{MODEL_DEFAULT}' (cheap flash-tier model, suitable for most tasks — the default is a spend guardrail). Pass a pricier model such as 'openrouter/auto' explicitly for complex tasks — never automatic.")
            },
            "timeout_secs": {
                "type": "integer",
                "default": ARG_TIMEOUT_SECS_DEFAULT,
                "minimum": ARG_TIMEOUT_SECS_MIN,
                "maximum": ARG_TIMEOUT_SECS_MAX,
                "description": "LLM call timeout in seconds. Range [1, 600]. Default 60."
            },
            "system_prompt": {
                "type": "string",
                "maxLength": ARG_SYSTEM_PROMPT_MAX_BYTES,
                "description": "Optional system prompt override. If omitted, a minimal default is used."
            }
        },
        "required": ["message"],
        "additionalProperties": false
    });
    // Dev/CI only: com a feature `dev-echo-provider`, o enum ganha "echo" —
    // provider keyless que permite testar o garra_ask fim-a-fim sem chave.
    // Nunca aparece em builds de produção (feature default OFF).
    #[cfg(feature = "dev-echo-provider")]
    let schema_value = {
        let mut v = schema_value;
        if let Some(e) = v
            .pointer_mut("/properties/provider/enum")
            .and_then(|e| e.as_array_mut())
        {
            e.push(json!("echo"));
        }
        v
    };
    // serde_json::Value::Object guaranteed by the literal above.
    let schema_map: JsonMap<String, JsonValue> = match schema_value {
        JsonValue::Object(map) => map,
        _ => unreachable!("schema literal is an object"),
    };
    Tool::new(
        "garra_ask",
        "Ask the GarraIA assistant a single question. Non-interactive, LLM-only — no shell, file, or git access. Returns a `garra.ask.v1` JSON envelope as text content.",
        Arc::new(schema_map),
    )
}

/// The advertised tool surface, resolved from the policy: always
/// `garra_ask`; `garra_agent` joins it only behind the operator opt-in
/// (`GARRAIA_MCP_ENABLE_TOOLS`). Pure — mirrors what `tools/list`
/// returns so tests can pin the surface without spinning the server.
pub(crate) fn advertised_tools(policy: &ServerPolicy) -> Vec<Tool> {
    crate::mcp_atestado::advertised_tools_com(
        policy,
        garraia_gateway::agente_mcp::chave_de_delegacao().is_some(),
    )
}

/// GAR-583 — handler held by the running MCP server. Wraps the shared
/// `AppConfig` so each `garra_ask` invocation can resolve the provider
/// + model through the same pipeline used by the CLI.
#[derive(Clone)]
pub(crate) struct GarraToolHandler {
    config: Arc<AppConfig>,
    policy: ServerPolicy,
}

impl GarraToolHandler {
    pub(crate) fn with_policy(config: Arc<AppConfig>, policy: ServerPolicy) -> Self {
        Self { config, policy }
    }

    /// `tools/call garra_agent` (flag on) — delegate to
    /// [`crate::mcp_agent::handle_agent_call`] and pack the
    /// `garra.agent.v1` envelope exactly like the `garra_ask` arm packs
    /// `garra.ask.v1` (full envelope as text content, `is_ok` picking
    /// success vs error result).
    async fn call_agent_tool(
        &self,
        request: CallToolRequestParams,
    ) -> Result<CallToolResponse, McpError> {
        // Concessao desta chamada (`_meta`): precede a do ambiente, uso unico.
        let concessao_da_chamada = request
            .meta
            .as_ref()
            .and_then(|m| m.0.0.get(garraia_agents::delegacao::META_DA_CONCESSAO))
            .and_then(|v| v.as_str())
            .map(str::to_string);
        let raw = request.arguments.unwrap_or_default();
        let args: crate::mcp_agent::GarraAgentArgs = serde_json::from_value(JsonValue::Object(raw))
            .map_err(|e| McpError::invalid_params(format!("invalid arguments: {e}"), None))?;
        if let Err(e) = crate::mcp_agent::validate_agent_args(&args) {
            return Err(McpError::invalid_params(e, None));
        }
        match crate::mcp_agent::handle_agent_call(
            &self.config,
            &self.policy,
            args,
            concessao_da_chamada,
        )
        .await
        {
            Ok((envelope, is_ok)) => {
                let text = serde_json::to_string(&envelope).unwrap_or_else(|_| {
                    String::from(
                        "{\"schema\":\"garra.agent.v1\",\"ok\":false,\"error\":{\"kind\":\"io\",\"message\":\"json serialization failed\"}}",
                    )
                });
                let content = vec![ContentBlock::text(text)];
                if is_ok {
                    Ok(CallToolResult::success(content).into())
                } else {
                    Ok(CallToolResult::error(content).into())
                }
            }
            Err(e) => Err(McpError::invalid_params(e, None)),
        }
    }
}

impl ServerHandler for GarraToolHandler {
    /// GAR-585 — advertise the `tools` capability in the `initialize`
    /// handshake. Without this override, rmcp's default `get_info`
    /// returns `ServerInfo::default()` whose `capabilities` field is
    /// empty (`{}`); MCP hosts (Claude Code's `/mcp` panel, Claude
    /// Desktop) read that as "no tools" and never call `tools/list`,
    /// leaving `garra_ask` invisible to the model even though the
    /// `list_tools` handler below is wired correctly.
    ///
    /// Mirrors the canonical example in `rmcp`'s own
    /// `tests/common/calculator.rs` (`enable_tools()` flips `tools` to
    /// `Some(ToolsCapability::default())`). No other capabilities are
    /// enabled here on purpose — see `get_info_advertises_only_tools_capability`.
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
    }

    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, McpError> {
        let result = ListToolsResult::with_all_items(advertised_tools(&self.policy));
        // SEP-2549: desde a spec `2026-07-28` o `tools/list` EXIGE `ttlMs` e
        // `cacheScope`, mas o rmcp 3.x modela os dois como `Option` e o
        // `with_all_items` os deixa em `None` — fora do fio. O Claude Code
        // valida o schema e recusava a lista inteira: servidor conectado e
        // nenhuma tool. Mesmo critério do `#[tool_handler]` do rmcp: dicas só
        // para quem negociou >= 2026-07-28; peer legado segue com o fio de
        // antes. TTL 0 = sempre revalidar; `Private` porque a lista depende da
        // política do operador (`GARRAIA_MCP_ENABLE_TOOLS`) e não deve ser
        // compartilhada entre contextos de autorização.
        let exige_dicas_de_cache = context
            .protocol_version()
            .is_some_and(|versao| versao >= ProtocolVersion::V_2026_07_28);
        Ok(if exige_dicas_de_cache {
            result.with_ttl_ms(0).with_cache_scope(CacheScope::Private)
        } else {
            result
        })
    }

    // rmcp 3.x: o retorno passou a ser o enum MRTR-aware `CallToolResponse`;
    // este handler só produz respostas finais (`Complete`, via
    // `From<CallToolResult>` — nunca `InputRequired`/`Task`).
    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, McpError> {
        // `garra_agent` dispatches only behind the operator opt-in; with
        // the flag off it falls through to the unknown-tool branch so the
        // rejection surface is byte-identical to the pre-agent server.
        if request.name == "garra_agent" && self.policy.tools_enabled() {
            return self.call_agent_tool(request).await;
        }
        if request.name == garraia_agents::delegacao::TOOL_DE_ATESTADO {
            let argumentos = request.arguments.unwrap_or_default();
            return match crate::mcp_atestado::attest_response(&self.policy, &argumentos) {
                Some(texto) => Ok(CallToolResult::success(vec![ContentBlock::text(texto)]).into()),
                None => Err(McpError::invalid_params(
                    "attestation unavailable".to_string(),
                    None,
                )),
            };
        }
        if request.name != "garra_ask" {
            return Err(McpError::invalid_params(
                format!("unknown tool: '{}'", request.name),
                None,
            ));
        }

        // Deserialize arguments (additionalProperties = false enforced via serde).
        let raw = request.arguments.unwrap_or_default();
        let args: GarraAskArgs = serde_json::from_value(JsonValue::Object(raw))
            .map_err(|e| McpError::invalid_params(format!("invalid arguments: {e}"), None))?;
        if let Err(e) = validate_args(&args) {
            return Err(McpError::invalid_params(e, None));
        }

        // Build opts + call the pure core.
        //
        // GAR-587: apply MCP schema defaults to `provider`/`model` before
        // they reach `ask::ask_oneshot`. The schema descriptor advertises
        // `default` values but MCP hosts do not synthesize them, so the
        // handler honors the contract explicitly.
        let (provider, model) = resolve_overrides(args.provider, args.model);
        let timeout_secs = args
            .timeout_secs
            .unwrap_or_else(|| self.policy.default_timeout_secs());
        // Runtime policy: provider enum (advisory in the schema, binding
        // here) + operator model allowlist + operator timeout cap.
        if let Err(e) = validate_policy(&self.config, &self.policy, &provider, &model, timeout_secs)
        {
            return Err(McpError::invalid_params(e, None));
        }
        let opts = AskOptions {
            message: args.message,
            provider_override: Some(provider),
            model_override: Some(model),
            url_override: None,
            timeout_secs,
            system_prompt_override: args.system_prompt,
            // An MCP tool call must never trigger a multi-GB model download
            // on the operator's box. `provider_override` is always set here,
            // so the Ollama probe is bypassed anyway — this is belt and
            // braces.
            assume_yes: false,
        };
        let outcome = ask::ask_oneshot(&self.config, opts).await;

        // Pack the full `garra.ask.v1` envelope as MCP text content
        // (user-locked design: gives Claude visibility into provider/
        // model/latency/error.kind without parsing free-form text).
        let envelope = outcome.to_envelope();
        let text = serde_json::to_string(&envelope).unwrap_or_else(|_| {
            String::from(
                "{\"schema\":\"garra.ask.v1\",\"ok\":false,\"error\":{\"kind\":\"io\",\"message\":\"json serialization failed\"}}",
            )
        });
        // rmcp 2.2 removeu o alias `Content` (era `Annotated<RawContent>`); o
        // tipo agora é o enum achatado `ContentBlock`, que `CallToolResult::
        // success`/`error` recebem como `Vec<ContentBlock>`.
        let content = vec![ContentBlock::text(text)];
        if outcome.is_ok() {
            Ok(CallToolResult::success(content).into())
        } else {
            Ok(CallToolResult::error(content).into())
        }
    }
}

/// GAR-583 — entry point invoked by `Commands::McpServer` in `main.rs`.
///
/// Runs the MCP stdio server until EOF on stdin (graceful shutdown by
/// the host). Tracing logs go to stderr via the `RedactingWriter`
/// configured in `main.rs`; stdout is reserved exclusively for the
/// JSON-RPC channel.
pub async fn run_mcp_server(config: AppConfig) -> Result<()> {
    tracing::info!("MCP server starting on stdio (GAR-583)");
    let policy = ServerPolicy::from_env();
    if policy.model_allowlist.is_empty() && policy.max_timeout_secs.is_none() {
        tracing::info!(
            "garra_ask policy: no operator limits (set GARRAIA_MCP_MODEL_ALLOWLIST / \
             GARRAIA_MCP_MAX_TIMEOUT_SECS to restrict MCP callers)"
        );
    } else {
        tracing::info!(
            model_allowlist = ?policy.model_allowlist,
            max_timeout_secs = ?policy.max_timeout_secs,
            "garra_ask policy: operator limits active"
        );
    }
    tracing::info!(
        access_level = policy.agent_level().as_str(),
        explicit = policy.level_is_explicit(),
        "MCP access level (GARRAIA_MCP_ACCESS_LEVEL; default consultation)"
    );
    if policy.tools_enabled() {
        tracing::info!(
            "garra_agent tool ENABLED (opt-in GARRAIA_MCP_ENABLE_TOOLS): full-agent surface \
             with file/git/web tools; bash only inside a docker/podman sandbox or on the host \
             of an explicit execution.profile = isolated-pod (#1272)"
        );
        // #1272: a mesma decisao que `garraia_gateway::agente_mcp` toma por chamada,
        // anunciada UMA vez aqui — com o `warn!` e o passo quando o bash fica
        // de fora.
        garraia_gateway::bootstrap::anuncia_exposicao_do_bash(
            "mcp-server",
            &garraia_gateway::bootstrap::exposicao_do_bash(
                config.execution.perfil(),
                &garraia_gateway::bootstrap::sandbox_policy_from(&config.agent.sandbox),
                !config.agent.bash_allowlist.is_empty(),
            ),
        );
        // #1225 S2: uma vez por processo, AQUI e nao em `agente_mcp::build_tools`
        // — aquele roda a cada chamada de `garra_agent`, e `sandbox_policy_from`
        // junto com ele. Gated na tool: sem `garra_agent` nenhuma tool spawna
        // neste processo e o aviso seria ruido sobre nada.
        garraia_gateway::bootstrap::avisa_cobertura_do_sandbox(&config.agent.sandbox);
    }
    let handler = GarraToolHandler::with_policy(Arc::new(config), policy);
    let (stdin, stdout) = rmcp::transport::io::stdio();
    let service = handler.serve((stdin, stdout)).await?;
    tracing::info!("MCP server ready; waiting for client requests");
    service.waiting().await?;
    tracing::info!("MCP server shutdown");
    Ok(())
}

#[cfg(test)]
mod tests {
    //! GAR-583 — Pure tests. Zero network, zero env-mutation, zero
    //! filesystem. The two `audit_…` tests below are the load-bearing
    //! safety net for the locked-in invariants of this PR.

    use super::*;
    use serde_json::json;

    /// #1225 S2: o aviso de cobertura do sandbox e por PROCESSO e sai na
    /// subida do `garra mcp-server` (em `run_mcp_server`, sob `tools_enabled`).
    /// Ele nao pode morar em `mcp_agent`: `build_tools` roda a cada chamada da
    /// tool `garra_agent`, e um `warn!` la sairia por chamada em stderr e no
    /// `garraia.log`. Varre o fonte porque `garraia-cli` nao tem `tracing-test`
    /// e um dev-dep novo por uma linha nao se paga.
    #[test]
    fn aviso_de_cobertura_do_sandbox_sai_na_subida_e_nunca_por_chamada() {
        let nome = "avisa_cobertura_do_sandbox";
        let mcp_agent = include_str!("mcp_agent.rs");
        assert!(
            !mcp_agent.contains(nome),
            "mcp_agent.rs roda por chamada de `garra_agent`; o aviso por processo mora em \
             run_mcp_server"
        );
        let chamada = format!("{nome}(&config.agent.sandbox)");
        let chamadas = include_str!("mcp_server.rs")
            .lines()
            .filter(|l| l.contains(&chamada))
            .count();
        assert_eq!(
            chamadas, 1,
            "run_mcp_server chama {nome} exatamente uma vez"
        );
    }

    /// #1272: o anuncio da exposicao do bash e por processo, como o aviso de
    /// cobertura, e o log de subida nao promete mais bash irrestrito.
    #[test]
    fn anuncio_do_bash_sai_na_subida_e_nunca_por_chamada() {
        let nome = "anuncia_exposicao_do_bash";
        assert!(!include_str!("mcp_agent.rs").contains(nome));
        let fonte = include_str!("mcp_server.rs");
        let producao = fonte.split("#[cfg(test)]").next().unwrap_or(fonte);
        assert_eq!(producao.matches(&format!("{nome}(")).count(), 1);
        assert!(
            !producao.contains(concat!("bash is full", "-auto")),
            "o log de subida ainda promete bash irrestrito"
        );
    }

    // ─── Tool descriptor ──────────────────────────────────────────────

    #[test]
    fn tool_descriptor_name_is_garra_ask() {
        let t = garra_ask_tool();
        assert_eq!(t.name.as_ref(), "garra_ask");
    }

    #[test]
    fn tool_descriptor_has_description() {
        let t = garra_ask_tool();
        let desc = t.description.expect("description present");
        assert!(desc.contains("GarraIA"));
        assert!(desc.contains("garra.ask.v1"));
    }

    /// O provider keyless `echo` só entra no enum com a feature
    /// `dev-echo-provider` — jamais em builds default/produção.
    #[test]
    fn tool_descriptor_provider_enum_gates_echo_by_feature() {
        let t = garra_ask_tool();
        let schema = (*t.input_schema).clone();
        let has_echo = schema
            .get("properties")
            .and_then(|p| p.get("provider"))
            .and_then(|p| p.get("enum"))
            .and_then(|e| e.as_array())
            .map(|e| e.iter().any(|v| v.as_str() == Some("echo")))
            .expect("provider enum present");
        assert_eq!(has_echo, cfg!(feature = "dev-echo-provider"));
    }

    #[test]
    fn tool_descriptor_message_is_required() {
        let t = garra_ask_tool();
        let schema = (*t.input_schema).clone();
        let required = schema
            .get("required")
            .and_then(|v| v.as_array())
            .cloned()
            .expect("required array present");
        assert!(required.iter().any(|v| v.as_str() == Some("message")));
    }

    /// Issue #1180 — the advertised schema default is the project-wide
    /// default model, not `openrouter/free` (and never `openrouter/auto`).
    #[test]
    fn tool_descriptor_default_model_is_the_project_default() {
        let t = garra_ask_tool();
        let schema = (*t.input_schema).clone();
        let model_default = schema
            .get("properties")
            .and_then(|p| p.get("model"))
            .and_then(|m| m.get("default"))
            .and_then(|d| d.as_str());
        assert_eq!(model_default, Some("z-ai/glm-5.3-flash"));
        assert_eq!(model_default, Some(crate::defaults::DEFAULT_CLOUD_MODEL));
    }

    /// GAR-587 — schema-side parity with `tool_descriptor_default_model_…`.
    /// Pins the advertised default so the schema descriptor and the
    /// runtime constant in [`resolve_overrides`] never drift.
    #[test]
    fn tool_descriptor_default_provider_is_openrouter() {
        let t = garra_ask_tool();
        let schema = (*t.input_schema).clone();
        let provider_default = schema
            .get("properties")
            .and_then(|p| p.get("provider"))
            .and_then(|m| m.get("default"))
            .and_then(|d| d.as_str());
        assert_eq!(provider_default, Some("openrouter"));
    }

    #[test]
    fn tool_descriptor_timeout_range_is_1_to_600() {
        let t = garra_ask_tool();
        let schema = (*t.input_schema).clone();
        let ts = schema
            .get("properties")
            .and_then(|p| p.get("timeout_secs"))
            .cloned()
            .expect("timeout_secs property present");
        assert_eq!(ts.get("minimum").and_then(|v| v.as_u64()), Some(1));
        assert_eq!(ts.get("maximum").and_then(|v| v.as_u64()), Some(600));
        assert_eq!(ts.get("default").and_then(|v| v.as_u64()), Some(60));
    }

    #[test]
    fn tool_descriptor_additional_properties_is_false() {
        let t = garra_ask_tool();
        let schema = (*t.input_schema).clone();
        let ap = schema.get("additionalProperties").and_then(|v| v.as_bool());
        assert_eq!(ap, Some(false));
    }

    // ─── Argument validation ──────────────────────────────────────────

    fn parse_args(v: serde_json::Value) -> Result<GarraAskArgs, String> {
        serde_json::from_value(v).map_err(|e| e.to_string())
    }

    #[test]
    fn args_deserialize_minimum_required() {
        let a = parse_args(json!({"message": "hi"})).unwrap();
        assert_eq!(a.message, "hi");
        assert!(a.provider.is_none());
        assert!(a.model.is_none());
        assert!(a.timeout_secs.is_none());
        assert!(a.system_prompt.is_none());
    }

    #[test]
    fn args_reject_missing_message() {
        let err = parse_args(json!({})).unwrap_err();
        assert!(err.contains("message"), "got: {err}");
    }

    #[test]
    fn args_reject_additional_properties() {
        let err = parse_args(json!({"message": "hi", "rogue": "x"})).unwrap_err();
        assert!(err.contains("rogue") || err.contains("unknown field"));
    }

    #[test]
    fn args_explicit_openrouter_auto_accepted_at_deser_layer() {
        // The deser layer accepts any string for `model` — the policy
        // (default = free, auto only opt-in) is enforced by passing the
        // value through to `ask_oneshot`, NOT by rejecting it here.
        let a = parse_args(json!({"message": "x", "model": "openrouter/auto"})).unwrap();
        assert_eq!(a.model.as_deref(), Some("openrouter/auto"));
    }

    #[test]
    fn validate_args_rejects_empty_message() {
        let a = GarraAskArgs {
            message: "   ".to_string(),
            provider: None,
            model: None,
            timeout_secs: None,
            system_prompt: None,
        };
        let err = validate_args(&a).unwrap_err();
        assert!(err.contains("non-empty"));
    }

    #[test]
    fn validate_args_rejects_message_over_64kib() {
        let a = GarraAskArgs {
            message: "a".repeat(ARG_MESSAGE_MAX_BYTES + 1),
            provider: None,
            model: None,
            timeout_secs: None,
            system_prompt: None,
        };
        let err = validate_args(&a).unwrap_err();
        assert!(err.contains("64"));
    }

    #[test]
    fn validate_args_rejects_timeout_below_min() {
        let a = GarraAskArgs {
            message: "x".to_string(),
            provider: None,
            model: None,
            timeout_secs: Some(0),
            system_prompt: None,
        };
        assert!(validate_args(&a).is_err());
    }

    #[test]
    fn validate_args_rejects_timeout_above_max() {
        let a = GarraAskArgs {
            message: "x".to_string(),
            provider: None,
            model: None,
            timeout_secs: Some(601),
            system_prompt: None,
        };
        assert!(validate_args(&a).is_err());
    }

    #[test]
    fn validate_args_rejects_system_prompt_over_8kib() {
        let a = GarraAskArgs {
            message: "x".to_string(),
            provider: None,
            model: None,
            timeout_secs: None,
            system_prompt: Some("a".repeat(ARG_SYSTEM_PROMPT_MAX_BYTES + 1)),
        };
        let err = validate_args(&a).unwrap_err();
        assert!(err.contains("system_prompt"));
    }

    #[test]
    fn validate_args_accepts_typical_payload() {
        let a = GarraAskArgs {
            message: "hi".to_string(),
            provider: Some("openrouter".to_string()),
            model: Some("openrouter/free".to_string()),
            timeout_secs: Some(30),
            system_prompt: Some("be brief".to_string()),
        };
        assert!(validate_args(&a).is_ok());
    }

    // ─── Default resolution (GAR-587) ─────────────────────────────────

    /// GAR-587 §5 case #1 — the load-bearing test. Minimum-payload calls
    /// (`{ "message": "hi" }`) MUST resolve to the schema-advertised
    /// defaults BEFORE reaching `ask::ask_oneshot`, otherwise the
    /// `AppConfig` fallback path can route to an unrelated provider
    /// (operator-side OpenAI 401 was the original repro on 2026-05-11).
    #[test]
    fn resolve_overrides_applies_defaults_when_args_are_none() {
        let (provider, model) = resolve_overrides(None, None);
        assert_eq!(provider, "openrouter");
        // Issue #1180 — was `openrouter/free`; the guardrail intent moved
        // to `z-ai/glm-5.3-flash`, it was not dropped.
        assert_eq!(model, "z-ai/glm-5.3-flash");
    }

    /// GAR-587 §5 case #2 — caller-explicit `provider`/`model` MUST
    /// survive the helper unchanged. Otherwise the fix would clobber
    /// legitimate per-call routing.
    #[test]
    fn resolve_overrides_keeps_explicit_provider_and_model() {
        let (provider, model) = resolve_overrides(
            Some("anthropic".to_string()),
            Some("claude-opus-4-7".to_string()),
        );
        assert_eq!(provider, "anthropic");
        assert_eq!(model, "claude-opus-4-7");
    }

    /// GAR-587 §5 case #3, amended by issue #1180 — `openrouter/auto` MUST
    /// remain opt-in, and now `openrouter/free` must be opt-in too. Three
    /// branches: (a) explicit `auto` survives; (b) an absent model never
    /// promotes itself to `auto`; (c) it never falls back to `free` either —
    /// it resolves to the one project default.
    #[test]
    fn resolve_overrides_passes_openrouter_auto_only_when_explicit() {
        // (a) Explicit `auto` is preserved.
        let (provider, model) = resolve_overrides(None, Some("openrouter/auto".to_string()));
        assert_eq!(provider, "openrouter");
        assert_eq!(model, "openrouter/auto");

        // (b) + (c) Absent model becomes neither `auto` nor `free`.
        let (_, model_default) = resolve_overrides(None, None);
        assert_ne!(model_default, "openrouter/auto");
        assert_ne!(model_default, "openrouter/free");
        assert_eq!(model_default, crate::defaults::DEFAULT_CLOUD_MODEL);
    }

    /// Issue #1180 — `openrouter/free` keeps working as an explicit caller
    /// choice. Demoting it from "the default" must not make it unreachable;
    /// operators who pinned it via `GARRAIA_MCP_MODEL_ALLOWLIST` still work.
    #[test]
    fn resolve_overrides_still_accepts_openrouter_free_when_explicit() {
        let (provider, model) = resolve_overrides(None, Some("openrouter/free".to_string()));
        assert_eq!(provider, "openrouter");
        assert_eq!(model, "openrouter/free");
    }

    /// GAR-587 — mixed-fill case (provider explicit, model omitted) and
    /// its mirror (model explicit, provider omitted). Catches a class of
    /// regressions where a future refactor swaps the two branches.
    #[test]
    fn resolve_overrides_handles_partial_overrides() {
        let (provider, model) = resolve_overrides(Some("ollama".to_string()), None);
        assert_eq!(provider, "ollama");
        assert_eq!(model, crate::defaults::DEFAULT_CLOUD_MODEL);

        let (provider, model) = resolve_overrides(None, Some("gpt-4o-mini".to_string()));
        assert_eq!(provider, "openrouter");
        assert_eq!(model, "gpt-4o-mini");
    }

    // ─── Audit invariants (load-bearing) ──────────────────────────────

    /// GAR-583 §4 invariant #1 — production code MUST NOT write to
    /// stdout. Stdio MCP transport reserves stdout for JSON-RPC; any
    /// `println!`/`print!`/`stdout()` call corrupts the channel.
    ///
    /// Scans only the production half of `mcp_server.rs` (everything
    /// before `#[cfg(test)]`).
    #[test]
    fn audit_mcp_server_never_writes_to_stdout() {
        let source = include_str!("mcp_server.rs");
        let production = source.split("#[cfg(test)]").next().unwrap_or(source);
        let forbidden = [
            "println!",
            "print!",
            "io::stdout",
            "std::io::stdout",
            "stdout().write",
        ];
        for needle in forbidden {
            assert!(
                !production.contains(needle),
                "mcp_server.rs production code must not contain `{needle}` (GAR-583 stdio invariant)"
            );
        }
    }

    // ─── ServerHandler::get_info (GAR-585) ────────────────────────────

    /// GAR-585 — the MCP `initialize` handshake serves whatever
    /// `ServerHandler::get_info` returns; the default impl in `rmcp 1.6`
    /// hands back `ServerInfo::default()` with `ServerCapabilities::default()`
    /// (every field `None`), which serializes as `"capabilities":{}`.
    /// Hosts read that as "no tools" and skip `tools/list`, leaving
    /// `garra_ask` invisible to Claude Code / Desktop even though
    /// `list_tools` is wired correctly. This test pins the override.
    #[test]
    fn get_info_advertises_tools_capability() {
        let cfg = std::sync::Arc::new(garraia_config::AppConfig::default());
        let handler = GarraToolHandler::with_policy(cfg, ServerPolicy::default());
        let info = ServerHandler::get_info(&handler);
        assert!(
            info.capabilities.tools.is_some(),
            "GAR-585: `initialize` must advertise the `tools` capability so MCP hosts call `tools/list`"
        );
    }

    /// GAR-585 §3 (out of scope) — the override touches the `tools`
    /// capability only; we must not silently start advertising
    /// resources/prompts/logging/sampling/etc., which would change the
    /// contract surface MCP hosts negotiate against us.
    #[test]
    fn get_info_advertises_only_tools_capability() {
        let cfg = std::sync::Arc::new(garraia_config::AppConfig::default());
        let handler = GarraToolHandler::with_policy(cfg, ServerPolicy::default());
        let info = ServerHandler::get_info(&handler);
        let caps = &info.capabilities;
        assert!(caps.experimental.is_none(), "experimental must stay off");
        assert!(caps.extensions.is_none(), "extensions must stay off");
        assert!(caps.logging.is_none(), "logging must stay off");
        assert!(caps.completions.is_none(), "completions must stay off");
        assert!(caps.prompts.is_none(), "prompts must stay off");
        assert!(caps.resources.is_none(), "resources must stay off");
        // rmcp 3.x: `tasks` (SEP-2663) saiu do struct `ServerCapabilities` e
        // virou uma extensão (SEP-1724) em `extensions` — o assert acima de
        // `extensions.is_none()` já garante "tasks must stay off".
    }

    // ─── tools/list sob a spec 2026-07-28 (SEP-2549) ───────────────────

    /// Conversa JSON-RPC crua com o handler de verdade, atravessando o
    /// dispatch real do rmcp num duplex em memória (zero rede, env ou FS):
    /// envia as mensagens em ordem e devolve a resposta de cada requisição.
    async fn conversa_jsonrpc(mensagens: &[JsonValue]) -> Vec<JsonValue> {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

        let (cliente, servidor) = tokio::io::duplex(64 * 1024);
        let handler =
            GarraToolHandler::with_policy(Arc::new(AppConfig::default()), ServerPolicy::default());
        let servidor = tokio::spawn(async move {
            let service = handler
                .serve(tokio::io::split(servidor))
                .await
                .expect("serve");
            let _ = service.waiting().await;
        });
        let (leitura, mut escrita) = tokio::io::split(cliente);
        let mut linhas = BufReader::new(leitura).lines();
        let troca = async {
            let mut respostas = Vec::new();
            for msg in mensagens {
                escrita
                    .write_all(format!("{msg}\n").as_bytes())
                    .await
                    .expect("write");
                let Some(id) = msg.get("id") else { continue };
                loop {
                    let linha = linhas
                        .next_line()
                        .await
                        .expect("read")
                        .expect("servidor fechou o canal");
                    let resposta: JsonValue =
                        serde_json::from_str(&linha).expect("resposta nao e JSON");
                    if resposta.get("id") == Some(id) {
                        respostas.push(resposta);
                        break;
                    }
                }
            }
            respostas
        };
        let respostas = tokio::time::timeout(std::time::Duration::from_secs(10), troca)
            .await
            .expect("servidor MCP nao respondeu em 10s");
        servidor.abort();
        respostas
    }

    /// Regressão do "tools fetch failed" no `/mcp` do Claude Code: a spec
    /// 2026-07-28 (SEP-2549) torna `ttlMs` e `cacheScope` OBRIGATÓRIOS no
    /// `tools/list`, e o cliente valida o schema — sem os dois ele recusa a
    /// lista inteira ("Invalid result for tools/list") e o servidor aparece
    /// conectado mas sem nenhuma tool. As mensagens seguem o ciclo de vida
    /// novo, como o Claude Code manda: `server/discover` e a versão em
    /// `_meta` a cada requisição, sem `initialize`.
    #[tokio::test]
    async fn tools_list_leva_dicas_de_cache_exigidas_pela_2026_07_28() {
        let meta = json!({
            "io.modelcontextprotocol/protocolVersion": "2026-07-28",
            "io.modelcontextprotocol/clientInfo": {"name": "teste", "version": "0"},
            "io.modelcontextprotocol/clientCapabilities": {}
        });
        let respostas = conversa_jsonrpc(&[
            json!({"jsonrpc": "2.0", "id": 1, "method": "server/discover", "params": {"_meta": meta}}),
            json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {"_meta": meta}}),
        ])
        .await;
        let result = &respostas[1]["result"];
        assert!(
            result["tools"]
                .as_array()
                .is_some_and(|tools| !tools.is_empty()),
            "tools/list sem tools: {}",
            respostas[1]
        );
        assert!(
            result["ttlMs"].is_u64(),
            "ttlMs precisa ser inteiro >= 0: {result}"
        );
        assert!(
            matches!(result["cacheScope"].as_str(), Some("public" | "private")),
            "cacheScope precisa ser public|private: {result}"
        );
    }

    /// Peers anteriores à 2026-07-28 seguem recebendo o `tools/list` de
    /// sempre: as dicas de cache nasceram naquela revisão, e um cliente do
    /// `initialize` legado não as conhece.
    #[tokio::test]
    async fn tools_list_de_peer_legado_segue_sem_dicas_de_cache() {
        let respostas = conversa_jsonrpc(&[
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
                "protocolVersion": "2025-11-25",
                "capabilities": {},
                "clientInfo": {"name": "teste", "version": "0"}
            }}),
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}}),
        ])
        .await;
        let result = &respostas[1]["result"];
        assert!(
            result["tools"]
                .as_array()
                .is_some_and(|tools| !tools.is_empty()),
            "tools/list sem tools: {}",
            respostas[1]
        );
        assert!(
            result.get("ttlMs").is_none() && result.get("cacheScope").is_none(),
            "peer legado recebeu dicas de cache: {result}"
        );
    }

    /// GAR-583 §4 invariant #2 — production code MUST NOT register
    /// dangerous tools and MUST NOT spawn subprocesses. The handler
    /// calls `ask::ask_oneshot` in-process; any escape hatch defeats
    /// the LLM-only guarantee documented in the tool description.
    #[test]
    fn audit_mcp_server_never_registers_dangerous_tools() {
        let source = include_str!("mcp_server.rs");
        let production = source.split("#[cfg(test)]").next().unwrap_or(source);
        let forbidden = [
            "register_tool",
            "BashTool",
            "FileReadTool",
            "FileWriteTool",
            "GitDiffTool",
            "std::process::Command",
            "tokio::process::Command",
        ];
        for needle in forbidden {
            assert!(
                !production.contains(needle),
                "mcp_server.rs production code must not contain `{needle}` (GAR-583 safety invariant)"
            );
        }
    }

    // ─── ServerPolicy (operator limits; pure — no env mutation) ────────

    fn cfg_with_llm_alias(alias: &str) -> AppConfig {
        let mut cfg = AppConfig::default();
        cfg.llm.insert(
            alias.to_string(),
            garraia_config::LlmProviderConfig {
                provider: "openai".to_string(),
                model: None,
                api_key: Some("k".to_string()),
                base_url: Some("http://localhost:1234/v1".to_string()),
                extra: std::collections::HashMap::new(),
            },
        );
        cfg
    }

    #[test]
    fn policy_default_is_unrestricted_and_preserves_historic_behavior() {
        let policy = ServerPolicy::from_values(None, None, None);
        let cfg = AppConfig::default();
        // Any model — including openrouter/auto — passes without an allowlist.
        assert!(validate_policy(&cfg, &policy, "openrouter", "openrouter/auto", 600).is_ok());
        assert_eq!(policy.default_timeout_secs(), 60);
    }

    #[test]
    fn policy_parses_allowlist_trimming_and_skipping_empties() {
        let policy = ServerPolicy::from_values(Some(" openrouter/free, ,gpt-5-mini "), None, None);
        let cfg = AppConfig::default();
        assert!(validate_policy(&cfg, &policy, "openrouter", "openrouter/free", 60).is_ok());
        assert!(validate_policy(&cfg, &policy, "openai", "gpt-5-mini", 60).is_ok());
        let err = validate_policy(&cfg, &policy, "openrouter", "openrouter/auto", 60)
            .expect_err("auto must be blocked when allowlist is set");
        assert!(err.contains("GARRAIA_MCP_MODEL_ALLOWLIST"), "{err}");
    }

    /// #1180 — the default is applied before the allowlist, so whoever pinned
    /// the retired default (`GARRAIA_MCP_MODEL_ALLOWLIST=openrouter/free`)
    /// sees every model-less call rejected here. The rejection must stay
    /// (fail-closed), and the message must say the model is the server
    /// default and how to fix it. An explicit non-default model gets the
    /// plain message — no hint about a default the caller did not rely on.
    #[test]
    fn allowlist_rejection_of_the_server_default_names_the_fix() {
        let policy = ServerPolicy::from_values(Some("openrouter/free"), None, None);
        let cfg = AppConfig::default();

        let err = validate_policy(&cfg, &policy, "openrouter", MODEL_DEFAULT, 60)
            .expect_err("the default outside the allowlist must still be rejected");
        assert!(err.contains("GARRAIA_MCP_MODEL_ALLOWLIST"), "{err}");
        assert!(err.contains("server default"), "{err}");
        assert!(err.contains("#1180"), "{err}");
        assert!(err.contains(MODEL_DEFAULT), "{err}");

        let err = validate_policy(&cfg, &policy, "openrouter", "openrouter/auto", 60)
            .expect_err("an explicit model outside the allowlist is rejected too");
        assert!(err.contains("GARRAIA_MCP_MODEL_ALLOWLIST"), "{err}");
        assert!(!err.contains("server default"), "{err}");

        // Same body serves `garra_agent`; the hint follows it there.
        let err = validate_agent_policy(&cfg, &policy, "openrouter", MODEL_DEFAULT, 300)
            .expect_err("agent tool shares the allowlist");
        assert!(err.contains("server default"), "{err}");
    }

    /// #1752: a allowlist de modelos compara a string INTEIRA — um preset do
    /// OpenRouter (`<base>@preset/<slug>`) nao ganha excecao. Com a allowlist
    /// restrita, so o preset literal passa; a base sozinha nao basta.
    #[test]
    fn preset_do_openrouter_passa_so_quando_listado_literal() {
        let preset = "z-ai/glm-5.3-flash@preset/z-ai-glm-5-3-flash";
        let policy = ServerPolicy::from_values(Some(preset), None, None);
        let cfg = AppConfig::default();
        assert!(validate_policy(&cfg, &policy, "openrouter", preset, 60).is_ok());
        // A base sozinha nao esta na lista: a comparacao e da string inteira.
        let err = validate_policy(&cfg, &policy, "openrouter", "z-ai/glm-5.3-flash", 60)
            .expect_err("a base sozinha nao e o preset listado");
        assert!(err.contains("GARRAIA_MCP_MODEL_ALLOWLIST"), "{err}");
    }

    #[test]
    fn policy_timeout_cap_rejects_above_and_lowers_default() {
        let policy = ServerPolicy::from_values(None, Some("30"), None);
        let cfg = AppConfig::default();
        assert!(validate_policy(&cfg, &policy, "openrouter", "openrouter/free", 30).is_ok());
        let err = validate_policy(&cfg, &policy, "openrouter", "openrouter/free", 31)
            .expect_err("above cap must be rejected");
        assert!(err.contains("GARRAIA_MCP_MAX_TIMEOUT_SECS=30"), "{err}");
        // Caller omitting timeout_secs gets a default that respects the cap.
        assert_eq!(policy.default_timeout_secs(), 30);
    }

    #[test]
    fn policy_timeout_cap_is_clamped_to_schema_range() {
        let policy = ServerPolicy::from_values(None, Some("9999"), None);
        assert_eq!(policy.max_timeout_secs, Some(600));
        let unparsable = ServerPolicy::from_values(None, Some("banana"), None);
        assert_eq!(unparsable.max_timeout_secs, None);
    }

    #[test]
    fn policy_gates_echo_provider_by_feature() {
        // Runtime enforcement must mirror the schema enum: "echo" passes
        // only when dev-echo-provider is compiled in (PR #859).
        let policy = ServerPolicy::default();
        let cfg = AppConfig::default();
        let ok = validate_policy(&cfg, &policy, "echo", "echo", 60).is_ok();
        assert_eq!(ok, cfg!(feature = "dev-echo-provider"));
    }

    #[test]
    fn policy_provider_enum_is_enforced_but_config_aliases_pass() {
        let policy = ServerPolicy::default();
        let cfg = cfg_with_llm_alias("sansa");
        // Schema enum members always pass.
        for p in [
            "ollama",
            "anthropic",
            "openai",
            "openrouter",
            "openai-codex",
        ] {
            assert!(validate_policy(&cfg, &policy, p, "any-model", 60).is_ok());
        }
        // Alias configured under llm: passes; an unknown provider does not.
        assert!(validate_policy(&cfg, &policy, "sansa", "any-model", 60).is_ok());
        let err = validate_policy(&cfg, &policy, "evil-provider", "any-model", 60)
            .expect_err("unknown provider must be rejected");
        assert!(err.contains("not accepted"), "{err}");
    }

    // ─── garra_agent opt-in (ServerPolicy.tools_enabled + agent cap) ──

    /// The level wins over the legacy switch, defaults to consultation and
    /// fails closed on a value it does not know.
    #[test]
    fn access_level_matrix() {
        use NivelDeAcesso::{Consulta, ExecucaoRestrita, SomenteLeitura};
        let p = |tools: Option<&str>, level: Option<&str>| {
            ServerPolicy::from_values(None, None, tools).with_access_level(level)
        };
        // (legacy switch, level) -> (agent advertised, level of a run)
        for (tools, level, advertised, run) in [
            (None, None, false, Consulta),
            (Some("1"), None, true, ExecucaoRestrita),
            (Some("1"), Some("consultation"), false, Consulta),
            (None, Some("read_only"), true, SomenteLeitura),
            (None, Some("restricted_execution"), true, ExecucaoRestrita),
            (Some("1"), Some("banana"), false, Consulta),
            (Some("1"), Some(""), false, Consulta),
        ] {
            let policy = p(tools, level);
            assert_eq!(policy.tools_enabled(), advertised, "{tools:?} {level:?}");
            assert_eq!(policy.agent_level(), run, "{tools:?} {level:?}");
            let names: Vec<String> = crate::mcp_atestado::advertised_tools_com(&policy, false)
                .iter()
                .map(|t| t.name.to_string())
                .collect();
            assert_eq!(names.contains(&"garra_agent".to_string()), advertised);
        }
    }

    #[test]
    fn policy_tools_flag_defaults_off() {
        let policy = ServerPolicy::from_values(None, None, None);
        assert!(!policy.tools_enabled(), "flag off by default");
        let advertised = crate::mcp_atestado::advertised_tools_com(&policy, false);
        assert_eq!(advertised.len(), 1);
        assert_eq!(advertised[0].name.as_ref(), "garra_ask");
    }

    #[test]
    fn policy_tools_flag_truthy_values_case_insensitive() {
        for on in ["1", "true", "TRUE", "True", "yes", "Yes", " yes "] {
            let policy = ServerPolicy::from_values(None, None, Some(on));
            assert!(policy.tools_enabled(), "{on} must enable tools");
        }
        for off in ["0", "false", "no", "banana", "", "  ", "enabled"] {
            let policy = ServerPolicy::from_values(None, None, Some(off));
            assert!(!policy.tools_enabled(), "{off:?} must NOT enable tools");
        }
    }

    #[test]
    fn advertised_tools_includes_agent_only_with_flag() {
        let on = ServerPolicy::from_values(None, None, Some("1"));
        let advertised = crate::mcp_atestado::advertised_tools_com(&on, false);
        let names: Vec<&str> = advertised.iter().map(|t| t.name.as_ref()).collect();
        assert_eq!(names, ["garra_ask", "garra_agent"]);
    }

    #[test]
    fn policy_agent_timeout_cap_clamps_to_agent_range() {
        // Raw 9999: ask cap clamps DOWN to 600 (existing test), agent cap
        // clamps to its own schema max 1800.
        let policy = ServerPolicy::from_values(None, Some("9999"), None);
        let cfg = AppConfig::default();
        assert!(
            validate_agent_policy(&cfg, &policy, "openrouter", "openrouter/free", 1800).is_ok()
        );
        let err = validate_agent_policy(&cfg, &policy, "openrouter", "openrouter/free", 1801)
            .expect_err("above agent cap must be rejected");
        assert!(err.contains("GARRAIA_MCP_MAX_TIMEOUT_SECS=1800"), "{err}");
        // Default stays the agent schema default 300 even with headroom.
        assert_eq!(policy.agent_default_timeout_secs(), 300);

        // Raw 30: both caps apply; agent default floors to 30.
        let tight = ServerPolicy::from_values(None, Some("30"), None);
        assert_eq!(tight.agent_default_timeout_secs(), 30);
        let err = validate_agent_policy(&cfg, &tight, "openrouter", "openrouter/free", 31)
            .expect_err("above tight cap must be rejected");
        assert!(err.contains("GARRAIA_MCP_MAX_TIMEOUT_SECS=30"), "{err}");

        // Raw below the agent minimum clamps UP to 5 (agent range [5, 1800]).
        let tiny = ServerPolicy::from_values(None, Some("3"), None);
        assert_eq!(tiny.agent_default_timeout_secs(), 5);
    }

    #[test]
    fn validate_agent_policy_shares_model_allowlist_with_ask() {
        let policy = ServerPolicy::from_values(Some("openrouter/free"), None, Some("1"));
        let cfg = AppConfig::default();
        assert!(validate_agent_policy(&cfg, &policy, "openrouter", "openrouter/free", 300).is_ok());
        let err = validate_agent_policy(&cfg, &policy, "openrouter", "openrouter/auto", 300)
            .expect_err("allowlist must bind the agent tool too");
        assert!(err.contains("GARRAIA_MCP_MODEL_ALLOWLIST"), "{err}");
    }

    /// Audit companion: the agent dispatch lives in `mcp_agent.rs` — this
    /// file must keep referring to it only through its facade functions
    /// (descriptor/validate/handle), never by naming runtime tool
    /// constructors or spawning processes (the two audit tests above pin
    /// that with string matching).
    #[test]
    fn mcp_agent_descriptor_advertises_agent_bounds() {
        let t = crate::mcp_agent::garra_agent_tool();
        assert_eq!(t.name.as_ref(), "garra_agent");
        let schema = (*t.input_schema).clone();
        let ts = serde_json::Value::Object(schema)
            .pointer("/properties/timeout_secs")
            .cloned()
            .expect("timeout_secs property");
        assert_eq!(ts.get("minimum").and_then(|v| v.as_u64()), Some(5));
        assert_eq!(ts.get("maximum").and_then(|v| v.as_u64()), Some(1800));
    }
}
