use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[cfg(unix)]
use libc;

use garraia_common::{Error, Result};
use rmcp::ServiceExt;
use rmcp::service::{Peer, RoleClient, RunningService};
use rmcp::transport::TokioChildProcess;
use tokio::process::Command;
use tokio::sync::RwLock;
use tracing::{debug, error, info, warn};

use super::arvore::{self, Dominio, MotivoDoFim};
use super::child_env::{build_child_env, parent_env_pairs};
use super::npx_cache::{self, McpFailureCause};
use super::tool_bridge::McpTool;
use crate::tools::Tool;

/// #1438: quedas e reconexoes para o registro de confiabilidade.
mod observar;

/// Vet an MCP server URL before dialling it.
///
/// `IpScope::AllowPrivate` is deliberate and load-bearing: MCP servers are
/// routinely self-hosted on `http://127.0.0.1:3000` or on the LAN, so blocking
/// private ranges would break the ordinary case. What this does remove is the
/// part that is never a legitimate MCP endpoint — every non-HTTP scheme
/// (`file:`, `gopher:`), link-local (`169.254.169.254`, cloud instance
/// metadata), CGNAT, multicast and the unspecified address.
/// Fetch policy for an MCP server URL.
///
/// `AllowPrivate` is deliberate and load-bearing: MCP servers are routinely
/// self-hosted on `http://127.0.0.1:3000` or on the LAN, so blocking private
/// ranges would break the ordinary case. What it does remove is what is never a
/// legitimate MCP endpoint — every non-HTTP scheme (`file:`, `gopher:`),
/// link-local (`169.254.169.254`, cloud instance metadata), NAT64-embedded
/// versions of those, CGNAT, multicast and the unspecified address.
///
fn mcp_url_policy() -> garraia_common::ssrf::UrlPolicy {
    garraia_common::ssrf::UrlPolicy::http_public(
        Duration::from_secs(30),
        concat!("GarraIA/", env!("CARGO_PKG_VERSION"), " mcp-client"),
    )
    .with_ip_scope(garraia_common::ssrf::IpScope::AllowPrivate)
}

/// Vet an MCP server URL.
///
/// # Known gap: no DNS pinning here
///
/// Every other call site of the shared guard connects through
/// [`garraia_common::ssrf::pinned_client`], which fixes the vetted addresses
/// into the client so `.send()` cannot re-resolve the host — closing the
/// DNS-rebinding window. This one cannot, today: `rmcp` resolves to
/// **reqwest 0.13** while the workspace is on **0.12**, so the two
/// `reqwest::Client` types are unrelated and `StreamableHttpClientTransport::
/// with_client` will not accept ours. The scheme gate and the IP block below
/// still apply; what remains open is an attacker who controls the resolver for
/// a registered MCP host and can flip the answer between this check and the
/// transport\'s own connect.
///
/// Registering an MCP server is an operator action behind admin auth, so the
/// practical exposure is small — but the asymmetry is real and should close
/// when the workspace moves to reqwest 0.13.
// Always compiled, so the tests below run in the default feature set even
// though the only production caller is behind `mcp-http`.
#[cfg_attr(not(feature = "mcp-http"), allow(dead_code))]
pub fn validate_mcp_url(
    url: &str,
) -> std::result::Result<garraia_common::ssrf::VettedUrl, garraia_common::ssrf::SsrfRejection> {
    garraia_common::ssrf::vet_url(url, &mcp_url_policy())
}

/// Cached info about a tool discovered from an MCP server.
#[derive(Debug, Clone)]
pub struct McpToolInfo {
    pub name: String,
    pub description: Option<String>,
    pub input_schema: serde_json::Value,
    /// `annotations.readOnlyHint` do servidor (#1385): leitura declarada.
    pub read_only_hint: Option<bool>,
    /// `annotations.destructiveHint` do servidor (#1385).
    pub destructive_hint: Option<bool>,
}

/// Cached info about a resource from an MCP server.
#[derive(Debug, Clone)]
pub struct McpResourceInfo {
    pub uri: String,
    pub name: String,
    pub description: Option<String>,
    pub mime_type: Option<String>,
}

/// Cached info about a prompt from an MCP server.
#[derive(Debug, Clone)]
pub struct McpPromptInfo {
    pub name: String,
    pub description: Option<String>,
    pub arguments: Vec<McpPromptArgument>,
}

/// A prompt argument definition.
#[derive(Debug, Clone)]
pub struct McpPromptArgument {
    pub name: String,
    pub description: Option<String>,
    pub required: bool,
}

/// Connection parameters for reconnection.
#[derive(Clone)]
enum ConnectionParams {
    Stdio {
        command: String,
        args: Vec<String>,
        env: HashMap<String, String>,
        timeout_secs: u64,
        /// GAR-293: virtual memory cap in MB (Unix only).
        memory_limit_mb: Option<u64>,
        /// #1075 (continuação): `true` faz o filho herdar TODO o ambiente do
        /// gateway. Viaja junto dos parâmetros para que um reconnect não
        /// mude silenciosamente a política escolhida pelo operador.
        inherit_env: bool,
    },
    #[cfg(feature = "mcp-http")]
    Http { url: String, timeout_secs: u64 },
}

/// How long a connection must stay alive before its restart counter is
/// cleared. Without this, resetting on every successful handshake let a
/// crash-looping server restart forever.
const STABILITY_WINDOW: Duration = Duration::from_secs(60);

impl ConnectionParams {
    fn timeout_secs(&self) -> u64 {
        match self {
            ConnectionParams::Stdio { timeout_secs, .. } => *timeout_secs,
            #[cfg(feature = "mcp-http")]
            ConnectionParams::Http { timeout_secs, .. } => *timeout_secs,
        }
    }

    /// `true` quando este servidor e o `@modelcontextprotocol/server-filesystem`.
    /// So nesse servidor o confinamento recusa uma tool fora do mapa em vez de
    /// repassa-la (#1482). HTTP nunca e: o filesystem autoprovisionado e stdio.
    fn e_servidor_filesystem(&self) -> bool {
        match self {
            ConnectionParams::Stdio { command, args, .. } => servidor_e_filesystem(command, args),
            #[cfg(feature = "mcp-http")]
            ConnectionParams::Http { .. } => false,
        }
    }
}

/// GAR-293: Tracks auto-restart history for one MCP server.
#[derive(Clone, Debug)]
struct RestartState {
    /// How many automatic restarts have been attempted since last successful connect.
    count: u32,
    /// When the last restart was attempted.
    last_attempt: Option<Instant>,
    /// Maximum number of restarts before giving up.
    max_restarts: u32,
    /// Base delay (seconds). Actual delay = base * 2^count, capped at 300s.
    base_delay_secs: u64,
}

impl RestartState {
    fn new(max_restarts: u32, base_delay_secs: u64) -> Self {
        Self {
            count: 0,
            last_attempt: None,
            max_restarts,
            base_delay_secs,
        }
    }

    /// Returns `true` when the backoff delay has elapsed and we should retry.
    fn should_retry_now(&self) -> bool {
        if self.count >= self.max_restarts {
            return false;
        }
        match self.last_attempt {
            None => true,
            Some(t) => {
                let delay = self.current_delay_secs();
                t.elapsed() >= Duration::from_secs(delay)
            }
        }
    }

    /// `base * 2^count`, capped at 300s.
    fn current_delay_secs(&self) -> u64 {
        let shift = self.count.min(8); // 2^8 = 256, × 5 = 1280 > 300 → will be capped
        (self.base_delay_secs << shift).min(300)
    }

    fn record_attempt(&mut self) {
        self.last_attempt = Some(Instant::now());
        self.count += 1;
    }

    fn reset(&mut self) {
        self.count = 0;
        self.last_attempt = None;
    }

    fn is_exhausted(&self) -> bool {
        self.count >= self.max_restarts
    }
}

/// A live connection to one MCP server.
struct McpConnection {
    server_name: String,
    service: RunningService<RoleClient, ()>,
    tools: Vec<McpToolInfo>,
    params: ConnectionParams,
    /// GAR-190: tool allowlist — empty means all tools are permitted.
    allowed_tools: Vec<String>,
    /// When this connection was established. Used to decide whether it lived
    /// long enough to count as stable (see `STABILITY_WINDOW`).
    connected_at: Instant,
    /// #1913: a arvore de processos desta conexao. `None` no transporte HTTP,
    /// que nao lanca processo nenhum.
    dominio: Option<Dominio>,
}

impl McpConnection {
    /// #1913: unico caminho de saida de uma conexao. Fecha o transporte (o
    /// encerramento gracioso do rmcp, que para o lider e o grupo dele) e
    /// depois encerra o dominio — quem saiu do grupo, a conferencia de que
    /// nao sobrou nada e o registro de motivo e duracao. Largar a conexao sem
    /// passar por aqui deixaria de fora justamente essa segunda metade.
    async fn encerrar(self, motivo: MotivoDoFim) {
        let McpConnection {
            server_name,
            service,
            dominio,
            ..
        } = self;
        if let Err(e) = service.cancel().await {
            warn!("error cancelling MCP server '{server_name}': {e}");
        }
        if let Some(dominio) = dominio {
            dominio.encerrar(&server_name, motivo).await;
        }
    }

    /// Liveness of the child/transport.
    ///
    /// `RunningService::is_closed()` is NOT usable here: rmcp only flips it in
    /// `close()`/`cancel()`/`waiting()`, so it stays `false` forever when the
    /// child process dies on its own (the serve loop exits with
    /// `QuitReason::Closed` without cancelling the token). That made
    /// `check_and_reconnect` a no-op and reported dead servers as `Running`.
    /// The peer's transport channel is the signal that actually closes when
    /// the serve loop ends.
    fn is_alive(&self) -> bool {
        !self.service.peer().is_transport_closed()
    }
}

/// Issue #1346: what the gateway knows about one configured MCP server,
/// connected or not. Built by [`McpManager::server_statuses`] for
/// `/api/mcp/health` and `/api/diagnostics`; every field is secret-free.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum McpServerState {
    /// Live transport.
    Connected,
    /// In `connections` but the transport died; the health monitor will
    /// retry it.
    Disconnected,
    /// Not connected, automatic retries still left.
    Retrying,
    /// Not connected and `max_restarts` exhausted: only a manual admin
    /// restart brings it back.
    Failed,
}

impl McpServerState {
    /// Stable label used by the HTTP surfaces.
    pub fn as_str(&self) -> &'static str {
        match self {
            McpServerState::Connected => "ok",
            McpServerState::Disconnected => "disconnected",
            McpServerState::Retrying => "retrying",
            McpServerState::Failed => "failed",
        }
    }
}

/// One row of [`McpManager::server_statuses`].
#[derive(Debug, Clone)]
pub struct McpServerStatus {
    pub name: String,
    pub state: McpServerState,
    pub tool_count: usize,
    /// Automatic restarts attempted since the last stable connection.
    pub attempts: u32,
    pub max_restarts: u32,
    /// Classified cause of the last failed connect, if any.
    pub cause: Option<McpFailureCause>,
    /// Short (<= 200 chars) message of the last failed connect. Built by the
    /// gateway from rmcp/io errors, never from the child's stderr.
    pub last_error: Option<String>,
}

