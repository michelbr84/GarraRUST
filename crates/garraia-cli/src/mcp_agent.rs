//! `garra_agent` — a superfície STDIO da tool de agente completo (opt-in).
//!
//! O núcleo (provider, tools, system prompt, o laço de execução e o envelope
//! `garra.agent.v1`) mora em [`garraia_gateway::agente_mcp`] desde a #1615, para
//! a ponte MCP HTTP poder rodar o mesmo agente. Aqui ficam só as coisas do
//! transporte stdio: o descritor de `tools/list`, a forma dos argumentos, a
//! validação de `working_dir` contra o jail deste processo e o despacho de
//! `tools/call`.
//!
//! # Divergencia deliberada dos invariantes do `mcp_server.rs`
//!
//! O `mcp_server.rs` e auditado por dois testes que varrem a propria
//! producao e proibem: registrar ferramentas de runtime, spawnar
//! subprocessos e escrever no stdout. Este modulo NAO e escaneado por
//! aqueles testes — e por desenho: o agente registra ferramentas de
//! verdade (`bash`, `file_read`, `file_write`, `web_fetch`, `git_diff`,
//! `web_search` opcional) e o `bash` spawna processos via o `BashTool`
//! nativo do runtime (mesmo safety_gate do gateway). A auditoria continua
//! valendo para `mcp_server.rs` e `ask.rs`, que permanecem LLM-only; o
//! núcleo do agente vive em `garraia-gateway` e tem a sua propria guarda.
//!
//! # Opt-in do operador
//!
//! A tool so e anunciada em `tools/list` e despachada em `tools/call`
//! quando o processo do servidor MCP inicia com
//! `GARRAIA_MCP_ENABLE_TOOLS` em {1, true, yes}. Sem a env, a
//! superficie e identica a de antes: so `garra_ask`, e `garra_agent`
//! responde "unknown tool".
//!
//! # Risco aceito e documentado
//!
//! O bash roda sem canal de confirmacao (impossivel em chamada MCP
//! stateless) — com o hardening #1075, o tier de risco e fail-closed:
//! comandos Sensiveis/risky (DENY_LIST, CONFIRM_LIST, programas
//! exfiltraveis, interpolacao de env) sao BLOQUEADOS, nao auto-executam.
//! E o processo filho herda apenas a allowlist de env do R3
//! (`R3_ENV_ALLOWLIST`), nunca o ambiente cru do servidor MCP. Ver
//! `docs/cli-mcp-server.md` para a superficie restante.

use std::sync::Arc;

use garraia_agents::FileJail;
use garraia_config::AppConfig;
use garraia_gateway::agente_mcp::{AgentOptions, AgentOutcome, agent_oneshot};
use rmcp::model::Tool;
use serde::Deserialize;
use serde_json::{Map as JsonMap, Value as JsonValue, json};

use crate::mcp_server::{PROVIDER_ENUM, ServerPolicy, resolve_overrides, validate_agent_policy};

pub(crate) use garraia_gateway::agente_mcp::{
    AGENT_MESSAGE_MAX_BYTES, AGENT_SYSTEM_PROMPT_MAX_BYTES, AGENT_TIMEOUT_SECS_DEFAULT,
    AGENT_TIMEOUT_SECS_MAX, AGENT_TIMEOUT_SECS_MIN,
};

/// `garra_agent` — argument shape. `deny_unknown_fields` mirrors the
/// `additionalProperties: false` constraint in the tool descriptor's
/// JSON schema (same contract as `GarraAskArgs`).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct GarraAgentArgs {
    pub message: String,
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub timeout_secs: Option<u64>,
    #[serde(default)]
    pub system_prompt: Option<String>,
    /// Directory against which file-tool relative paths resolve, and in
    /// which the bash child runs (current_dir — #1075 R3).
    ///
    /// Escolhido pelo MODELO, e por isso **confinado** em
    /// [`handle_agent_call`]: tem de existir e cair dentro das raizes do
    /// jail deste servidor (`GARRAIA_MCP_ALLOWED_DIRS`, ou
    /// `agent.file_roots` mais o CWD do processo). Ele pode estreitar o
    /// jail das file tools, nunca alargar (#1244).
    ///
    /// O jail **nao** prende o `bash`, que segue sendo um shell irrestrito
    /// no host do servidor e alcanca caminho absoluto fora daqui.
    #[serde(default)]
    pub working_dir: Option<String>,
}

/// GAR-583 sibling — build the `garra_agent` tool descriptor (advertised
/// in `tools/list` only when the opt-in env is set).
pub(crate) fn garra_agent_tool() -> Tool {
    // Issue #1180 — same project-wide defaults `garra_ask` advertises; both
    // tools resolve through `mcp_server::resolve_overrides`.
    let provider_default = crate::defaults::DEFAULT_CLOUD_PROVIDER;
    let model_default = crate::defaults::DEFAULT_CLOUD_MODEL;
    let schema_value = json!({
        "type": "object",
        "properties": {
            "message": {
                "type": "string",
                "description": "The task or instruction for the full agent. Max 64 KiB.",
                "minLength": 1,
                "maxLength": AGENT_MESSAGE_MAX_BYTES
            },
            "provider": {
                "type": "string",
                "enum": PROVIDER_ENUM,
                "default": provider_default,
                "description": format!("LLM provider. Default '{provider_default}'.")
            },
            "model": {
                "type": "string",
                "default": model_default,
                "description": format!("Model name. Default '{model_default}' (cheap flash-tier model — the default is a spend guardrail). Pass a pricier model such as 'openrouter/auto' explicitly for complex tasks — never automatic.")
            },
            "timeout_secs": {
                "type": "integer",
                "default": AGENT_TIMEOUT_SECS_DEFAULT,
                "minimum": AGENT_TIMEOUT_SECS_MIN,
                "maximum": AGENT_TIMEOUT_SECS_MAX,
                "description": "Wall-clock cap for the ENTIRE agent loop including tool execution. Range [5, 1800]. Default 300."
            },
            "system_prompt": {
                "type": "string",
                "maxLength": AGENT_SYSTEM_PROMPT_MAX_BYTES,
                "description": "Optional system prompt override. If omitted, a default generated from the registered tools is used."
            },
            "working_dir": {
                "type": "string",
                "description": "Directory against which file tools resolve relative paths and in which the bash child runs. Must exist AND be inside this server's file-tool roots (GARRAIA_MCP_ALLOWED_DIRS, or agent.file_roots plus the server's CWD): it may narrow the file-tool jail, never widen it (issue #1244). The jail does not bind bash, which stays an unsandboxed shell."
            }
        },
        "required": ["message"],
        "additionalProperties": false
    });
    // Dev/CI only: mirrors the feature-gated "echo" entry of `garra_ask`
    // (PR #859) so the full agent can be smoke-tested without an API key.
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
        "garra_agent",
        "Run the GarraIA assistant as a FULL AGENT with tool access (shell, files, git, web) — one-shot, fresh session per call. Unlike garra_ask (LLM-only), this tool can execute real commands and read/write files on the operator's machine. Opt-in: only advertised when GARRAIA_MCP_ENABLE_TOOLS is set on the server process. Returns a `garra.agent.v1` JSON envelope as text content, including a tool_calls summary.",
        Arc::new(schema_map),
    )
}

/// Validate `GarraAgentArgs` bounds. Same error shape as
/// `mcp_server::validate_args` — the MCP host sees it in
/// `CallToolResult` as `invalid_params`.
pub(crate) fn validate_agent_args(args: &GarraAgentArgs) -> Result<(), String> {
    if args.message.trim().is_empty() {
        return Err("message must be non-empty".to_string());
    }
    if args.message.len() > AGENT_MESSAGE_MAX_BYTES {
        return Err(format!(
            "message exceeds 64 KiB cap ({AGENT_MESSAGE_MAX_BYTES} bytes)"
        ));
    }
    if let Some(ts) = args.timeout_secs
        && !(AGENT_TIMEOUT_SECS_MIN..=AGENT_TIMEOUT_SECS_MAX).contains(&ts)
    {
        return Err(format!(
            "timeout_secs out of range [{AGENT_TIMEOUT_SECS_MIN}, {AGENT_TIMEOUT_SECS_MAX}]"
        ));
    }
    if let Some(ref sp) = args.system_prompt
        && sp.len() > AGENT_SYSTEM_PROMPT_MAX_BYTES
    {
        return Err(format!(
            "system_prompt exceeds {AGENT_SYSTEM_PROMPT_MAX_BYTES}-byte cap"
        ));
    }
    Ok(())
}