/// Last failed connect of one server (issue #1346).
#[derive(Clone, Debug)]
struct FailureRecord {
    cause: McpFailureCause,
    message: String,
}

/// Longest `last_error` exposed by [`McpServerStatus`].
const LAST_ERROR_MAX_CHARS: usize = 200;

/// A failed stdio connect: the error plus what is needed to diagnose it.
struct StdioFailure {
    error: Error,
    /// Classified cause; an `NpxCacheCorrupt` here always has `dir: None`
    /// (see [`McpManager::validated_npx_entry`]).
    cause: McpFailureCause,
    /// `<16 hex>` npx entry name read from stderr — never a path.
    npx_entry: Option<String>,
    /// The environment the child was actually spawned with — the only
    /// source the npm cache root is resolved from.
    child_env: Vec<(String, String)>,
}

/// Manages the lifecycle of MCP server connections.
/// Ver [`McpManager::definir_politica_de_delegacao`].
#[derive(Debug, Clone)]
struct PoliticaDeDelegacao {
    superficie: crate::delegacao::NivelDeAcesso,
    declarados: HashMap<String, crate::delegacao::DeclaracaoDoServidor>,
    /// A chave da instalacao: sela as concessoes de saida e confere o
    /// atestado do destino. Sem ela nenhum servidor comprova nada.
    chave: Option<Vec<u8>>,
}

/// O que [`McpManager::autorizacao_do_servidor`] decidiu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutorizacaoDoServidor {
    /// `None` so sem politica (CLI local do operador).
    pub categoria: Option<crate::delegacao::CategoriaMcp>,
    /// Nivel efetivo do uso.
    pub nivel: crate::delegacao::NivelDeAcesso,
    /// Identidade atestada, destinataria das concessoes. `None` para
    /// servidor `standard`: ele nao recebe concessao.
    pub destinatario: Option<String>,
    /// `write_tools` do operador (so `standard`).
    pub tools_de_escrita: Vec<String>,
}

mod autorizacao;

pub struct McpManager {
    connections: Arc<RwLock<HashMap<String, McpConnection>>>,
    /// #1482: o jail das file tools nativas, para as chamadas MCP de
    /// filesystem passarem pelo MESMO confinamento por sessao
    /// (`mcp::confinamento`). `None` ate o dono do processo entregar um — o
    /// gateway o faz no boot; a CLI local (`garraia mcp call`) nao, e ali ha
    /// um humano no laco. Lock sincrono de proposito: leitura por chamada,
    /// nunca cruza um `await`.
    jail_das_file_tools: Arc<std::sync::RwLock<Option<crate::tools::FileJail>>>,
    /// Autorizacao transitiva (`crate::delegacao`): o nivel da superficie
    /// dona deste manager e o nivel que o operador declarou para cada
    /// servidor. `None` so na CLI local (`garraia mcp call`), onde quem chama
    /// a tool e o operador, nao um modelo; o gateway define no boot. Com a
    /// politica definida, um servidor sem nivel declarado, ou acima do nivel
    /// da superficie, nao entrega tool nenhuma ao runtime e recusa `call_tool`.
    politica_de_delegacao: Arc<std::sync::RwLock<Option<PoliticaDeDelegacao>>>,
    /// O nivel que cada servidor ATESTOU aplicar (`delegacao::TOOL_DE_ATESTADO`),
    /// conferido com a chave da instalacao. Refeito a cada reconexao.
    atestados: Arc<std::sync::RwLock<HashMap<String, crate::delegacao::Atestado>>>,
    /// Impressao digital (descricao + schema) de cada tool de servidor
    /// `standard` no momento em que foi entregue ao runtime pela primeira
    /// vez. Se muda depois, a tool sai (`delegacao::impressao_da_tool`).
    impressoes: Arc<std::sync::RwLock<HashMap<(String, String), String>>>,
    /// GAR-293: per-server restart state (survives connection removal).
    restart_states: Arc<RwLock<HashMap<String, RestartState>>>,
    /// Servers that failed to connect at boot. They never entered
    /// `connections`, so `check_and_reconnect` (which iterates connections)
    /// could never see them and only a manual admin restart recovered them.
    pending: Arc<RwLock<HashMap<String, PendingServer>>>,
    /// #1075 (continuação): servidores cujo `inherit_env=true` já rendeu um
    /// `warn!`. Um servidor que reinicia em loop reconecta com o backoff do
    /// `RestartState`, e um `warn!` por tentativa afogaria o log justamente
    /// quando ele é mais lido — sem, em troca, dizer nada de novo. O primeiro
    /// connect avisa alto; os reconnects registram em `debug!`.
    inherit_env_warned: Arc<RwLock<HashSet<String>>>,
    /// #1346: last failed connect per server, for `server_statuses`.
    failures: Arc<RwLock<HashMap<String, FailureRecord>>>,
    /// #1346: servers whose npx cache entry was already cleared once in this
    /// process. The recovery is one-shot per server; a manual admin restart
    /// (`reset_restart_state`) re-arms it.
    npx_recovered: Arc<RwLock<HashSet<String>>>,
    /// #1346: servers whose "max restarts reached" error was already logged.
    /// Without this, an exhausted server parked in `pending` logged the same
    /// `error!` on every 30s tick, forever.
    exhausted_reported: Arc<RwLock<HashSet<String>>>,
    /// #1438: o registro de confiabilidade (quedas e reconexoes por
    /// servidor). `None` ate o dono do processo entregar um — o gateway
    /// entrega o do `AgentRuntime` no boot. Ver `manager/observar.rs`.
    observabilidade: std::sync::RwLock<Option<Arc<crate::observabilidade::Observabilidade>>>,
}

/// `(name, params, allowed_tools)` for one server needing a (re)connect.
type ReconnectTarget = (String, ConnectionParams, Vec<String>);

/// A configured-but-not-connected server awaiting a retry.
#[derive(Clone)]
struct PendingServer {
    params: ConnectionParams,
    allowed_tools: Vec<String>,
}

impl Default for McpManager {
    fn default() -> Self {
        Self::new()
    }
}

impl McpManager {
    pub fn new() -> Self {
        Self {
            connections: Arc::new(RwLock::new(HashMap::new())),
            jail_das_file_tools: Arc::new(std::sync::RwLock::new(None)),
            politica_de_delegacao: Arc::new(std::sync::RwLock::new(None)),
            atestados: Arc::new(std::sync::RwLock::new(HashMap::new())),
            impressoes: Arc::new(std::sync::RwLock::new(HashMap::new())),
            restart_states: Arc::new(RwLock::new(HashMap::new())),
            pending: Arc::new(RwLock::new(HashMap::new())),
            inherit_env_warned: Arc::new(RwLock::new(HashSet::new())),
            failures: Arc::new(RwLock::new(HashMap::new())),
            npx_recovered: Arc::new(RwLock::new(HashSet::new())),
            exhausted_reported: Arc::new(RwLock::new(HashSet::new())),
            observabilidade: std::sync::RwLock::new(None),
        }
    }

    /// Entrega o jail das file tools para o confinamento das chamadas MCP de
    /// filesystem (#1482). O gateway chama uma vez no boot, com o MESMO jail
    /// que `file_read`/`file_write`/`list_dir` recebem; a partir dai toda
    /// [`McpTool`] deste manager confina `path`/`paths`/`source`/`destination`
    /// ao diretorio da sessao (mais as raizes declaradas).
    pub fn set_jail_das_file_tools(&self, jail: crate::tools::FileJail) {
        match self.jail_das_file_tools.write() {
            Ok(mut slot) => *slot = Some(jail),
            Err(envenenado) => *envenenado.into_inner() = Some(jail),
        }
    }

    /// O jail entregue por [`Self::set_jail_das_file_tools`], se houver.
    pub fn jail_das_file_tools(&self) -> Option<crate::tools::FileJail> {
        match self.jail_das_file_tools.read() {
            Ok(slot) => slot.clone(),
            Err(envenenado) => envenenado.into_inner().clone(),
        }
    }

    /// Record a stdio server that failed to connect at boot so the health
    /// monitor retries it with the same backoff as a crashed connection.
    ///
    /// Note: a server that never completed a handshake has no tool schemas,
    /// so a later successful retry restores slash-commands and the admin API
    /// but not the LLM tool list — `AgentRuntime` is immutable after boot.
    #[allow(clippy::too_many_arguments)]
    pub async fn register_pending_stdio(
        &self,
        name: &str,
        command: &str,
        args: &[String],
        env: &HashMap<String, String>,
        timeout_secs: u64,
        allowed_tools: Vec<String>,
        memory_limit_mb: Option<u64>,
        max_restarts: u32,
        restart_delay_secs: u64,
        inherit_env: bool,
    ) {
        self.pending.write().await.insert(
            name.to_string(),
            PendingServer {
                params: ConnectionParams::Stdio {
                    command: command.to_string(),
                    args: args.to_vec(),
                    env: env.clone(),
                    timeout_secs,
                    memory_limit_mb,
                    inherit_env,
                },
                allowed_tools,
            },
        );
        // The retry loop reads max_restarts/backoff from here.
        self.restart_states
            .write()
            .await
            .entry(name.to_string())
            .or_insert_with(|| RestartState::new(max_restarts, restart_delay_secs));
    }

    /// Issue #1242: the HTTP twin of [`register_pending_stdio`].
    ///
    /// Boot only queued *stdio* failures. An HTTP server configured with a
    /// GAR-190 allowlist whose handshake failed therefore left no trace of
    /// that allowlist anywhere — `connections` never got an entry and
    /// `pending` was skipped — so the first admin restart resolved `None`
    /// and reconnected the server wide open.
    #[cfg(feature = "mcp-http")]
    pub async fn register_pending_http(
        &self,
        name: &str,
        url: &str,
        timeout_secs: u64,
        allowed_tools: Vec<String>,
        max_restarts: u32,
        restart_delay_secs: u64,
    ) {
        self.pending.write().await.insert(
            name.to_string(),
            PendingServer {
                params: ConnectionParams::Http {
                    url: url.to_string(),
                    timeout_secs,
                },
                allowed_tools,
            },
        );
        // The retry loop reads max_restarts/backoff from here.
        self.restart_states
            .write()
            .await
            .entry(name.to_string())
            .or_insert_with(|| RestartState::new(max_restarts, restart_delay_secs));
    }

    /// Connect to an MCP server by spawning a child process.
    ///
    /// `allowed_tools`: GAR-190 tool allowlist. Pass an empty `Vec` to allow all tools.
    /// `memory_limit_mb`: GAR-293 — max virtual memory in MB (Unix only). `None` = no limit.
    /// `max_restarts` / `restart_delay_secs`: GAR-293 backoff config.
    ///
    /// Issue #1346: the child's stderr is captured (forwarded at `debug!`,
    /// tail kept for classification). When the spawn fails because the npx
    /// cache entry of the configured package is corrupt, that single
    /// `<npm cache>/_npx/<16 hex>` directory is removed — after
    /// [`npx_cache::validate_candidate`] — and the connect is retried once.
    /// At most once per server per process.
    #[allow(clippy::too_many_arguments)]
    pub async fn connect(
        &self,
        name: &str,
        command: &str,
        args: &[String],
        env: &HashMap<String, String>,
        timeout_secs: u64,
        allowed_tools: Vec<String>,
        memory_limit_mb: Option<u64>,
        max_restarts: u32,
        restart_delay_secs: u64,
        inherit_env: bool,
    ) -> Result<()> {
        let first = self
            .connect_stdio_once(
                name,
                command,
                args,
                env,
                timeout_secs,
                allowed_tools.clone(),
                memory_limit_mb,
                max_restarts,
                restart_delay_secs,
                inherit_env,
            )
            .await;
        let failure = match first {
            Ok(()) => {
                self.failures.write().await.remove(name);
                return Ok(());
            }
            Err(f) => f,
        };

        let failure = if self
            .try_recover_npx_cache(name, command, args, &failure)
            .await
        {
            match self
                .connect_stdio_once(
                    name,
                    command,
                    args,
                    env,
                    timeout_secs,
                    allowed_tools,
                    memory_limit_mb,
                    max_restarts,
                    restart_delay_secs,
                    inherit_env,
                )
                .await
            {
                Ok(()) => {
                    info!("MCP server '{name}' connected after clearing its npx cache entry");
                    self.failures.write().await.remove(name);
                    return Ok(());
                }
                Err(f) => f,
            }
        } else {
            failure
        };

        let hint = cause_hint(&failure.cause);
        let message = format!("{}{hint}", failure.error);
        let cause = match failure.cause {
            McpFailureCause::NpxCacheCorrupt { .. } => McpFailureCause::NpxCacheCorrupt {
                dir: Self::validated_npx_entry(command, args, &failure).ok(),
            },
            other => other,
        };
        self.record_failure(name, cause, &message).await;
        Err(Error::Mcp(message))
    }

    /// #1346: the npx entry `failure` points at, as a directory the gateway
    /// rebuilt and checked itself: `<npm cache root>/_npx/<hash>`, where the
    /// root comes from the environment the child was spawned with and only the
    /// hash comes from stderr, accepted by [`npx_cache::validate_candidate`].
    /// This is the only path the manager ever deletes and the only one it
    /// reports (review MCP-4): a directory the gateway refused is not shown to
    /// the operator as "the corrupt entry" either.
    fn validated_npx_entry(
        command: &str,
        args: &[String],
        failure: &StdioFailure,
    ) -> std::result::Result<PathBuf, String> {
        let entry = match (&failure.cause, &failure.npx_entry) {
            (McpFailureCause::NpxCacheCorrupt { .. }, Some(entry)) => entry,
            _ => return Err("stderr names no npx cache entry".to_string()),
        };
        if !npx_cache::is_npx_command(command) {
            return Err("the command is not npx".to_string());
        }
        let package = npx_cache::package_from_args(args)
            .ok_or_else(|| "the package could not be read from args".to_string())?;
        let root = npx_cache::npm_cache_root(&failure.child_env, cfg!(windows))
            .ok_or_else(|| "the npm cache root could not be resolved".to_string())?;
        let candidate = root.join("_npx").join(entry);
        npx_cache::validate_candidate(&root, &candidate, &package).map_err(|refusal| {
            format!(
                "refusing npx cache entry {} ({refusal})",
                candidate.display()
            )
        })
    }

    /// #1346: clear the corrupt npx cache entry named by `failure`, when every
    /// guard holds. Returns `true` only when a directory was removed (and the
    /// caller should retry once).
    async fn try_recover_npx_cache(
        &self,
        name: &str,
        command: &str,
        args: &[String],
        failure: &StdioFailure,
    ) -> bool {
        if !matches!(failure.cause, McpFailureCause::NpxCacheCorrupt { .. })
            || failure.npx_entry.is_none()
            || !npx_cache::is_npx_command(command)
        {
            return false;
        }
        // One shot per server per process — armed BEFORE any check, so a
        // refused or failed attempt does not get a second chance either.
        if !self.npx_recovered.write().await.insert(name.to_string()) {
            debug!(server = %name, "npx cache recovery already used for this server");
            return false;
        }
        let target = match Self::validated_npx_entry(command, args, failure) {
            Ok(t) => t,
            Err(why) => {
                warn!(
                    server = %name,
                    "MCP server '{name}': npx cache looks corrupt but not clearing anything: {why}"
                );
                return false;
            }
        };
        match std::fs::remove_dir_all(&target) {
            Ok(()) => {
                warn!(
                    server = %name,
                    "MCP server '{name}': npx cache entry {} was corrupt (missing module); removed it, retrying once",
                    target.display()
                );
                true
            }
            Err(e) => {
                warn!(
                    server = %name,
                    "MCP server '{name}': could not remove corrupt npx cache entry {}: {e}",
                    target.display()
                );
                false
            }
        }
    }

    async fn record_failure(&self, name: &str, cause: McpFailureCause, message: &str) {
        let message: String = message.chars().take(LAST_ERROR_MAX_CHARS).collect();
        self.failures
            .write()
            .await
            .insert(name.to_string(), FailureRecord { cause, message });
    }

    /// One spawn + handshake + tools/list attempt.
    #[allow(clippy::too_many_arguments)]
    async fn connect_stdio_once(
        &self,
        name: &str,
        command: &str,
        args: &[String],
        env: &HashMap<String, String>,
        timeout_secs: u64,
        allowed_tools: Vec<String>,
        memory_limit_mb: Option<u64>,
        max_restarts: u32,
        restart_delay_secs: u64,
        inherit_env: bool,
    ) -> std::result::Result<(), StdioFailure> {
        // On Windows, script wrappers like `npx`, `uvx`, `yarn`, etc. are `.cmd`
        // files that cannot be spawned directly by CreateProcess. We wrap them in
        // `cmd /c <command> [args...]` so the shell resolves the extension.
        #[cfg(windows)]
        let mut cmd = {
            let needs_shell =
                !command.ends_with(".exe") && !std::path::Path::new(command).is_absolute();
            if needs_shell {
                let mut c = Command::new("cmd");
                c.args(["/c", command]).args(args);
                c
            } else {
                let mut c = Command::new(command);
                c.args(args);
                c
            }
        };
        #[cfg(not(windows))]
        let mut cmd = {
            let mut c = Command::new(command);
            c.args(args);
            c
        };

        // #1075 (continuação): até aqui o filho herdava o ambiente INTEIRO do
        // gateway — `GARRAIA_JWT_SECRET`, chaves de provider, passphrase do
        // cofre, tudo que o dotenvy tivesse carregado. Um servidor MCP de
        // terceiro (tipicamente baixado na hora por `npx`) recebia o cofre
        // completo só por ser spawnado. O ambiente agora é construído do zero:
        // allowlist do gateway + o mapa `env` do próprio servidor, que é onde
        // o operador coloca de propósito o que aquele servidor precisa.
        if inherit_env {
            // Primeiro connect avisa alto; reconnects (que num servidor
            // instável vêm às dezenas) caem para `debug!`. O texto NUNCA leva
            // nome nem valor de variável — só o nome do servidor.
            let primeira_vez = self
                .inherit_env_warned
                .write()
                .await
                .insert(name.to_string());
            if primeira_vez {
                warn!(
                    server = %name,
                    "MCP server '{name}': inherit_env=true — o processo filho recebe TODO o ambiente do gateway, \
                     segredos inclusive. Prefira declarar as variáveis necessárias no mapa 'env' deste servidor."
                );
            } else {
                tracing::debug!(
                    server = %name,
                    "MCP server '{name}': reconectando com inherit_env=true (aviso já emitido)"
                );
            }
        }
        cmd.env_clear();
        let child_env = build_child_env(parent_env_pairs(), env, inherit_env);
        for (key, value) in &child_env {
            cmd.env(key, value);
        }

        // Termux (issues #909/#913): on Android an ELF exec goes through the
        // termux-exec shim, and a host that spawns the gateway with a filtered
        // environment strips `LD_PRELOAD` — after which every MCP child that is
        // an npm/pip script dies on its `/usr/bin/...` shebang. Runs after the
        // overlay above and only fires when neither the parent nor the config
        // supplied one, so an explicit `env.LD_PRELOAD` still wins.
        #[cfg(target_os = "android")]
        if let Some(preload) = termux_ld_preload(
            env,
            std::env::var("PREFIX").ok().as_deref(),
            std::env::var("LD_PRELOAD").ok().as_deref(),
            |path| path.exists(),
        ) {
            tracing::debug!(server = %name, "Termux: injecting LD_PRELOAD (termux-exec) into MCP child");
            cmd.env("LD_PRELOAD", preload);
        }

        // GAR-293: apply memory limit on Unix via setrlimit(RLIMIT_AS).
        #[cfg(unix)]
        if let Some(limit_mb) = memory_limit_mb {
            apply_memory_limit(&mut cmd, limit_mb);
        }

        // Containment: children must not outlive an abruptly-killed gateway.
        #[cfg(any(target_os = "linux", target_os = "android"))]
        apply_parent_death_signal(&mut cmd);

        // #1346: stderr is piped, not inherited. Inherited, every failed
        // retry dumped the child's whole Node stack trace into the gateway
        // log, and the manager could not tell what went wrong.
        //
        // #1913: o filho nasce dentro de um dominio (grupo de processos +
        // marcador), para que desconexao, queda e falha de subida derrubem a
        // arvore inteira e nao so o processo que o gateway lancou.
        let marcador = arvore::novo_marcador();
        let (envolto, colheita) = arvore::envolver(cmd, &marcador);
        let (transport, stderr) = match TokioChildProcess::builder(envolto)
            .stderr(Stdio::piped())
            .spawn()
        {
            Ok(pair) => pair,
            Err(e) => {
                return Err(StdioFailure {
                    error: Error::Mcp(format!("failed to spawn MCP server '{name}': {e}")),
                    cause: McpFailureCause::Other,
                    npx_entry: None,
                    child_env,
                });
            }
        };
        let dominio = Dominio::novo(marcador, transport.id(), colheita);
        let drain = stderr.map(|s| npx_cache::spawn_stderr_drain(name, s));

        let service = match tokio::time::timeout(
            Duration::from_secs(timeout_secs),
            ().serve(transport),
        )
        .await
        {
            Ok(Ok(service)) => service,
            Ok(Err(e)) => {
                let error = Error::Mcp(format!("MCP server '{name}' handshake failed: {e}"));
                dominio.encerrar(name, MotivoDoFim::FalhaNaSubida).await;
                let c = classify_after_exit(drain).await;
                return Err(StdioFailure {
                    error,
                    cause: c.cause,
                    npx_entry: c.entry,
                    child_env,
                });
            }
            Err(_) => {
                let error = Error::Mcp(format!(
                    "MCP server '{name}' handshake timed out after {timeout_secs}s"
                ));
                dominio.encerrar(name, MotivoDoFim::FalhaNaSubida).await;
                let c = classify_after_exit(drain).await;
                return Err(StdioFailure {
                    error,
                    cause: c.cause,
                    npx_entry: c.entry,
                    child_env,
                });
            }
        };

        // Discover tools. Timeout mirrors the handshake above: a child that
        // spawns but never answers tools/list must not block gateway startup.
        let listed =
            tokio::time::timeout(Duration::from_secs(timeout_secs), service.list_all_tools()).await;
        let mcp_tools = match listed {
            Ok(Ok(tools)) => tools,
            Ok(Err(e)) => {
                drop(service);
                dominio.encerrar(name, MotivoDoFim::FalhaNaSubida).await;
                let c = classify_after_exit(drain).await;
                return Err(StdioFailure {
                    error: Error::Mcp(format!("failed to list tools from '{name}': {e}")),
                    cause: c.cause,
                    npx_entry: c.entry,
                    child_env,
                });
            }
            Err(_) => {
                drop(service);
                dominio.encerrar(name, MotivoDoFim::FalhaNaSubida).await;
                let c = classify_after_exit(drain).await;
                return Err(StdioFailure {
                    error: Error::Mcp(format!(
                        "MCP server '{name}' tools/list timed out after {timeout_secs}s"
                    )),
                    cause: c.cause,
                    npx_entry: c.entry,
                    child_env,
                });
            }
        };

        let tools: Vec<McpToolInfo> = mcp_tools
            .into_iter()
            .map(|t| McpToolInfo {
                name: t.name.to_string(),
                description: t.description.map(|d| d.to_string()),
                input_schema: serde_json::to_value(&*t.input_schema).unwrap_or_default(),
                read_only_hint: t.annotations.as_ref().and_then(|a| a.read_only_hint),
                destructive_hint: t.annotations.as_ref().and_then(|a| a.destructive_hint),
            })
            .collect();

        info!(
            "MCP server '{name}' connected: {} tool(s) discovered",
            tools.len()
        );
        for tool in &tools {
            info!("  -> {name}.{}", tool.name);
        }

        // GAR-190: log which tools are blocked by the allowlist
        if !allowed_tools.is_empty() {
            let blocked: Vec<&str> = tools
                .iter()
                .filter(|t| !allowed_tools.contains(&t.name))
                .map(|t| t.name.as_str())
                .collect();
            if !blocked.is_empty() {
                info!(
                    "MCP server '{name}': allowlist active — {} tool(s) blocked: {:?}",
                    blocked.len(),
                    blocked
                );
            }
        }

        let conn = McpConnection {
            server_name: name.to_string(),
            service,
            tools,
            params: ConnectionParams::Stdio {
                command: command.to_string(),
                args: args.to_vec(),
                env: env.clone(),
                timeout_secs,
                memory_limit_mb,
                inherit_env,
            },
            allowed_tools,
            connected_at: Instant::now(),
            dominio: Some(dominio),
        };

        // #1913: um `connect` sobre um nome ja conectado troca a conexao; a
        // antiga sai pelo mesmo caminho de qualquer outra.
        let anterior = self
            .connections
            .write()
            .await
            .insert(name.to_string(), conn);
        if let Some(anterior) = anterior {
            anterior.encerrar(MotivoDoFim::Troca).await;
        }
        self.pending.write().await.remove(name);

        // GAR-293: the restart counter is NOT reset on successful connect. A server
        // that handshakes and then dies seconds later would clear it every
        // cycle, making `max_restarts` unreachable and the crash loop
        // infinite. The reset happens in `check_and_reconnect` once the
        // connection survives `STABILITY_WINDOW`.
        self.restart_states
            .write()
            .await
            .entry(name.to_string())
            .or_insert_with(|| RestartState::new(max_restarts, restart_delay_secs));

        Ok(())
    }