/// O jail das file tools deste servidor MCP, a partir do
/// `GARRAIA_MCP_ALLOWED_DIRS` do operador (separado por virgula); sem ele, o
/// CWD do processo servidor mais `agent.file_roots`.
///
/// #1244 mudou o fail-open que estava documentado aqui: quando nada resolve, o
/// jail fica **vazio e nega tudo**, em vez de virar `None` = sistema de
/// arquivos inteiro. A justificativa antiga ("o `bash` irrestrito e a fronteira
/// de verdade") explicava por que o cinto era frouxo, nao por que ele podia
/// sumir — e a #1244 e sobre um modelo que le `~/.ssh/id_rsa` sem passar pelo
/// `bash`.
/// Why `dir` is too broad to be a root when the operator named an access
/// level, or `None` when it is acceptable. Least privilege: a root is one
/// workspace, not a volume, a home or a place where credentials live.
///
/// Heuristic on purpose, and it only refuses: `/`, a top-level directory
/// (`/tmp`, `/home`, `/mnt`), a volume or a whole home (`/mnt/x`, `/home/x`),
/// anything that contains the home directory, and the home's dot-directories
/// (`~/.ssh`, `~/.config`, other agents' homes). It cannot know that a longer
/// path still holds every project: that stays the operator's call.
pub(crate) fn raiz_ampla_demais(
    dir: &std::path::Path,
    home: Option<&std::path::Path>,
) -> Option<String> {
    use std::path::Component;
    let partes: Vec<String> = dir
        .components()
        .filter_map(|c| match c {
            Component::Normal(p) => Some(p.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    if !dir.is_absolute() {
        return Some("it is not an absolute path".into());
    }
    if partes.len() < 2 {
        return Some("it is the filesystem root or a top-level directory".into());
    }
    if partes.len() == 2
        && matches!(
            partes[0].as_str(),
            "mnt" | "media" | "home" | "Users" | "run" | "var"
        )
    {
        return Some("it is a whole volume or a whole home directory".into());
    }
    // System trees are never a workspace, at any depth.
    if matches!(
        partes[0].as_str(),
        "etc" | "root" | "proc" | "sys" | "dev" | "boot" | "usr" | "bin" | "sbin" | "lib" | "lib64"
    ) {
        return Some("it is a system directory".into());
    }
    // A dot-directory directly under ANY home (`/home/<user>/.ssh`), whoever the
    // user is and whether or not this process knows its own home.
    if partes.len() >= 3
        && matches!(partes[0].as_str(), "home" | "Users")
        && partes[2].starts_with('.')
    {
        return Some("it is inside a dot-directory of a home (credentials, agent state)".into());
    }
    if let Some(home) = home {
        if home.starts_with(dir) {
            return Some("it contains the home directory".into());
        }
        if let Ok(resto) = dir.strip_prefix(home) {
            let primeiro = resto
                .components()
                .next()
                .map(|c| c.as_os_str().to_string_lossy().into_owned());
            if primeiro.is_some_and(|p| p.starts_with('.')) {
                return Some(
                    "it is inside a dot-directory of the home (credentials, agent state)".into(),
                );
            }
        }
    }
    None
}

/// The roots of an explicit access level: only `GARRAIA_MCP_ALLOWED_DIRS`,
/// each one checked by [`raiz_ampla_demais`]. No implicit CWD and no
/// `agent.file_roots`: the operator names the workspace of this server.
fn file_jail_estrito(
    raw: Option<&str>,
    home: Option<&std::path::Path>,
) -> Result<FileJail, String> {
    let dirs: Vec<&str> = raw
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if dirs.is_empty() {
        return Err(
            "GARRAIA_MCP_ACCESS_LEVEL is set, so GARRAIA_MCP_ALLOWED_DIRS must name the \
             workspace(s) of this server: there is no implicit root"
                .into(),
        );
    }
    for d in &dirs {
        // A root that does not exist is a configuration error, said as one: the
        // jail would silently drop it and deny everything.
        let caminho = std::fs::canonicalize(d).map_err(|_| {
            format!("GARRAIA_MCP_ALLOWED_DIRS entry does not exist or cannot be resolved: {d}")
        })?;
        if let Some(motivo) = raiz_ampla_demais(&caminho, home) {
            return Err(format!(
                "GARRAIA_MCP_ALLOWED_DIRS entry refused: {d} — {motivo}. Give one \
                 workspace per task (a project directory or a dedicated temporary directory)"
            ));
        }
    }
    Ok(FileJail::from_roots(dirs))
}

fn file_jail(config: &AppConfig) -> FileJail {
    if let Ok(raw) = std::env::var("GARRAIA_MCP_ALLOWED_DIRS") {
        let dirs: Vec<&str> = raw
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if !dirs.is_empty() {
            return FileJail::from_roots(dirs);
        }
    }
    FileJail::from_config_roots_plus_cwd(&config.agent.file_roots)
}

/// Confina o `working_dir` — escolhido pelo MODELO, pelo argumento da
/// tool — as raizes do `jail` deste servidor. `Ok(())` significa "pode
/// seguir"; o `Err` e texto de `invalid_params` para o chamador.
///
/// #1244 (auditoria R4, A1): o `working_dir` **vira raiz** das file tools
/// dentro de `FileJail::confine`. Sem esta checagem, `{"working_dir": "/"}`
/// devolve o disco inteiro as file tools — o oposto do fail-closed que o
/// resto da #1244 afirma.
///
/// A regra e a mesma do #1255: o `working_dir` pode **estreitar** o jail ou
/// ficar dentro dele, nunca alargar. `session_dir = None` de proposito: e
/// exatamente o valor que se esta validando, e ele nao pode se autorizar.
/// Jail sem raiz nenhuma recusa aqui tambem (`NoRoots`), que e o mesmo
/// fail-closed das tools.
fn working_dir_dentro_do_jail(jail: &FileJail, dir: &str) -> Result<(), String> {
    let is_dir = std::fs::metadata(dir).map(|m| m.is_dir()).unwrap_or(false);
    if !is_dir {
        return Err(format!(
            "working_dir does not exist or is not a directory: {dir}"
        ));
    }
    if jail.confine(std::path::Path::new(dir), None).is_err() {
        return Err(format!(
            "working_dir is outside this server's file-tool roots: {dir} — it may narrow \
             the jail, never widen it (issue #1244). Allow it by adding the directory to \
             GARRAIA_MCP_ALLOWED_DIRS or to agent.file_roots in config.yml, or by starting \
             the server with its CWD inside it — the CWD is always a root."
        ));
    }
    Ok(())
}

/// MCP handler for `tools/call garra_agent`. Validation errors that are
/// the CALLER's fault (bad `working_dir`, policy violations) come back
/// as `Err` → the dispatcher maps them to `invalid_params`; runtime
/// outcomes (including provider errors and timeouts) come back as the
/// `garra.agent.v1` envelope + `is_ok` flag, packed like the
/// `garra_ask` arm.
pub(crate) async fn handle_agent_call(
    config: &AppConfig,
    policy: &ServerPolicy,
    args: GarraAgentArgs,
    concessao_da_chamada: Option<String>,
) -> Result<(serde_json::Value, bool), String> {
    // GAR-587 parity: apply schema defaults before the policy check.
    let (provider, model) = resolve_overrides(args.provider, args.model);
    let timeout_secs = args
        .timeout_secs
        .unwrap_or_else(|| policy.agent_default_timeout_secs());
    validate_agent_policy(config, policy, &provider, &model, timeout_secs)?;
    // Uma construcao so do jail por chamada: a MESMA instancia valida o
    // `working_dir` e vai para as file tools em `build_tools`. Enquanto
    // eram duas chamadas a `file_jail`, a validacao podia aprovar contra
    // uma regua e as tools operarem com outra sem nenhum teste notar
    // (#1244, rodada 4 I2).
    let jail = if policy.level_is_explicit() {
        // Canonical, like the roots it is compared with: a home that is a symlink
        // would otherwise never match. Without a home the level cannot be honoured.
        let home = std::env::var_os("HOME")
            .map(std::path::PathBuf::from)
            .and_then(|h| std::fs::canonicalize(h).ok());
        if home.is_none() {
            return Err(
                "GARRAIA_MCP_ACCESS_LEVEL is set but HOME is unset or does not resolve: the \
                 root rules cannot be checked, so garra_agent is refused"
                    .into(),
            );
        }
        file_jail_estrito(
            std::env::var("GARRAIA_MCP_ALLOWED_DIRS").ok().as_deref(),
            home.as_deref(),
        )?
    } else {
        file_jail(config)
    };
    if let Some(ref dir) = args.working_dir {
        working_dir_dentro_do_jail(&jail, dir)?;
    }
    let opts = AgentOptions {
        message: args.message,
        provider,
        model,
        timeout_secs,
        system_prompt: args.system_prompt,
        working_dir: args.working_dir,
        nivel: policy.agent_level(),
        concessao_de_uso_unico: concessao_da_chamada.is_some(),
        concessao: concessao_da_chamada.or_else(|| {
            std::env::var("GARRAIA_DELEGATION")
                .ok()
                .filter(|t| !t.trim().is_empty())
        }),
    };
    let outcome: AgentOutcome = agent_oneshot(config, &opts, &jail, "mcp").await;
    let envelope = outcome.to_envelope();
    Ok((envelope, outcome.is_ok()))
}

#[cfg(test)]
mod tests;