    /// Connect to an MCP server via HTTP (Streamable HTTP transport).
    ///
    /// The URL is vetted here, at the terminal sink, rather than at each call
    /// site: three paths reach this function — `admin_create_mcp` +
    /// `/admin/api/mcp/{id}/restart`, the boot-time connect in
    /// `bootstrap::mod`, and the background reconnect loop below — and the URL
    /// is *stored* in `mcp.json` between them, so a value can be edited out of
    /// band after any front-door check. Validating here covers all three and
    /// re-validates on every reconnect. CodeQL: `rust/request-forgery` (9.1).
    ///
    /// Like the stdio [`Self::connect`], every outcome updates the failure
    /// record behind `server_statuses`: a failure overwrites it, a success
    /// clears it (review MCP-2/MCP-6 — it used to be written once and kept
    /// forever, so health showed the first error of the process).
    #[cfg(feature = "mcp-http")]
    pub async fn connect_http(
        &self,
        name: &str,
        url: &str,
        timeout_secs: u64,
        allowed_tools: Vec<String>,
        max_restarts: u32,
        restart_delay_secs: u64,
    ) -> Result<()> {
        let result = self
            .connect_http_once(
                name,
                url,
                timeout_secs,
                allowed_tools,
                max_restarts,
                restart_delay_secs,
            )
            .await;
        self.settle_http_result(name, &result).await;
        result
    }

    /// Record (or clear) the failure of one HTTP connect attempt.
    #[cfg(feature = "mcp-http")]
    async fn settle_http_result(&self, name: &str, result: &Result<()>) {
        match result {
            Ok(()) => {
                self.failures.write().await.remove(name);
            }
            Err(e) => {
                self.record_failure(name, McpFailureCause::Other, &e.to_string())
                    .await;
            }
        }
    }

    #[cfg(feature = "mcp-http")]
    async fn connect_http_once(
        &self,
        name: &str,
        url: &str,
        timeout_secs: u64,
        allowed_tools: Vec<String>,
        max_restarts: u32,
        restart_delay_secs: u64,
    ) -> Result<()> {
        use rmcp::transport::StreamableHttpClientTransport;

        // Scheme gate + IP block. NOT pinned — see `validate_mcp_url` for why
        // the reqwest version split prevents it here.
        let vetted = validate_mcp_url(url)
            .map_err(|e| Error::Mcp(format!("MCP server '{name}' has an unusable url: {e}")))?;

        let transport = StreamableHttpClientTransport::from_uri(vetted.url.as_str());

        let service = tokio::time::timeout(Duration::from_secs(timeout_secs), ().serve(transport))
            .await
            .map_err(|_| {
                Error::Mcp(format!(
                    "MCP server '{name}' HTTP handshake timed out after {timeout_secs}s"
                ))
            })?
            .map_err(|e| Error::Mcp(format!("MCP server '{name}' HTTP handshake failed: {e}")))?;

        // Same tools/list timeout as the stdio path above.
        let mcp_tools =
            tokio::time::timeout(Duration::from_secs(timeout_secs), service.list_all_tools())
                .await
                .map_err(|_| {
                    Error::Mcp(format!(
                        "MCP server '{name}' tools/list timed out after {timeout_secs}s"
                    ))
                })?
                .map_err(|e| Error::Mcp(format!("failed to list tools from '{name}': {e}")))?;

        let tools: Vec<McpToolInfo> = mcp_tools
            .into_iter()
            .map(|t| McpToolInfo {
                name: t.name.to_string(),
                description: t.description.map(|d| d.to_string()),
                input_schema: serde_json::to_value(&*t.input_schema).unwrap_or_default(),
                read_only_hint: t.annotations.as_ref().and_then(|a| a.read_only_hint),
                destructive_hint: t.annotations.as_ref().and_then(|a| a.destructive_hint),
            })
            .collect();

        info!(
            "MCP server '{name}' connected via HTTP: {} tool(s) discovered",
            tools.len()
        );

        let conn = McpConnection {
            server_name: name.to_string(),
            service,
            tools,
            params: ConnectionParams::Http {
                url: url.to_string(),
                timeout_secs,
            },
            allowed_tools,
            connected_at: Instant::now(),
            dominio: None,
        };

        // #1913: um `connect` sobre um nome ja conectado troca a conexao; a
        // antiga sai pelo mesmo caminho de qualquer outra.
        let anterior = self
            .connections
            .write()
            .await
            .insert(name.to_string(), conn);
        if let Some(anterior) = anterior {
            anterior.encerrar(MotivoDoFim::Troca).await;
        }
        self.pending.write().await.remove(name);

        // GAR-293: the restart counter is NOT reset on successful HTTP connect. A server
        // that handshakes and then dies seconds later would clear it every
        // cycle, making `max_restarts` unreachable and the crash loop
        // infinite. The reset happens in `check_and_reconnect` once the
        // connection survives `STABILITY_WINDOW`.
        self.restart_states
            .write()
            .await
            .entry(name.to_string())
            .or_insert_with(|| RestartState::new(max_restarts, restart_delay_secs));

        Ok(())
    }

    /// GAR-293: Reset the restart counter for a server (called on manual admin restart).
    pub async fn reset_restart_state(&self, name: &str) {
        if let Some(state) = self.restart_states.write().await.get_mut(name) {
            state.reset();
            info!("MCP server '{name}' restart counter reset (manual restart)");
        }
        // #1346: a manual restart re-arms the one-shot npx recovery and the
        // one-shot "exhausted" error.
        self.npx_recovered.write().await.remove(name);
        self.exhausted_reported.write().await.remove(name);
    }

    /// Issue #1262: fully forget a server so the health monitor cannot
    /// resurrect it after an admin `DELETE`.
    ///
    /// `disconnect` drops the *live* connection, but a server that never
    /// connected (or whose restart parked it in `pending`) still has an entry
    /// there — and `check_and_reconnect` turns every `pending` entry into a
    /// reconnect target. A deleted server whose credentials were already
    /// purged from the vault would therefore come back from `pending` with the
    /// **env already resolved from the old vault contents**, making "delete and
    /// revoke" not revoke. `restart_states` holds the backoff counter that
    /// gates those retries, so it has to go too — otherwise the next
    /// `register_pending_*` under the same name inherits a stale budget.
    ///
    /// Call this **before** removing the server from the registry, so a
    /// failure to persist `mcp.json` cannot leave the manager holding a
    /// resurrectable entry for a name the registry no longer knows.
    pub async fn forget(&self, name: &str) {
        let pending = self.pending.write().await.remove(name).is_some();
        let restart = self.restart_states.write().await.remove(name).is_some();
        self.failures.write().await.remove(name);
        self.npx_recovered.write().await.remove(name);
        self.exhausted_reported.write().await.remove(name);
        if pending || restart {
            info!(
                pending_cleared = pending,
                restart_state_cleared = restart,
                "MCP server '{name}' forgotten by admin delete — health monitor will not resurrect it"
            );
        }
    }

    /// GAR-190 / issue #1242: the tool allowlist currently in force for `name`.
    ///
    /// The `Option` is load-bearing and must not be flattened at the call
    /// site: `None` means the manager has never heard of this server, while
    /// `Some(vec![])` means it is known and was configured *without* an
    /// allowlist — which `is_tool_allowed` reads as "allow every discovered
    /// tool". Anything that tears a connection down and builds it back up has
    /// to capture this **before** `disconnect`, because `disconnect` drops the
    /// `McpConnection` that is the only place the allowlist lives.
    ///
    /// Falls back to `pending` so a server that never completed its boot
    /// handshake still reports the allowlist it was registered with, instead
    /// of coming back from a manual restart wide open.
    pub async fn allowed_tools_for(&self, name: &str) -> Option<Vec<String>> {
        {
            let conns = self.connections.read().await;
            if let Some(conn) = conns.get(name) {
                return Some(conn.allowed_tools.clone());
            }
        }
        let pending = self.pending.read().await;
        pending.get(name).map(|p| p.allowed_tools.clone())
    }

    /// Disconnect a specific MCP server.
    pub async fn disconnect(&self, name: &str) {
        // O guard de escrita e solto antes do `encerrar`, que aguarda.
        let removida = self.connections.write().await.remove(name);
        if let Some(conn) = removida {
            info!("disconnecting MCP server '{name}'");
            conn.encerrar(MotivoDoFim::Desconexao).await;
        }
    }

    /// Disconnect all MCP servers, concurrently.
    ///
    /// Sequential cancellation made shutdown cost the sum of every server's
    /// drain time; one slow server delayed all the others. The caller is
    /// still expected to bound this with a timeout.
    pub async fn disconnect_all(&self) {
        let conns: HashMap<String, McpConnection> =
            std::mem::take(&mut *self.connections.write().await);
        self.pending.write().await.clear();
        let cancels = conns.into_iter().map(|(name, conn)| async move {
            info!("disconnecting MCP server '{name}'");
            conn.encerrar(MotivoDoFim::Encerramento).await;
        });
        futures::future::join_all(cancels).await;
    }

    /// Clone the current peer for a server, releasing the connections lock
    /// before the caller awaits anything on it.
    ///
    /// Every RPC path must resolve the peer through here: a reconnect swaps
    /// the whole `McpConnection`, so any `Peer` captured earlier talks to a
    /// dead transport.
    pub(crate) async fn peer_for(&self, name: &str) -> Option<Peer<RoleClient>> {
        let conns = self.connections.read().await;
        let conn = conns.get(name)?;
        if !conn.is_alive() {
            return None;
        }
        Some(conn.service.peer().clone())
    }

    /// Like [`Self::peer_for`], but also returns the server's configured
    /// timeout and reports "not connected" as an error. Used by the
    /// resource/prompt RPCs, which previously awaited with no timeout at all
    /// while holding the connections read lock.
    async fn peer_and_timeout(&self, name: &str) -> Result<(Peer<RoleClient>, Duration)> {
        let conns = self.connections.read().await;
        let conn = conns
            .get(name)
            .ok_or_else(|| Error::Mcp(format!("MCP server '{name}' not connected")))?;
        Ok((
            conn.service.peer().clone(),
            Duration::from_secs(conn.params.timeout_secs()),
        ))
    }

    /// Create `Tool` trait objects for all tools from a specific server.
    ///
    /// GAR-190: If the connection has a non-empty `allowed_tools` list, only tools
    /// whose names appear in that list are returned. Unknown names in the allowlist
    /// are silently ignored (the tool simply wasn't discovered by this server).
    pub async fn take_tools(self: &Arc<Self>, name: &str, timeout: Duration) -> Vec<Box<dyn Tool>> {
        // As tools sao (re)tomadas no boot e a cada reconexao: o atestado de
        // uma conexao anterior nao vale para esta.
        if let Ok(mut a) = self.atestados.write() {
            a.remove(name);
        }
        let Some(autorizacao) = self.autorizacao_do_servidor(name).await else {
            if self.connections.read().await.contains_key(name) {
                warn!(
                    server = %name,
                    "MCP server '{name}': nenhuma tool registrada. No mcp.json: `kind: standard` \
                     com `allowed_tools` (e `trust_local_process: true` se for um programa local); \
                     ou `kind: agent`/`execution` com `delegation_level`, para um servidor que \
                     comprova que aplica concessoes"
                );
            }
            return Vec::new();
        };
        let (infos, autorizadas, e_filesystem, nome_servidor) = {
            let conns = self.connections.read().await;
            let Some(conn) = conns.get(name) else {
                return Vec::new();
            };
            (
                conn.tools.clone(),
                conn.allowed_tools.clone(),
                conn.params.e_servidor_filesystem(),
                conn.server_name.clone(),
            )
        };
        let mut tools: Vec<Box<dyn Tool>> = Vec::new();
        for t in &infos {
            let entra = if self.tem_politica_de_delegacao() {
                self.tool_autorizada(name, &autorizacao, t, &autorizadas, e_filesystem)
                    .await
            } else {
                is_tool_allowed(&autorizadas, &t.name)
            };
            if !entra {
                continue;
            }
            tools.push(Box::new(McpTool::new(
                Arc::clone(self),
                &nome_servidor,
                t.name.clone(),
                t.description.clone(),
                t.input_schema.clone(),
                timeout,
                (t.read_only_hint, t.destructive_hint),
                e_filesystem,
            )) as Box<dyn Tool>);
        }
        tools
    }

    /// Build `Tool` trait objects for **every** connected server, each with its
    /// own configured timeout.
    ///
    /// Issue #924: `take_tools` needs a timeout the caller has to know, which
    /// is why the boot path was the only place that ever called it — nothing
    /// else had the per-server config at hand. This reads the timeout from the
    /// live connection, so any caller can resync without carrying config
    /// around. Together with `AgentRuntime::replace_mcp_tools` it makes the
    /// manager the single source of truth for the MCP half of the tool list.
    pub async fn tools_by_server(self: &Arc<Self>) -> Vec<(String, Vec<Box<dyn Tool>>)> {
        let names: Vec<(String, Duration)> = {
            let conns = self.connections.read().await;
            conns
                .iter()
                .map(|(name, conn)| {
                    (
                        name.clone(),
                        Duration::from_secs(conn.params.timeout_secs()),
                    )
                })
                .collect()
        };

        let mut out = Vec::with_capacity(names.len());
        for (name, timeout) in names {
            out.push((name.clone(), self.take_tools(&name, timeout).await));
        }
        out
    }

    /// List all connected servers with their tool counts.
    pub async fn list_servers(&self) -> Vec<(String, usize, bool)> {
        let conns = self.connections.read().await;
        conns
            .iter()
            .map(|(name, conn)| (name.clone(), conn.tools.len(), conn.is_alive()))
            .collect()
    }

    /// Issue #1346: every server the manager knows about — connected ones and
    /// the ones parked in `pending` (boot failures, exhausted restarts), which
    /// [`Self::list_servers`] never shows. Sorted by name.
    pub async fn server_statuses(&self) -> Vec<McpServerStatus> {
        let states = self.restart_states.read().await.clone();
        let failures = self.failures.read().await.clone();
        let restart_of = |name: &str| {
            states
                .get(name)
                .map(|s| (s.count, s.max_restarts, s.is_exhausted()))
                .unwrap_or((0, 5, false))
        };
        let mut out: Vec<McpServerStatus> = Vec::new();
        {
            let conns = self.connections.read().await;
            for (name, conn) in conns.iter() {
                let (attempts, max_restarts, exhausted) = restart_of(name);
                let state = if conn.is_alive() {
                    McpServerState::Connected
                } else if exhausted {
                    McpServerState::Failed
                } else {
                    McpServerState::Disconnected
                };
                let failure = (state != McpServerState::Connected)
                    .then(|| failures.get(name))
                    .flatten();
                out.push(McpServerStatus {
                    name: name.clone(),
                    state,
                    tool_count: conn.tools.len(),
                    attempts,
                    max_restarts,
                    cause: failure.map(|f| f.cause.clone()),
                    last_error: failure.map(|f| f.message.clone()),
                });
            }
        }
        {
            let pending = self.pending.read().await;
            for name in pending.keys() {
                if out.iter().any(|s| &s.name == name) {
                    continue;
                }
                let (attempts, max_restarts, exhausted) = restart_of(name);
                let failure = failures.get(name);
                out.push(McpServerStatus {
                    name: name.clone(),
                    state: if exhausted {
                        McpServerState::Failed
                    } else {
                        McpServerState::Retrying
                    },
                    tool_count: 0,
                    attempts,
                    max_restarts,
                    cause: failure.map(|f| f.cause.clone()),
                    last_error: failure.map(|f| f.message.clone()),
                });
            }
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        out
    }

    /// Get tool info for a specific server.
    ///
    /// GAR-190: allowlist-blocked tools are filtered out, exactly like
    /// `take_tools` and `call_tool`. This used to return the raw discovery
    /// list, which made the admin restart response's `tool_count` (issue
    /// #1242) and the MCP slash-command registry advertise tools that every
    /// execution path would then refuse.
    pub async fn tool_info(&self, name: &str) -> Vec<McpToolInfo> {
        let conns = self.connections.read().await;
        conns
            .get(name)
            .map(|c| {
                c.tools
                    .iter()
                    .filter(|t| is_tool_allowed(&c.allowed_tools, &t.name))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }

    /// List resources from a specific MCP server.
    pub async fn list_resources(&self, name: &str) -> Result<Vec<McpResourceInfo>> {
        let (peer, timeout) = self.peer_and_timeout(name).await?;

        let resources = tokio::time::timeout(timeout, peer.list_all_resources())
            .await
            .map_err(|_| {
                Error::Mcp(format!(
                    "MCP server '{name}' resources/list timed out after {timeout:?}"
                ))
            })?
            .map_err(|e| Error::Mcp(format!("failed to list resources from '{name}': {e}")))?;

        Ok(resources
            .into_iter()
            .map(|r| McpResourceInfo {
                uri: r.uri.to_string(),
                name: r.name.to_string(),
                description: r.description.as_deref().map(|d| d.to_string()),
                mime_type: r.mime_type.as_deref().map(|m| m.to_string()),
            })
            .collect())
    }

    /// Read a specific resource from an MCP server.
    pub async fn read_resource(&self, name: &str, uri: &str) -> Result<String> {
        let (peer, timeout) = self.peer_and_timeout(name).await?;

        let params = rmcp::model::ReadResourceRequestParams::new(uri.to_string());

        let result = tokio::time::timeout(timeout, peer.read_resource(params))
            .await
            .map_err(|_| {
                Error::Mcp(format!(
                    "MCP server '{name}' resources/read timed out after {timeout:?}"
                ))
            })?
            .map_err(|e| {
                Error::Mcp(format!(
                    "failed to read resource '{uri}' from '{name}': {e}"
                ))
            })?;

        let text_parts: Vec<String> = result
            .contents
            .into_iter()
            .filter_map(|c| match c {
                rmcp::model::ResourceContents::TextResourceContents { text, .. } => Some(text),
                _ => None,
            })
            .collect();

        Ok(text_parts.join("\n"))
    }

    /// List prompts from a specific MCP server.
    pub async fn list_prompts(&self, name: &str) -> Result<Vec<McpPromptInfo>> {
        let (peer, timeout) = self.peer_and_timeout(name).await?;

        let prompts = tokio::time::timeout(timeout, peer.list_all_prompts())
            .await
            .map_err(|_| {
                Error::Mcp(format!(
                    "MCP server '{name}' prompts/list timed out after {timeout:?}"
                ))
            })?
            .map_err(|e| Error::Mcp(format!("failed to list prompts from '{name}': {e}")))?;

        Ok(prompts
            .into_iter()
            .map(|p| McpPromptInfo {
                name: p.name.to_string(),
                description: p.description.map(|d| d.to_string()),
                arguments: p
                    .arguments
                    .unwrap_or_default()
                    .into_iter()
                    .map(|a| McpPromptArgument {
                        name: a.name.to_string(),
                        description: a.description.map(|d| d.to_string()),
                        required: a.required.unwrap_or(false),
                    })
                    .collect(),
            })
            .collect())
    }

    /// Get a specific prompt with arguments from an MCP server.
    pub async fn get_prompt(
        &self,
        name: &str,
        prompt_name: &str,
        args: Option<serde_json::Map<String, serde_json::Value>>,
    ) -> Result<Vec<String>> {
        let (peer, timeout) = self.peer_and_timeout(name).await?;

        let mut params = rmcp::model::GetPromptRequestParams::new(prompt_name.to_string());
        if let Some(a) = args {
            params = params.with_arguments(a);
        }

        let result = tokio::time::timeout(timeout, peer.get_prompt(params))
            .await
            .map_err(|_| {
                Error::Mcp(format!(
                    "MCP server '{name}' prompts/get timed out after {timeout:?}"
                ))
            })?
            .map_err(|e| {
                Error::Mcp(format!(
                    "failed to get prompt '{prompt_name}' from '{name}': {e}"
                ))
            })?;

        let messages: Vec<String> = result
            .messages
            .into_iter()
            .map(|m| {
                // rmcp 2.2 (spec MCP 2025-11-25) dissolveu os enums específicos
                // de prompt: `PromptMessageRole` virou o `Role` compartilhado e
                // `PromptMessageContent` virou o `ContentBlock` unificado.
                // `Role` é intencionalmente exaustivo (User/Assistant), então
                // não leva braço curinga; `ContentBlock` é `#[non_exhaustive]`
                // e leva.
                let role = match m.role {
                    rmcp::model::Role::User => "user",
                    rmcp::model::Role::Assistant => "assistant",
                };
                let text = match m.content {
                    rmcp::model::ContentBlock::Text(text_content) => text_content.text,
                    _ => "(non-text content)".to_string(),
                };
                format!("[{role}] {text}")
            })
            .collect();

        Ok(messages)
    }

    /// List all prompts from all connected MCP servers.
    ///
    /// Silently skips servers that don't support the prompts capability or return errors.
    /// Returns `(server_name, prompts)` pairs, omitting servers with no prompts.
    pub async fn list_all_prompts(&self) -> Vec<(String, Vec<McpPromptInfo>)> {
        let server_names: Vec<String> = {
            let conns = self.connections.read().await;
            conns.keys().cloned().collect()
        };

        let mut result = Vec::new();
        for name in server_names {
            match self.list_prompts(&name).await {
                Ok(prompts) if !prompts.is_empty() => result.push((name, prompts)),
                _ => {}
            }
        }
        result
    }

    /// Spawn a background health monitor that detects dead transports and
    /// reconnects with exponential backoff. It does not send MCP `ping`s —
    /// liveness comes from `McpConnection::is_alive`.
    pub fn spawn_health_monitor(self: &Arc<Self>) {
        self.spawn_health_monitor_with_runtime(None);
    }

    /// Health monitor that also keeps an `AgentRuntime`'s MCP tool inventory
    /// in sync after every reconnect pass (issue #924).
    ///
    /// Reconnecting repopulated `connections` and nothing else: the runtime's
    /// tool list was written once at boot and then frozen inside an `Arc`, so
    /// a server that came back had tools the LLM could not see. Passing the
    /// runtime here means recovery is complete instead of half-done.
    pub fn spawn_health_monitor_with_runtime(
        self: &Arc<Self>,
        runtime: Option<Arc<crate::AgentRuntime>>,
    ) {
        let manager = Arc::clone(self);
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(30));
            // Default Burst would fire catch-up ticks back-to-back if one
            // check ever ran long; we want steady spacing.
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                interval.tick().await;
                manager.check_and_reconnect().await;
                if let Some(rt) = runtime.as_ref() {
                    rt.sync_mcp_tools(&manager).await;
                }
            }
        });
    }

    /// Call a specific tool on a specific MCP server.
    ///
    /// # Arguments
    /// * `server_name` - Name of the MCP server
    /// * `tool_name` - Name of the tool to call
    /// * `arguments` - Arguments to pass to the tool
    ///
    /// # Returns
    /// The tool's output as a string, or an error
    pub async fn call_tool(
        self: &Arc<Self>,
        server_name: &str,
        tool_name: &str,
        arguments: std::collections::HashMap<String, serde_json::Value>,
    ) -> std::result::Result<String, String> {
        use crate::tools::{Tool, ToolContext};

        if self.autorizacao_do_servidor(server_name).await.is_none()
            || tool_name == crate::delegacao::TOOL_DE_ATESTADO
        {
            return Err(format!(
                "MCP server '{server_name}' is not authorized on this surface"
            ));
        }

        // Resolve everything we need under the guard, then DROP it: the
        // execution below awaits an RPC, and holding `connections.read()`
        // across it lets one slow server block the write-fair lock for the
        // whole subsystem (reconnects included).
        let (tool_info, timeout_secs, e_filesystem) = {
            let conns = self.connections.read().await;
            let conn = match conns.get(server_name) {
                Some(c) => c,
                None => return Err(format!("MCP server '{}' not found", server_name)),
            };

            // Find the tool in the connection's tool list
            let tool_info =
                match conn.tools.iter().find(|t| {
                    t.name == tool_name || t.name == format!("{}.{}", server_name, tool_name)
                }) {
                    Some(t) => t.clone(),
                    None => {
                        return Err(format!(
                            "Tool '{}' not found on server '{}'",
                            tool_name, server_name
                        ));
                    }
                };

            // GAR-190: the allowlist must bind this path too — `take_tools`
            // filters what the LLM sees, but call_tool (admin API / slash
            // commands) used to dispatch any discovered tool regardless.
            if !is_tool_allowed(&conn.allowed_tools, &tool_info.name) {
                return Err(format!(
                    "Tool '{}' on server '{}' is blocked by the allowed_tools allowlist",
                    tool_info.name, server_name
                ));
            }

            (
                tool_info,
                conn.params.timeout_secs(),
                conn.params.e_servidor_filesystem(),
            )
        };

        // The tool resolves the current peer itself at execution time.
        let tool = McpTool::new(
            Arc::clone(self),
            server_name,
            tool_info.name.clone(),
            tool_info.description.clone(),
            tool_info.input_schema.clone(),
            Duration::from_secs(timeout_secs),
            (tool_info.read_only_hint, tool_info.destructive_hint),
            e_filesystem,
        );

        // Execute the tool
        let context = ToolContext {
            session_id: "mcp_command".to_string(),
            user_id: None,
            is_heartbeat: false,
            approval: crate::tools::approval::ToolApproval::None,
            working_dir: None,
            project_id: None,
        };

        let input = serde_json::Value::Object(arguments.into_iter().collect());
        let output = tool
            .execute(&context, input)
            .await
            .map_err(|e| e.to_string())?;

        Ok(output.content)
    }

    /// Run one health-monitor pass immediately.
    ///
    /// Exposed so lifecycle tests can drive the sweep deterministically
    /// instead of sleeping through the 30s interval.
    pub async fn health_tick(&self) {
        self.check_and_reconnect().await;
    }

    /// Whether a server currently has a live transport.
    pub async fn is_connected(&self, name: &str) -> bool {
        self.connections
            .read()
            .await
            .get(name)
            .map(|c| c.is_alive())
            .unwrap_or(false)
    }

    /// GAR-293: Check all connections and attempt reconnect with exponential backoff.
    async fn check_and_reconnect(&self) {
        let (to_reconnect, stable): (Vec<ReconnectTarget>, Vec<String>) = {
            let conns = self.connections.read().await;
            // #1438: vivo/morto de cada transporte; o registro conta a queda
            // na transicao, e nao a cada tick de backoff.
            self.observar_transportes(conns.iter().map(|(n, c)| (n.as_str(), c.is_alive())));
            let dead = conns
                .iter()
                .filter(|(_, conn)| !conn.is_alive())
                .map(|(name, conn)| {
                    (
                        name.clone(),
                        conn.params.clone(),
                        conn.allowed_tools.clone(),
                    )
                })
                .collect();
            let stable = conns
                .iter()
                .filter(|(_, conn)| {
                    conn.is_alive() && conn.connected_at.elapsed() >= STABILITY_WINDOW
                })
                .map(|(name, _)| name.clone())
                .collect();
            (dead, stable)
        };

        // #1913: o dominio de uma conexao morta e encerrado assim que ela e
        // vista morta, e nao so quando for trocada — com os restarts
        // esgotados ela nunca e trocada, e quem saiu do grupo do servidor
        // ficaria de pe para sempre.
        // Em paralelo: cada encerramento pode gastar o teto de conferencia, e
        // N servidores mortos nao podem atrasar o tick N vezes isso.
        let mut dominios = Vec::new();
        {
            let mut conns = self.connections.write().await;
            for (name, _, _) in &to_reconnect {
                if let Some(dominio) = conns.get_mut(name).and_then(|c| c.dominio.take()) {
                    dominios.push((name.clone(), dominio));
                }
            }
        }
        futures::future::join_all(dominios.into_iter().map(|(name, dominio)| async move {
            dominio.encerrar(&name, MotivoDoFim::Queda).await;
        }))
        .await;

        // Boot failures live in `pending`, never in `connections`.
        let mut to_reconnect: Vec<ReconnectTarget> = to_reconnect;
        {
            let pending = self.pending.read().await;
            for (name, p) in pending.iter() {
                to_reconnect.push((name.clone(), p.params.clone(), p.allowed_tools.clone()));
            }
        }

        // Only a connection that actually stayed up counts as a recovery.
        if !stable.is_empty() {
            let mut states = self.restart_states.write().await;
            for name in stable {
                if let Some(state) = states.get_mut(&name)
                    && state.count > 0
                {
                    info!(
                        "MCP server '{name}' stable for {}s — restart counter reset",
                        STABILITY_WINDOW.as_secs()
                    );
                    state.reset();
                }
            }
        }

        for (name, params, allowed_tools) in to_reconnect {
            // Check restart state before attempting reconnect.
            let (should_retry, attempt_num, max_restarts) = {
                let mut states = self.restart_states.write().await;
                let state = states.entry(name.clone()).or_insert_with(|| {
                    RestartState::new(5, 5) // safe defaults if missing
                });

                if state.is_exhausted() {
                    // #1346: logged ONCE, on the transition. Every later tick
                    // is silent; `reset_restart_state` (manual restart) and
                    // `forget` re-arm it.
                    let first_time = self.exhausted_reported.write().await.insert(name.clone());
                    if first_time {
                        let cause = self
                            .failures
                            .read()
                            .await
                            .get(&name)
                            .map(|f| f.cause.as_str())
                            .unwrap_or("other");
                        error!(
                            server = %name,
                            cause,
                            "MCP server '{name}' failed {} time(s) — max restarts ({}) reached (cause: {cause}). \
                             Automatic retries stopped. Fix the cause (row `mcp.servers` of GET /api/diagnostics), \
                             then restart it with POST /admin/api/mcp/{name}/restart or restart `{}`.",
                            state.count,
                            state.max_restarts,
                            garraia_common::executavel::nome()
                        );
                    }
                    (false, state.count, state.max_restarts)
                } else if !state.should_retry_now() {
                    let delay = state.current_delay_secs();
                    debug!(
                        "MCP server '{name}' waiting for backoff delay ({delay}s) before retry \
                         (attempt {}/{})",
                        state.count + 1,
                        state.max_restarts
                    );
                    (false, state.count, state.max_restarts)
                } else {
                    let attempt = state.count + 1;
                    let max = state.max_restarts;
                    state.record_attempt();
                    (true, attempt, max)
                }
            };

            if !should_retry {
                continue;
            }

            info!(
                "MCP server '{name}' connection lost — restart attempt {attempt_num}/{max_restarts}"
            );

            // Remove stale connection before reconnecting. #1913: a conexao
            // morta sai por `encerrar` — o servidor que caiu pode ter deixado
            // descendentes vivos, e a reconexao nao pode empilhar outra
            // arvore por cima deles.
            let morta = self.connections.write().await.remove(&name);
            if let Some(morta) = morta {
                morta.encerrar(MotivoDoFim::Queda).await;
            }

            let result = match &params {
                ConnectionParams::Stdio {
                    command,
                    args,
                    env,
                    timeout_secs,
                    memory_limit_mb,
                    inherit_env,
                } => {
                    // Fetch max_restarts / restart_delay from saved state.
                    let (mr, rd) = {
                        let states = self.restart_states.read().await;
                        states
                            .get(&name)
                            .map(|s| (s.max_restarts, s.base_delay_secs))
                            .unwrap_or((5, 5))
                    };
                    self.connect(
                        &name,
                        command,
                        args,
                        env,
                        *timeout_secs,
                        allowed_tools,
                        *memory_limit_mb,
                        mr,
                        rd,
                        *inherit_env,
                    )
                    .await
                }
                #[cfg(feature = "mcp-http")]
                ConnectionParams::Http { url, timeout_secs } => {
                    let (mr, rd) = {
                        let states = self.restart_states.read().await;
                        states
                            .get(&name)
                            .map(|s| (s.max_restarts, s.base_delay_secs))
                            .unwrap_or((5, 5))
                    };
                    self.connect_http(&name, url, *timeout_secs, allowed_tools, mr, rd)
                        .await
                }
            };

            self.observar_reconexao(&name, result.is_ok());
            match result {
                Ok(()) => {
                    self.exhausted_reported.write().await.remove(&name);
                    info!("MCP server '{name}' reconnected successfully (attempt {attempt_num})");
                    // The counter is cleared only after STABILITY_WINDOW, at
                    // the top of a later tick — a handshake alone is not
                    // evidence that the server stopped crash-looping.
                }
                Err(e) => {
                    // Both `connect` and `connect_http` already recorded this
                    // failure (with its classified cause, for stdio).
                    warn!("MCP server '{name}' reconnect attempt {attempt_num} failed: {e}");
                }
            }
        }
    }
}

/// #1346: wait (bounded) for the child's stderr to reach EOF, then classify
/// its tail. The child is killed when its transport drops, so EOF normally
/// comes within milliseconds; a grandchild holding the pipe open only costs
/// the timeout.
async fn classify_after_exit(
    drain: Option<(npx_cache::SharedTail, tokio::task::JoinHandle<()>)>,
) -> npx_cache::NpxClassification {
    let Some((tail, mut handle)) = drain else {
        return npx_cache::NpxClassification {
            cause: McpFailureCause::Other,
            entry: None,
        };
    };
    let _ = tokio::time::timeout(Duration::from_secs(2), &mut handle).await;
    npx_cache::classify_npx_failure(&npx_cache::tail_snapshot(&tail))
}

/// Short suffix appended to a failed connect's error message. It names the
/// cause only — never a path: this text ends up in `last_error` on the
/// auth-free `/api/mcp/health`, and the operator's home directory has no
/// business there (review MCP-1). The validated entry, when there is one,
/// travels in [`McpFailureCause::npx_dir`] for `/api/diagnostics`.
fn cause_hint(cause: &McpFailureCause) -> &'static str {
    match cause {
        McpFailureCause::NpxCacheCorrupt { .. } => " (cause: npx cache entry is corrupt)",
        McpFailureCause::DiskFull => " (cause: disk full, ENOSPC)",
        McpFailureCause::Other => "",
    }
}

/// GAR-190: single source of truth for the `allowed_tools` allowlist,
/// shared by `take_tools` (LLM registration) and `call_tool` (admin API /
/// slash commands). Empty allowlist = every discovered tool is allowed.
fn is_tool_allowed(allowed: &[String], tool_name: &str) -> bool {
    allowed.is_empty() || allowed.iter().any(|t| t == tool_name)
}

/// #1482: este `command`/`args` sobe o `@modelcontextprotocol/server-filesystem`?
///
/// Dois jeitos legitimos de rodar o pacote: `npx -y <pacote>[@versao] <raizes>`
/// (o autoprovisionamento) ou o binario global `mcp-server-filesystem` que o
/// pacote instala. So quando a resposta e `true` o confinamento recusa uma tool
/// fora do mapa (ver [`confinamento::confinar_argumentos`]); num servidor
/// qualquer uma tool desconhecida nao e de filesystem e passa. A deteccao
/// espelha a do `versao_do_filesystem_efetivo` do gateway (npx + pacote, ou o
/// binario fora do npx).
fn servidor_e_filesystem(command: &str, args: &[String]) -> bool {
    if npx_cache::is_npx_command(command)
        && npx_cache::package_from_args(args).as_deref()
            == Some(super::confinamento::PACOTE_FILESYSTEM)
    {
        return true;
    }
    Path::new(command)
        .file_stem()
        .and_then(|s| s.to_str())
        .is_some_and(|b| b.eq_ignore_ascii_case("mcp-server-filesystem"))
}

/// Path of the termux-exec shim, relative to `$PREFIX`.
///
/// Only ever read on Android; kept out of `cfg` so the decision function below
/// stays compilable — and therefore testable — on every host CI runs on.
const TERMUX_EXEC_LIB: &str = "lib/libtermux-exec.so";

/// Decide the `LD_PRELOAD` an MCP child needs to exec inside Termux.
///
/// On Android an ELF exec only resolves correctly through the termux-exec
/// shim. A host that spawns the gateway with a filtered environment (`env -i
/// PATH=… HOME=…`, which is good security hygiene) drops `LD_PRELOAD`, and
/// from there every MCP child that is an npm/pip script fails on its
/// `/usr/bin/env node` shebang — the path Termux does not have (issue #913).
///
/// Pure on purpose: every input is a parameter, including the existence probe,
/// so the whole decision table is asserted in unit tests on a Linux runner.
///
/// Returns `None` — i.e. changes nothing — whenever:
/// * the server's own config sets `LD_PRELOAD` (the operator always wins), or
/// * the gateway process already inherited a non-empty `LD_PRELOAD`, or
/// * `$PREFIX` does not look like a Termux sandbox, or
/// * the shim is not actually installed (`pkg install termux-exec`).
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn termux_ld_preload<F>(
    server_env: &HashMap<String, String>,
    prefix: Option<&str>,
    inherited_ld_preload: Option<&str>,
    lib_exists: F,
) -> Option<String>
where
    F: Fn(&Path) -> bool,
{
    if server_env.contains_key("LD_PRELOAD") {
        return None;
    }
    if inherited_ld_preload.is_some_and(|v| !v.is_empty()) {
        return None;
    }
    // Same heuristic as `install.sh:detect_platform` and
    // `garraia-cli::doctor::detect_termux` — kept in lockstep deliberately.
    let prefix = prefix.filter(|p| p.contains("com.termux"))?;
    // `LD_PRELOAD` e um caminho POSIX lido pelo loader do Android, nunca pelo
    // host: montado com `/` literal, e nao com `Path::join`, que num host
    // Windows poria `\` e quebraria a tabela de decisao que os testes
    // afirmam em qualquer runner (#1697). Em Linux/Android a string e identica
    // (o `trim` cobre um `$PREFIX` com barra final, que o `join` colapsava).
    let lib = format!("{}/{TERMUX_EXEC_LIB}", prefix.trim_end_matches('/'));
    lib_exists(Path::new(&lib)).then_some(lib)
}

/// Ask the kernel to signal the child when its parent (the gateway) dies.
///
/// Without this, `kill -9` on the gateway — or any exit that skips the
/// graceful shutdown path — leaves every MCP child running with no parent to
/// reap it. Other platforms rely on the shutdown path.
///
/// Android is listed explicitly because `target_os = "android"` is NOT covered
/// by `target_os = "linux"` in Rust, even though bionic exposes the same
/// `prctl(PR_SET_PDEATHSIG)`. Without the extra arm every MCP child spawned
/// inside Termux was orphaned when the gateway died (issue #913).
#[cfg(any(target_os = "linux", target_os = "android"))]
fn apply_parent_death_signal(cmd: &mut Command) {
    // SAFETY: `prctl` is async-signal-safe and only affects the child.
    unsafe {
        cmd.pre_exec(|| {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
            Ok(())
        });
    }
}

/// GAR-293: Apply a virtual-memory limit to a child process (Unix only).
///
/// Uses `setrlimit(RLIMIT_AS, limit_mb * 1024 * 1024)` before exec.
/// If the process exceeds the limit the kernel delivers SIGSEGV / ENOMEM.
#[cfg(unix)]
fn apply_memory_limit(cmd: &mut Command, limit_mb: u64) {
    let limit_bytes = limit_mb.saturating_mul(1024 * 1024);
    // SAFETY: `setrlimit` is async-signal-safe and only affects the child.
    unsafe {
        cmd.pre_exec(move || {
            let rlim = libc::rlimit {
                rlim_cur: limit_bytes,
                rlim_max: limit_bytes,
            };
            // Ignore errors — we don't want the spawn to fail just because
            // the limit couldn't be set (e.g. already above hard limit).
            let _ = libc::setrlimit(libc::RLIMIT_AS, &rlim);
            Ok(())
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{TERMUX_EXEC_LIB, termux_ld_preload};
    use std::collections::HashMap;

    const TERMUX_PREFIX: &str = "/data/data/com.termux/files/usr";

    fn server_env(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect()
    }

    /// The whole point of the injection: inside Termux, with the shim
    /// installed and nothing else asking for a preload, MCP children get one.
    #[test]
    fn termux_ld_preload_injects_the_shim_when_nothing_else_set_it() {
        let got = termux_ld_preload(&server_env(&[]), Some(TERMUX_PREFIX), None, |_| true);
        assert_eq!(got, Some(format!("{TERMUX_PREFIX}/{TERMUX_EXEC_LIB}")));
    }

    /// An empty inherited value is not a preload — Termux hosts that export
    /// `LD_PRELOAD=` would otherwise silently opt out of the fix.
    #[test]
    fn termux_ld_preload_treats_an_empty_inherited_value_as_unset() {
        let got = termux_ld_preload(&server_env(&[]), Some(TERMUX_PREFIX), Some(""), |_| true);
        assert!(got.is_some());
    }

    /// The operator always wins: an explicit `env.LD_PRELOAD` on the server
    /// config is never second-guessed, even inside Termux.
    #[test]
    fn termux_ld_preload_never_overrides_the_server_config() {
        let env = server_env(&[("LD_PRELOAD", "/custom/lib.so")]);
        let got = termux_ld_preload(&env, Some(TERMUX_PREFIX), None, |_| true);
        assert_eq!(got, None);
    }

    /// Same for a preload the gateway itself was started with — appending to
    /// it is the caller's decision, not ours.
    #[test]
    fn termux_ld_preload_never_overrides_an_inherited_value() {
        let got = termux_ld_preload(
            &server_env(&[]),
            Some(TERMUX_PREFIX),
            Some("/other/lib.so"),
            |_| true,
        );
        assert_eq!(got, None);
    }

    /// Off Termux nothing is injected, whatever the platform reports.
    #[test]
    fn termux_ld_preload_is_inert_outside_termux() {
        for prefix in [None, Some("/usr"), Some("/home/me/.local")] {
            let got = termux_ld_preload(&server_env(&[]), prefix, None, |_| true);
            assert_eq!(got, None, "prefix {prefix:?} must not trigger injection");
        }
    }

    /// `pkg install termux-exec` is a prerequisite, not an assumption:
    /// pointing `LD_PRELOAD` at a file that is not there buys nothing and
    /// makes the child's failure harder to read.
    #[test]
    fn termux_ld_preload_requires_the_shim_to_exist() {
        let got = termux_ld_preload(&server_env(&[]), Some(TERMUX_PREFIX), None, |_| false);
        assert_eq!(got, None);
    }

    /// The probe is handed the full path so a caller cannot accidentally test
    /// `$PREFIX` itself for existence.
    #[test]
    fn termux_ld_preload_probes_the_full_shim_path() {
        let seen = std::cell::RefCell::new(Vec::new());
        let _ = termux_ld_preload(&server_env(&[]), Some(TERMUX_PREFIX), None, |p| {
            seen.borrow_mut().push(p.display().to_string());
            true
        });
        assert_eq!(
            seen.into_inner(),
            vec![format!("{TERMUX_PREFIX}/{TERMUX_EXEC_LIB}")]
        );
    }

    #[test]
    fn validate_mcp_url_allows_local_servers() {
        // Self-hosted MCP on loopback or the LAN is the ordinary case and must
        // keep working — this is what stops the guard from being a regression.
        //
        // Literal IPs only, on purpose: `vet_url` resolves the host, so a
        // hostname here would make the test depend on the runner having DNS.
        for url in [
            "http://127.0.0.1:3000/mcp",
            "http://192.168.1.10:8080/mcp",
            "https://10.1.2.3:8443/mcp",
            "http://[::1]:3000/mcp",
        ] {
            assert!(validate_mcp_url(url).is_ok(), "{url} should be allowed");
        }
    }

    #[test]
    fn validate_mcp_url_rejects_metadata_and_bad_schemes() {
        for url in [
            "http://169.254.169.254/latest/meta-data/",
            "http://[fe80::1]/mcp",
            "file:///etc/passwd",
            "gopher://evil.test/_x",
            "not a url",
            // NAT64-embedded metadata: only blocked once the guard knows the
            // 64:ff9b::/96 prefix.
            "http://[64:ff9b::169.254.169.254]/mcp",
        ] {
            assert!(validate_mcp_url(url).is_err(), "{url} should be rejected");
        }
    }

    /// #1482: `servidor_e_filesystem` reconhece o
    /// `@modelcontextprotocol/server-filesystem` — e so ele — para o jail
    /// fail-closed. Table-driven, roda no CI sem E2E (nao sobe servidor).
    #[test]
    fn servidor_e_filesystem_reconhece_o_pacote_e_so_ele() {
        use super::servidor_e_filesystem;
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let fs = "@modelcontextprotocol/server-filesystem";

        // npx + pacote, nas formas que o provisionamento e o usuario escrevem.
        assert!(servidor_e_filesystem(
            "npx",
            &a(&["-y", &format!("{fs}@2.0.0"), "/r"])
        ));
        assert!(servidor_e_filesystem(
            "npx",
            &a(&["--yes", "-p", fs, "mcp-server-filesystem"])
        ));
        assert!(servidor_e_filesystem("npx.cmd", &a(&["-y", fs, "/r"])));
        assert!(servidor_e_filesystem(
            "/usr/local/bin/npx",
            &a(&["-y", &format!("{fs}@2.0.0"), "/r"])
        ));

        // Binario global instalado pelo pacote, com e sem extensao, e com path.
        assert!(servidor_e_filesystem("mcp-server-filesystem", &[]));
        assert!(servidor_e_filesystem("mcp-server-filesystem.exe", &[]));
        assert!(servidor_e_filesystem("/opt/bin/mcp-server-filesystem", &[]));

        // Outro pacote npx, comando qualquer, ou nome parecido: NAO e o fs.
        assert!(!servidor_e_filesystem(
            "npx",
            &a(&["-y", "@modelcontextprotocol/server-github"])
        ));
        assert!(!servidor_e_filesystem(
            "python3",
            &a(&["servidor.py", "/r"])
        ));
        assert!(!servidor_e_filesystem("node", &a(&["meu-server.js"])));
        assert!(!servidor_e_filesystem(
            "npx",
            &a(&["-y", "@modelcontextprotocol/server-filesystem-x"])
        ));
    }

    /// Conexao HTTP nunca e o servidor filesystem (ele e stdio): o jail nao
    /// liga o fail-closed para ela.
    #[cfg(feature = "mcp-http")]
    #[test]
    fn servidor_filesystem_via_http_e_sempre_false() {
        use super::ConnectionParams;
        let http = ConnectionParams::Http {
            url: "https://exemplo.test/mcp".to_string(),
            timeout_secs: 30,
        };
        assert!(!http.e_servidor_filesystem());
    }

    use super::{RestartState, is_tool_allowed, validate_mcp_url};

    /// Com a politica definida, um servidor que nao esta conectado, nao foi
    /// classificado ou nao existe nao entrega tool, nao recebe concessao e
    /// recusa `call_tool`. Sem politica (CLI local, quem chama e o operador)
    /// nada muda. O comportamento com servidores de verdade esta em
    /// `tests/mcp_delegacao.rs` e `tests/mcp_interoperabilidade.rs`.
    #[tokio::test]
    async fn sem_classificacao_ou_sem_conexao_nada_e_autorizado() {
        use crate::delegacao::{DeclaracaoDoServidor, NivelDeAcesso as N};
        use std::collections::HashMap;
        let sem_politica = std::sync::Arc::new(super::McpManager::new());
        assert!(
            sem_politica
                .autorizacao_do_servidor("qualquer")
                .await
                .is_some()
        );
        assert_eq!(
            sem_politica
                .concessao_para_chamada("hera", "s", None, std::time::Duration::from_secs(5))
                .await,
            Ok(None)
        );

        let m = std::sync::Arc::new(super::McpManager::new());
        m.definir_politica_de_delegacao(
            N::ExecucaoRestrita,
            HashMap::from([(
                "docs".to_string(),
                DeclaracaoDoServidor {
                    categoria: Some("standard".into()),
                    ..Default::default()
                },
            )]),
            None,
        );
        for nome in ["docs", "hera", "acrescentado-depois-pelo-admin"] {
            assert_eq!(m.autorizacao_do_servidor(nome).await, None, "{nome}");
            assert!(
                m.take_tools(nome, std::time::Duration::from_secs(1))
                    .await
                    .is_empty(),
                "{nome}"
            );
            assert!(
                m.concessao_para_chamada(nome, "s", None, std::time::Duration::from_secs(5))
                    .await
                    .is_err(),
                "{nome}"
            );
            let erro = m
                .call_tool(nome, "qualquer", HashMap::new())
                .await
                .expect_err("chamada devia ser recusada");
            assert!(erro.contains("not authorized"), "{nome}: {erro}");
        }
    }

    /// Review MCP-2/MCP-6: every HTTP connect updates the failure record —
    /// a second failure with a different message replaces the first, and a
    /// successful connect clears it. It used to be written once (by the
    /// health monitor, only when absent) and never cleared, so health kept
    /// showing the first error of the process.
    #[cfg(feature = "mcp-http")]
    #[tokio::test]
    async fn http_failure_record_follows_the_latest_attempt() {
        let m = super::McpManager::new();
        let first = m
            .connect_http("h", "gopher://127.0.0.1/mcp", 1, vec![], 5, 1)
            .await
            .expect_err("bad scheme");
        let second = m
            .connect_http("h", "http://169.254.169.254/mcp", 1, vec![], 5, 1)
            .await
            .expect_err("metadata address");
        assert_ne!(first.to_string(), second.to_string());
        let recorded = m
            .failures
            .read()
            .await
            .get("h")
            .map(|f| f.message.clone())
            .expect("the failure is recorded by connect_http itself");
        let want: String = second
            .to_string()
            .chars()
            .take(super::LAST_ERROR_MAX_CHARS)
            .collect();
        assert_eq!(recorded, want, "the latest failure wins");

        m.settle_http_result("h", &Ok(())).await;
        assert!(
            m.failures.read().await.get("h").is_none(),
            "a successful connect clears the record"
        );
    }

    #[test]
    fn empty_allowlist_allows_everything() {
        assert!(is_tool_allowed(&[], "read_file"));
        assert!(is_tool_allowed(&[], "anything"));
    }

    #[test]
    fn restart_backoff_doubles_and_caps_at_300s() {
        let mut st = RestartState::new(10, 5);
        assert_eq!(st.current_delay_secs(), 5);
        st.record_attempt();
        assert_eq!(st.current_delay_secs(), 10);
        st.record_attempt();
        assert_eq!(st.current_delay_secs(), 20);
        for _ in 0..8 {
            st.record_attempt();
        }
        assert_eq!(st.current_delay_secs(), 300, "delay must saturate at 300s");
    }

    #[test]
    fn restart_state_exhausts_after_max_restarts() {
        let mut st = RestartState::new(3, 1);
        assert!(st.should_retry_now(), "first attempt is immediate");
        for _ in 0..3 {
            st.record_attempt();
        }
        assert!(st.is_exhausted());
        assert!(
            !st.should_retry_now(),
            "an exhausted server must not be retried automatically"
        );
    }

    /// The counter is only cleared explicitly (after STABILITY_WINDOW), never
    /// by a bare handshake — otherwise a server that connects and dies two
    /// seconds later restarts forever without ever reaching max_restarts.
    #[test]
    fn reset_clears_counter_so_flapping_needs_a_stability_window() {
        let mut st = RestartState::new(3, 1);
        st.record_attempt();
        st.record_attempt();
        assert_eq!(st.count, 2);
        st.reset();
        assert_eq!(st.count, 0);
        assert!(!st.is_exhausted());
        assert!(st.should_retry_now());
    }

    #[test]
    fn allowlist_matches_bare_tool_name_only() {
        let allowed = vec!["read_file".to_string()];
        assert!(is_tool_allowed(&allowed, "read_file"));
        assert!(!is_tool_allowed(&allowed, "write_file"));
        // Namespaced form is not what the allowlist stores.
        assert!(!is_tool_allowed(&allowed, "filesystem.read_file"));
    }
}
