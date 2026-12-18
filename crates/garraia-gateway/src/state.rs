use std::sync::Arc;
use std::sync::atomic::AtomicUsize;
use std::time::{Duration, Instant};

use dashmap::DashMap;
use garraia_agents::exec_context::ExecContext;
use garraia_agents::modes::{AgentMode, ModeProfile};
use garraia_agents::{AgentRuntime, ChatMessage};
use garraia_auth::{
    AppPool, InternalProvider, JwtIssuer, LoginPool, SessionStore as AuthSessionStore, SignupPool,
};
use garraia_channels::{ChannelRegistry, CommandRegistry};
use garraia_config::{AppConfig, AuthConfig};
use garraia_db::{ChatSessionManager, SessionStore};
use garraia_security::{Allowlist, PairingManager};
use secrecy::SecretString;
use std::sync::RwLock;
use tokio::sync::{Mutex, watch};
use tracing::{info, warn};
use uuid::Uuid;

/// How long a disconnected session is kept for resume.
const SESSION_TTL: Duration = Duration::from_secs(3600); // 1 hour
/// How often the cleanup task runs.
const CLEANUP_INTERVAL: Duration = Duration::from_secs(300); // 5 minutes

/// O canal com que a superficie REST de sessoes (`/api/sessions/*`) grava as
/// dela: e o que `send_message`/`session_history` passam a
/// [`AppState::hydrate_session_history`] e a [`AppState::persist_turn`], e a
/// `source` do token que `POST /api/sessions` emite.
pub const CANAL_DA_API: &str = "api";

/// O tenant de toda sessao que a superficie REST cria: `POST /api/sessions`
/// passa por [`AppState::create_session`], que usa o de
/// [`AppState::create_session_with_id`].
pub(crate) const TENANT_DA_API: &str = "default";

/// O que [`AppState::sessao_da_api`] encontrou.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessaoDaApi {
    /// Ja estava em memoria, e so foi tocada pelas superficies locais do
    /// operador ([`SUPERFICIES_LOCAIS`]).
    EmMemoria,
    /// Estava so no `sessions.db`, gravada so pela superficie REST, e voltou
    /// para a memoria.
    Readotada,
    /// Nao existe; existe mas e de outra superficie — canal com humano do
    /// outro lado, mobile —, em memoria ou no disco (#1462); ou foi encerrada
    /// pelo `DELETE`: em todos os casos, o mesmo `404` de id desconhecido.
    NaoEncontrada,
}

/// Se tudo o que o banco guarda desta sessao e o que a superficie REST
/// grava — a condicao para a rota REST readota-la do disco.
///
/// A superficie REST grava: a linha com canal [`CANAL_DA_API`] no tenant
/// [`TENANT_DA_API`] (`create_token` e a hidratacao), token com `source`
/// [`CANAL_DA_API`], e turnos com `metadata.channel_id` [`CANAL_DA_API`]. Ela
/// **nunca** grava chave do Chat Sync (`chat_session_keys`): chave e sinal de
/// que um canal externo mapeou a sessao, e basta uma, de qualquer fonte, para
/// recusar.
///
/// Todas as marcas, e nao so `sessions.channel_id`: ele e do ultimo a gravar,
/// e uma leitura REST de uma sessao do Telegram que estava em memoria ja o
/// reescreve para `api`. As mensagens, as chaves e os tokens guardam quem
/// veio antes. Metadado de mensagem ilegivel recusa: nao da para dizer quem a
/// gravou, e na duvida a sessao fica onde esta. Mensagem **sem** canal no
/// metadado (a da tarefa agendada, que grava o metadado da sessao) nao conta
/// nem a favor nem contra: o canal dela e o da linha, ja conferido.
pub fn sessao_so_da_api(s: &garraia_db::SessionSurfaces) -> bool {
    s.channel_id == CANAL_DA_API
        && s.tenant_id == TENANT_DA_API
        && !s.unreadable_message_metadata
        && s.key_sources.is_empty()
        && s.token_sources
            .iter()
            .chain(&s.message_channels)
            .all(|superficie| superficie == CANAL_DA_API)
}

/// Se a rota REST pode readotar esta sessao do disco: [`sessao_so_da_api`] e
/// **nao encerrada** pelo `DELETE /api/sessions/{id}`.
///
/// O `DELETE` revoga os tokens, e revogar so esvazia `session_tokens`: sem
/// mais nada, a linha de uma sessao encerrada ficava identica a de uma sessao
/// REST viva, e a readocao servia o historico inteiro de uma sessao que o
/// dono tinha fechado. A marca de logout
/// ([`garraia_db::SessionStore::mark_api_logout`]) e o que as separa. Metadado
/// da linha ilegivel recusa tambem: dele nao da para dizer se ha a marca, e na
/// duvida a sessao fica fechada.
pub fn sessao_readotavel_pela_api(s: &garraia_db::SessionSurfaces) -> bool {
    sessao_so_da_api(s) && !s.api_logout && !s.unreadable_session_metadata
}

/// As superficies **locais do operador** — as unicas que um `session_id`
/// escolhido pelo cliente pode alcancar (#1462).
///
/// `X-Session-Id` em `/v1/chat/completions` e o `{id}` de
/// `POST /api/sessions/{id}/messages` sao valores que quem chama inventa. Os
/// ids de canal sao adivinhaveis por construcao (`whatsapp-linked-<numero>`,
/// `telegram-<chat>`), e a sessao do mobile deriva do `sub` do JWT: alcancar
/// qualquer uma delas por id e ler a conversa de outra pessoa para dentro do
/// proprio request e gravar o proprio turno na conversa dela. As quatro aqui
/// sao as superficies sem humano de terceiro do outro lado — o REST, o VS
/// Code, o chat web e o overlay do desktop —, que compartilham sessao entre
/// si por desenho (o operador continua no VS Code o que comecou no console).
pub const SUPERFICIES_LOCAIS: &[&str] = &[
    CANAL_DA_API,
    "vscode",
    crate::approval_scope::CANAL_WEB,
    crate::approval_scope::CANAL_PARROT,
];

/// `superficie` esta em [`SUPERFICIES_LOCAIS`]?
///
/// Compara o nome **antes do primeiro `:`**: `POST /api/sessions` com
/// `agent_id` etiqueta a sessao em memoria como `api:<agent>` (`api.rs`,
/// `projects_handler.rs`), e essa etiqueta e a mesma superficie REST — uma
/// comparacao exata recusava a sessao para o proprio chamador (achado da
/// revisao independente da PR #1468). O corte nao alarga nada: um
/// `telegram:<id>` continua sendo `telegram`, e fechado.
pub fn superficie_e_local(superficie: &str) -> bool {
    let base = superficie.split(':').next().unwrap_or(superficie);
    SUPERFICIES_LOCAIS.contains(&base)
}

/// Uma sessao gravada no `sessions.db` pode ser alcancada por um id que o
/// cliente escolheu (#1462)?
///
/// Mesma leitura de marcas de [`sessao_so_da_api`], com a allowlist de
/// [`SUPERFICIES_LOCAIS`] no lugar de "so `api`": toda superficie que ja tocou
/// a sessao — a linha, os tokens, as mensagens — tem de ser local, e nenhuma
/// chave do Chat Sync pode existir (chave e sinal de canal externo). Metadado
/// ilegivel recusa: sem saber quem gravou, a sessao fica fechada.
pub fn sessao_alcancavel_por_id_do_cliente(s: &garraia_db::SessionSurfaces) -> bool {
    superficie_e_local(&s.channel_id)
        && !s.unreadable_session_metadata
        && !s.unreadable_message_metadata
        && s.key_sources.is_empty()
        && s.token_sources
            .iter()
            .chain(&s.message_channels)
            .all(|superficie| superficie_e_local(superficie))
}

/// A sessao **em memoria** so foi tocada por [`SUPERFICIES_LOCAIS`] (#1462)?
///
/// A leitura em memoria de [`sessao_alcancavel_por_id_do_cliente`]:
/// `channel_id` e o ultimo a gravar e `canais_dos_turnos` guarda todos os que
/// ja atenderam um turno — basta um de fora para a sessao ser de outra
/// pessoa. Sessao recem-criada (sem canal ainda) e local: vai nascer da
/// superficie de quem chama.
pub fn sessao_em_memoria_e_local(s: &SessionState) -> bool {
    s.channel_id.as_deref().is_none_or(superficie_e_local)
        && s.canais_dos_turnos
            .iter()
            .all(|canal| superficie_e_local(canal))
}

/// O que o `sessions.db` guarda de uma sessao, no formato do historico em
/// memoria: o ultimo resumo (GAR-208) como mensagem de sistema, e depois os
/// ultimos 100 turnos `user`/`assistant`.
///
/// E o que [`AppState::hydrate_session_history`] carrega na primeira
/// hidratacao e o que [`AppState::historico_de_qualquer_sessao`] le para o
/// operador sem hidratar. Erro de leitura vira aviso e lista vazia, como a
/// hidratacao sempre fez.
fn historico_gravado(guard: &SessionStore, session_id: &str) -> Vec<ChatMessage> {
    let mut historico = Vec::new();
    // GAR-208: prepend latest summary (if any) as a System message so the
    // LLM has context about turns that fall outside the sliding window.
    if let Ok(Some((summary_text, _))) = guard.get_latest_session_summary(session_id) {
        historico.push(ChatMessage {
            role: garraia_agents::ChatRole::System,
            content: garraia_agents::MessagePart::Text(format!(
                "[Conversation summary up to this point]\n{summary_text}"
            )),
        });
    }

    match guard.load_recent_messages(session_id, 100) {
        Ok(messages) => {
            let recent = messages
                .into_iter()
                .filter_map(|m| match m.direction.as_str() {
                    "user" => Some(ChatMessage {
                        role: garraia_agents::ChatRole::User,
                        content: garraia_agents::MessagePart::Text(m.content),
                    }),
                    "assistant" => Some(ChatMessage {
                        role: garraia_agents::ChatRole::Assistant,
                        content: garraia_agents::MessagePart::Text(m.content),
                    }),
                    _ => None,
                });
            historico.extend(recent);
        }
        Err(e) => {
            warn!("failed to load session history for {session_id}: {e}");
        }
    }
    historico
}

/// Shared application state accessible from all request handlers.
pub struct AppState {
    pub config: AppConfig,
    /// #2033: o config dir sobre o qual o estado foi montado: o padrao no
    /// `new`, o recebido no `with_config_dir`. O registry do MCP sai do
    /// `mcp.json` e do cofre daqui, e os handlers admin do MCP gravam e leem
    /// aqui tambem (ver [`Self::mcp_persistence`]).
    config_dir: std::path::PathBuf,
    /// #2085 S02: identidade da instalacao carregada NO BOOT
    /// (`<config_dir>/instalacao.id`, o mesmo arquivo da guarda de escrita do
    /// Setup), relatada pelo `/api/health` para a conferencia pos-restart.
    ///
    /// E um retrato do boot, nao do disco de agora: `None` quando a pasta nao
    /// tinha identidade legivel quando o processo subiu. Nunca e preenchida
    /// depois — um processo antigo que lesse o arquivo por request reivindicaria
    /// a identidade nova gravada pelo atualizador e a conferencia aprovaria um
    /// restart que nao aconteceu.
    pub instalacao_id: Option<String>,
    /// #1459: as raizes das file tools nativas, resolvidas **uma** vez aqui,
    /// da mesma config e pela mesma funcao que `build_agent_runtime` usa para
    /// montar o jail. O `/api/diagnostics` (rota auth-free) e o `garra_status`
    /// leem daqui em vez de resolver por request/chamada — o que custava um
    /// `canonicalize` por raiz e um `warn!` por raiz que nao resolve, a cada
    /// pedido de qualquer um. E descreve o jail que o turno de fato usa: o
    /// jail e fixado no boot, entao o disco de agora nao e a verdade.
    pub raizes_das_file_tools: crate::bootstrap::RaizesDasFileTools,
    /// #1626 item 1: a raiz POR ORQUESTRADOR do agente do `garra_agent` na
    /// ponte MCP HTTP, sob `<data_dir>/workspace`. Canonicalizada no boot (como
    /// `raizes_das_file_tools`), para o handler nao pagar `canonicalize` por
    /// chamada. `None` quando `<data_dir>/workspace` nao e um diretorio de
    /// verdade (symlink ou ausente): o handler entao cai em fail-closed, as
    /// file tools do agente negam tudo (`NoRoots`) e o `bash` e recusado.
    /// Independente de `agent.file_roots` — a ponte atende pedido de terceiro e
    /// nunca usa as raizes do operador. Ver [`crate::bootstrap::workspace_de_orquestradores`].
    pub workspace_mcp_http: Option<garraia_agents::tools::SessionWorkspace>,
    pub channels: tokio::sync::RwLock<ChannelRegistry>,
    pub agents: Arc<AgentRuntime>,
    pub sessions: DashMap<String, SessionState>,
    /// Model overrides per channel (e.g. "telegram-123456" -> "openai/gpt-4o")
    pub channel_models: DashMap<String, String>,
    /// In-flight A2A tasks keyed by task ID.
    pub a2a_tasks: DashMap<String, garraia_agents::a2a::A2ATask>,
    /// MCP manager wrapped in Arc for health monitoring and the admin API.
    /// Populated by `GatewayServer::run` right after `AppState::new`.
    ///
    /// MCP tools reach the model through `AgentRuntime` (see
    /// `sync_mcp_tools`/`replace_mcp_tools`), which dispatches them behind
    /// `ToolGate`. They are deliberately **not** exposed as slash commands:
    /// that parallel path skipped the gate entirely (issue #1386).
    pub mcp_manager_arc: Option<Arc<garraia_agents::McpManager>>,
    /// Live registry of MCP server configs and statuses (source of truth for admin API).
    pub mcp_registry: crate::mcp::McpRuntimeRegistry,
    pub session_store: Option<Arc<Mutex<SessionStore>>>,
    /// GAR-201: Unified session manager for multi-channel external-ID → session-ID mapping.
    pub chat_session_manager: Option<Arc<ChatSessionManager>>,
    /// Receives hot-reloaded config updates. `None` if watcher is not active.
    config_rx: Option<watch::Receiver<AppConfig>>,
    /// Broadcast channel for tailing logs to WebSocket clients.
    pub log_tx: tokio::sync::broadcast::Sender<serde_json::Value>,
    /// Per-chat SSE broadcast table (plan 0162, GAR-670).
    ///
    /// Entry is created lazily on first subscription. Entries are
    /// garbage-collected when their last receiver disconnects — see
    /// [`crate::rest_v1::RestV1FullState::cleanup_chat_subscription`],
    /// which is invoked by the SSE handler's RAII guard on stream end.
    /// Closes audit finding F-1 of PR #459.
    pub chat_events: Arc<DashMap<Uuid, tokio::sync::broadcast::Sender<serde_json::Value>>>,
    /// Per-user concurrent SSE connection counter (plan 0163, GAR-679).
    ///
    /// Tracks the number of live SSE streams held by each `user_id`.
    /// Entries are GC'd by the RAII guard when the count drops to zero.
    /// Bounded by `MAX_SSE_PER_USER` (5) per user; 6th connection gets 429.
    pub sse_connections: Arc<DashMap<Uuid, Arc<AtomicUsize>>>,
    /// OpenClaw bridge client (available when OPENCLAW_ENABLED=true).
    pub openclaw_client: Option<Arc<garraia_channels::OpenClawClient>>,
    /// OpenClaw configuration.
    pub openclaw_config: Option<garraia_channels::OpenClawConfig>,
    /// TTS client (available when `--with-voice` is used).
    /// Supports Chatterbox, Hibiki, and LM Studio providers via `dyn TtsSynthesizer`.
    pub voice_client: Option<Arc<dyn garraia_voice::TtsSynthesizer>>,
    /// Whisper STT client (available when `--with-voice` is used).
    pub stt_client: Option<Arc<garraia_voice::WhisperClient>>,
    /// Bounded voice requests and short-lived provider capability cache.
    pub voice_chat: crate::voice_chat::VoiceChat,
    /// Cached health check results (updated by background task).
    pub health_cache: Option<crate::health::HealthCache>,
    /// Central registry for slash commands.
    pub command_registry: Arc<RwLock<CommandRegistry>>,
    /// Authorized users list.
    pub allowlist: Arc<std::sync::Mutex<Allowlist>>,
    /// Generates pairing codes.
    pub pairing: Arc<std::sync::Mutex<PairingManager>>,
    /// Tracks when the application started for uptime calculation.
    pub boot_time: std::time::Instant,
    /// #1238 (fatia D): o que o supervisor do canal `whatsapp_linked` sabe
    /// sobre a ponte Node/Baileys.
    ///
    /// Nao e `Option`: o handle e barato (um `AtomicU8`) e criar sempre evita
    /// a ordem impossivel — o sink precisa de `SharedState` e o `AppState`
    /// precisa do handle, entao um dos dois teria de nascer vazio. Com o
    /// handle sempre presente, `BridgeView::Unknown` diz "ninguem
    /// supervisiona", que e a verdade num gateway sem WhatsApp vinculado.
    pub whatsapp_linked: Arc<crate::bootstrap::WhatsAppLinkedRuntime>,

    // ── GAR-391c: garraia-auth wiring ──────────────────────────────────────
    // All five are `Option` so the gateway boots in fail-soft mode when
    // `AuthConfig::from_env` returns None (missing env vars in dev). The
    // `/v1/auth/*` endpoints check for `Some` and return 503 otherwise.
    //
    // Note: the SQLite legacy `session_store` field above is intentionally
    // distinct from `auth_session_store` (Postgres `garraia-auth::SessionStore`)
    // because they back unrelated paths (mobile_auth.rs vs the new auth_routes.rs).
    /// `InternalProvider` wired through `LoginPool` (BYPASSRLS, garraia_login role).
    /// Security review 391c L-3: `pub` here is acceptable because the inner
    /// `LoginPool::pool()` accessor is `pub(crate)` to `garraia-auth`, so
    /// downstream gateway code cannot extract the raw `PgPool`. The
    /// `Arc<InternalProvider>` only exposes the trait surface.
    pub auth_provider: Option<Arc<InternalProvider>>,
    /// JWT issuer + verifier (HS256), shared across login + extractor.
    pub jwt_issuer: Option<Arc<JwtIssuer>>,
    /// Postgres-backed session store for refresh tokens (`garraia-auth::SessionStore`).
    /// Renamed to `auth_session_store` to avoid collision with the legacy SQLite
    /// `session_store` field above.
    pub auth_session_store: Option<Arc<AuthSessionStore>>,
    /// Dedicated signup pool (BYPASSRLS, garraia_signup role) for the
    /// `/v1/auth/signup` endpoint. Distinct from `LoginPool` by design.
    /// `pub(crate)` per security review L-3 — only `auth_routes.rs` needs it.
    pub(crate) signup_pool: Option<Arc<SignupPool>>,
    /// Shared `Arc<LoginPool>` so the extractor can perform group_members
    /// membership lookups without holding a separate handle.
    /// `pub(crate)` per security review L-3 — only the extractor + auth_routes
    /// need it; downstream handlers must NOT acquire the BYPASSRLS pool.
    pub(crate) login_pool: Option<Arc<LoginPool>>,
    /// Shared `Arc<AppPool>` — the RLS-enforced `garraia_app` pool used by
    /// `/v1/*` handlers outside the auth flow. `pub(crate)` — only
    /// `rest_v1` constructs a `RestV1FullState` from it. Absent when
    /// `GARRAIA_APP_DATABASE_URL` is not configured (plan 0016 M1-T3).
    pub(crate) app_pool: Option<Arc<AppPool>>,

    // ── Plan 0024 (GAR-412): /metrics auth ─────────────────────────────────
    /// Shared runtime config for the `metrics_auth_layer` middleware. Used
    /// by both the embedded `/metrics` route on the main listener and the
    /// dedicated listener spawned by `metrics_exporter`. Default
    /// (loopback-only, no token, no allowlist) preserves dev ergonomics
    /// when `GARRAIA_METRICS_TOKEN` / `GARRAIA_METRICS_ALLOW` are unset.
    pub metrics_auth_cfg: crate::metrics_auth::MetricsAuthConfig,

    // ── Plan 0046 (GAR-379 slice 3): canonical source of JWT secret ───────
    /// Authoritative reference to the `AuthConfig` loaded at bootstrap —
    /// the one source of truth for `jwt_secret`, `refresh_hmac_secret`,
    /// and the login/signup/app DB pools. Handlers reach the JWT secret
    /// exclusively via [`AppState::jwt_signing_secret`], never via
    /// `std::env::var`. `None` in fail-soft mode (dev without env vars
    /// set); the mobile/v1 auth handlers then map to `503` via
    /// [`AuthConfigMissing`]. PII-safe — the inner `AuthConfig` prints
    /// `[REDACTED]` placeholders when formatted.
    pub(crate) auth_config: Option<Arc<AuthConfig>>,

    // ── Plan 0044 (GAR-395 slice 2): ObjectStore + staging ─────────────────
    /// Object storage backend used by `rest_v1::uploads` PATCH commit.
    /// `None` means the backend is not wired (either config set to
    /// `none` or construction failed at bootstrap) — the PATCH handler
    /// answers 503 / 500 as documented. Never leaked by `Debug`.
    pub(crate) object_store: Option<Arc<dyn garraia_storage::ObjectStore>>,
    /// Upload staging context (directory + cap + HMAC secret). `None`
    /// when either `object_store` is `None` or the staging directory
    /// failed to canonicalize at bootstrap.
    pub(crate) upload_staging: Option<Arc<crate::rest_v1::uploads::UploadStaging>>,
}

/// Plan 0046 (GAR-379 slice 3): sentinel returned by
/// [`AppState::jwt_signing_secret`] when the gateway is running in
/// fail-soft mode (dev without `GARRAIA_JWT_SECRET` /
/// `GarraIA_VAULT_PASSPHRASE` / `GARRAIA_VAULT_PASSPHRASE` — the all-caps
/// vault passphrase doubles as the last JWT fallback since issue #824).
/// Handlers convert this to `RestError::AuthUnconfigured`
/// (`503 Service Unavailable`) — **never** to a hardcoded fallback secret
/// (plan 0046 §5.2 closes SEC-H-2).
#[derive(Debug, Clone, Copy)]
pub struct AuthConfigMissing;

impl std::fmt::Display for AuthConfigMissing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(
            "auth not configured: GARRAIA_JWT_SECRET / GarraIA_VAULT_PASSPHRASE / GARRAIA_VAULT_PASSPHRASE absent at bootstrap",
        )
    }
}

impl std::error::Error for AuthConfigMissing {}

/// Per-connection session tracking.
pub struct SessionState {
    pub id: String,
    pub tenant_id: String,
    pub user_id: Option<String>,
    pub channel_id: Option<String>,
    pub history: Vec<ChatMessage>,
    /// Currently active agent for this session (None = default)
    pub agent_id: Option<String>,
    /// Whether a WebSocket is currently attached.
    pub connected: bool,
    /// When the session was created.
    pub created_at: Instant,
    /// Last time the session had activity (message or pong).
    pub last_active: Instant,
    /// Phase 1.3: Working directory for this session's project context.
    pub working_dir: Option<String>,
    /// Phase 1.3: Human-readable project name for this session.
    pub project_name: Option<String>,
    /// Phase 1.3: Project ID linking this session to a registered project.
    pub project_id: Option<String>,
    /// #1347: toda superficie que ja atendeu um turno desta sessao — o nome
    /// que o ponto de entrada passa a [`AppState::hydrate_session_history`] /
    /// [`AppState::persist_turn`] (`"telegram"`, `"web"`, `"mobile"`...).
    ///
    /// Diferente de `channel_id`, que e o ULTIMO a escrever, isto so
    /// cresce: uma sessao compartilhada (Chat Sync, VS Code + Telegram) guarda
    /// os dois nomes, e um turno local nao apaga o fato de que um remetente
    /// remoto le esta conversa. E o que o `garra_status` consulta para decidir
    /// se retem o que e do operador (ver `channels_view::sessao_do_operador`).
    pub canais_dos_turnos: std::collections::BTreeSet<String>,
    // #1910: a prova do dono do canal (#1905) NAO mora aqui. Um campo da
    // sessao e lido por todo turno concorrente nela; a prova e um escopo
    // imutavel do turno que a fez (`crate::prova_do_dono`).
}

/// Agent configuration override for a session.
#[derive(Debug, Clone, Default)]
pub struct AgentConfigOverride {
    pub provider_id: Option<String>,
    pub model: Option<String>,
    pub system_prompt: Option<String>,
    pub max_tokens: Option<u32>,
}

/// #2027: o config dir dos testes de unidade desta crate, um temporario por
/// processo (prefixo `garraia-teste-config-`).
///
/// E o que o `AppState::new` usa sob `cfg(test)`, e o `data_dir` que
/// `bootstrap::tests::config_de_teste` entrega ao `build_agent_runtime` mora
/// dentro dele. Um diretorio por processo, nao por teste, pelo mesmo motivo do
/// `config_dir_descartavel` dos testes de integracao: os testes rodam em
/// paralelo, e era isso que ja acontecia com o config dir real, compartilhado
/// por todos eles. Um `static` nao roda `Drop`, entao o diretorio fica no temp
/// do sistema depois do binario.
#[cfg(test)]
pub(crate) fn config_dir_dos_testes() -> &'static std::path::Path {
    static DIR: std::sync::OnceLock<tempfile::TempDir> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        tempfile::Builder::new()
            .prefix("garraia-teste-config-")
            .tempdir()
            .expect("criar o config dir dos testes de unidade")
    })
    .path()
}

impl AppState {
    /// Builds the state on the default config directory
    /// (`ConfigLoader::default_config_dir`).
    ///
    /// In this crate's unit tests (`cfg(test)`) the default config directory
    /// is a per-process temp dir instead (`config_dir_dos_testes`), so no
    /// unit test reads or provisions the `mcp.json`, the `allowlist.json` or
    /// the vault of whoever runs `cargo test` (#2027). Integration tests do
    /// not see `cfg(test)`; they call [`Self::with_config_dir`].
    pub fn new(config: AppConfig, agents: Arc<AgentRuntime>, channels: ChannelRegistry) -> Self {
        #[cfg(not(test))]
        let config_dir = garraia_config::ConfigLoader::default_config_dir();
        #[cfg(test)]
        let config_dir = config_dir_dos_testes().to_path_buf();
        Self::with_config_dir(config, agents, channels, &config_dir)
    }

    /// Like [`Self::new`], with the config directory (where `mcp.json` is
    /// provisioned, `allowlist.json` lives and the vault that resolves the
    /// `vault:` references of `mcp.json` sits) passed in instead of resolved
    /// from `GARRAIA_CONFIG_DIR`/`$HOME`.
    ///
    /// Tests use it so they never touch the process environment: a test that
    /// pointed `GARRAIA_CONFIG_DIR` at its tempdir raced every other test
    /// building an `AppState` in parallel — any of them could provision its own
    /// `mcp.json` into that tempdir first (the flaky
    /// `o_relatorio_de_verdade_inclui_perfil_e_raiz_do_mcp`).
    ///
    /// The MCP `filesystem` roots and the file-tool roots still come from
    /// `config.resolved_data_dir()`. A test that passes a throwaway config
    /// directory sets `config.data_dir` inside it too, or the
    /// `<default config dir>/data/workspace/` gets created. In this crate's
    /// unit tests that happens on its own: without `data_dir`, it becomes
    /// `<config_dir>/data`.
    pub fn with_config_dir(
        config: AppConfig,
        agents: Arc<AgentRuntime>,
        channels: ChannelRegistry,
        config_dir: &std::path::Path,
    ) -> Self {
        #[cfg(test)]
        let config = {
            let mut config = config;
            if config.data_dir.is_none() {
                config.data_dir = Some(config_dir.join("data"));
            }
            config
        };
        // ADR 0024 (#1329): raizes do MCP `filesystem` por perfil de execucao,
        // resolvidas antes de `config` ser movida para o estado.
        let raizes_mcp = crate::bootstrap::raizes_do_mcp_filesystem(&config);
        // #1459: idem para as file tools nativas — uma vez, antes de `config`
        // ser movida, e nunca mais por request.
        let raizes_das_file_tools = crate::bootstrap::raizes_das_file_tools(&config);
        // #1626 item 1: a raiz por-orquestrador do `garra_agent` da ponte MCP
        // HTTP, canonicalizada aqui pelo mesmo motivo que `raizes_das_file_tools`
        // — uma vez no boot, nunca por chamada.
        let workspace_mcp_http = crate::bootstrap::workspace_de_orquestradores(&config);
        // #2085 S02: identidade da instalacao para a conferencia pos-restart.
        // Lida UMA vez, no boot: o relato tem de descrever o processo que esta
        // respondendo. Ler `instalacao.id` por request faria um processo antigo
        // (binario velho ainda no ar) relatar a identidade nova gravada pelo
        // atualizador — e a conferencia aprovaria sem restart nenhum.
        let instalacao_id = match garraia_desktop_core::instancia::identificar(config_dir) {
            Ok(garraia_desktop_core::instancia::Procedencia::DestaInstalacao { id }) => Some(id),
            Ok(_) | Err(_) => None,
        };
        Self {
            config,
            config_dir: config_dir.to_path_buf(),
            instalacao_id,
            raizes_das_file_tools,
            workspace_mcp_http,
            channels: tokio::sync::RwLock::new(channels),
            agents,
            sessions: DashMap::new(),
            channel_models: DashMap::new(),
            a2a_tasks: DashMap::new(),
            mcp_manager_arc: None,
            mcp_registry: {
                // GAR-291: attach vault so sensitive env vars are resolved on load.
                // Provision filesystem MCP on first boot when mcp.json is absent.
                // ADR 0024 (#1329): raizes por perfil de execucao, nunca `$HOME`.
                // #2027: o cofre e o do mesmo config dir do `mcp.json`. Com o
                // padrao (`default_vault_path`), um estado montado sobre um
                // diretorio descartavel decifrava as referencias `vault:` pelo
                // cofre real de quem roda o processo. #2033: o mesmo par que
                // os handlers admin usam para gravar (`mcp_persistence`).
                let svc = crate::mcp::McpPersistenceService::in_config_dir(config_dir);
                svc.provision_filesystem_if_missing(&raizes_mcp);
                svc.load_registry()
            },
            session_store: None,
            chat_session_manager: None,
            config_rx: None,
            log_tx: tokio::sync::broadcast::channel(100).0,
            chat_events: Arc::new(DashMap::new()),
            sse_connections: Arc::new(DashMap::new()),
            openclaw_client: None,
            openclaw_config: None,
            voice_client: None,
            stt_client: None,
            voice_chat: crate::voice_chat::VoiceChat::default(),
            health_cache: None,
            command_registry: {
                let reg = CommandRegistry::new();
                Arc::new(RwLock::new(reg))
            },
            allowlist: Arc::new(std::sync::Mutex::new(Allowlist::load_or_create(
                &config_dir.join("allowlist.json"),
            ))),
            pairing: Arc::new(std::sync::Mutex::new(PairingManager::new(
                std::time::Duration::from_secs(300),
            ))),
            boot_time: Instant::now(),
            whatsapp_linked: Arc::new(crate::bootstrap::WhatsAppLinkedRuntime::default()),
            // GAR-391c auth wiring — None until bootstrap loads AuthConfig.
            auth_provider: None,
            jwt_issuer: None,
            auth_session_store: None,
            signup_pool: None,
            login_pool: None,
            // Plan 0016 M1-T3 — None until bootstrap loads AuthConfig
            // AND `GARRAIA_APP_DATABASE_URL` is set AND the pool
            // connects successfully. Independent of the other three
            // pools: absence only degrades /v1/groups-style handlers.
            app_pool: None,
            // Plan 0024 (GAR-412) — default config is "loopback-only"
            // which preserves the dev ergonomics of the pre-0024
            // gateway (bind default 127.0.0.1, no token, no allowlist
            // ⇒ 200 OK). Overwritten by `set_metrics_auth_cfg` at
            // bootstrap when env vars are set.
            metrics_auth_cfg: crate::metrics_auth::MetricsAuthConfig::default(),
            // Plan 0044 (GAR-395 slice 2) — None until bootstrap wires
            // an ObjectStore + staging dir (fail-soft: handlers then
            // answer 503 via RestError::AuthUnconfigured).
            object_store: None,
            upload_staging: None,
            // Plan 0046 (GAR-379 slice 3) — None when AuthConfig::from_env
            // returned None (dev mode without env vars). Populated by
            // `set_auth_config` at bootstrap. Never read via
            // `std::env::var` in handlers — always via
            // `AppState::jwt_signing_secret`.
            auth_config: None,
        }
    }

    /// The config directory this state was built on (#2033): the default one
    /// for [`Self::new`], the one passed in for [`Self::with_config_dir`].
    pub(crate) fn config_dir(&self) -> &std::path::Path {
        &self.config_dir
    }

    /// The `mcp.json` and the vault of [`Self::config_dir`] — the same pair
    /// the MCP registry was loaded from.
    ///
    /// #2033: the admin MCP handlers persist through this, not through
    /// `McpPersistenceService::with_default_path()` and the default vault. A
    /// state built on another config dir used to load its registry from there
    /// and then write the whole registry, its secrets and the vault purges of
    /// a delete into the default config dir.
    pub(crate) fn mcp_persistence(&self) -> crate::mcp::McpPersistenceService {
        crate::mcp::McpPersistenceService::in_config_dir(&self.config_dir)
    }

    /// Plan 0044 (GAR-395 slice 2): attach the object-store backend
    /// and the upload staging context. Bootstrap calls this exactly
    /// once after both pieces are constructed. Passing `None` for
    /// either leaves the tus PATCH handler in 503 mode.
    pub fn set_storage_components(
        &mut self,
        object_store: Option<Arc<dyn garraia_storage::ObjectStore>>,
        upload_staging: Option<Arc<crate::rest_v1::uploads::UploadStaging>>,
    ) {
        self.object_store = object_store;
        self.upload_staging = upload_staging;
    }

    /// Plan 0024 (GAR-412): attach the metrics-auth configuration
    /// built from `TelemetryConfig` at bootstrap. Fail-soft: if
    /// telemetry is off, the gateway never calls this and the default
    /// loopback-only config sits behind the embedded `/metrics` route.
    pub fn set_metrics_auth_cfg(&mut self, cfg: crate::metrics_auth::MetricsAuthConfig) {
        self.metrics_auth_cfg = cfg;
    }

    /// Attach the garraia-auth components built from `AuthConfig` at bootstrap
    /// time. All four required pools/tokens are wired together: `LoginPool`
    /// is shared by `InternalProvider` and `SessionStore`. `SignupPool` is
    /// independent. `AppPool` (plan 0016 M1-T3) is **optional** and wired
    /// only when `GARRAIA_APP_DATABASE_URL` was set and the connect
    /// succeeded — handlers that need it fall back to 503 when `None`.
    /// (GAR-391c + plan 0016 M1-T3)
    pub fn set_auth_components(
        &mut self,
        login_pool: Arc<LoginPool>,
        signup_pool: Arc<SignupPool>,
        jwt_issuer: Arc<JwtIssuer>,
        app_pool: Option<Arc<AppPool>>,
    ) {
        let provider = Arc::new(InternalProvider::new(login_pool.clone()));
        let session_store = Arc::new(AuthSessionStore::new(login_pool.clone()));
        self.auth_provider = Some(provider);
        self.jwt_issuer = Some(jwt_issuer);
        self.auth_session_store = Some(session_store);
        self.signup_pool = Some(signup_pool);
        self.login_pool = Some(login_pool);
        self.app_pool = app_pool;
    }

    /// Plan 0046 (GAR-379 slice 3): stash the `AuthConfig` loaded from
    /// env at bootstrap so handlers can retrieve the JWT secret via
    /// [`AppState::jwt_signing_secret`] without touching `std::env::var`.
    pub fn set_auth_config(&mut self, config: Arc<AuthConfig>) {
        self.auth_config = Some(config);
    }

    /// Plan 0046 (GAR-379 slice 3): return the JWT signing secret held
    /// by the bootstrap-loaded [`AuthConfig`]. Returns
    /// `Err(AuthConfigMissing)` when no `AuthConfig` was wired (dev mode
    /// without `GARRAIA_JWT_SECRET` / `GarraIA_VAULT_PASSPHRASE`). Callers
    /// map the error to `RestError::AuthUnconfigured` (`503 Service
    /// Unavailable`) — the gateway NEVER falls back to a hardcoded
    /// default (plan 0046 §5.2 closes SEC-H-2).
    pub fn jwt_signing_secret(&self) -> Result<SecretString, AuthConfigMissing> {
        match self.auth_config.as_ref() {
            Some(cfg) => Ok(cfg.jwt_secret.clone()),
            None => Err(AuthConfigMissing),
        }
    }

    /// Plan 0162 (GAR-670): subscribe to per-chat SSE events.
    ///
    /// Lazily creates the broadcast channel for `chat_id` on the first call.
    /// Capacity 64 — slow consumers receive a `Lagged` error and the SSE
    /// handler emits a `stream.lagged` synthetic event to notify the client.
    pub fn subscribe_chat(
        &self,
        chat_id: Uuid,
    ) -> tokio::sync::broadcast::Receiver<serde_json::Value> {
        self.chat_events
            .entry(chat_id)
            .or_insert_with(|| tokio::sync::broadcast::channel(64).0)
            .value()
            .subscribe()
    }

    /// Plan 0162 (GAR-670): publish a chat event to all SSE subscribers.
    ///
    /// No-op if no subscriber has ever connected to `chat_id` (i.e. no
    /// entry in `chat_events`). `SendError` (no active receivers) is
    /// silently dropped — events are fire-and-forget.
    pub fn publish_chat_event(&self, chat_id: Uuid, event: serde_json::Value) {
        if let Some(tx) = self.chat_events.get(&chat_id) {
            let _ = tx.send(event);
        }
    }

    /// Plan 0046 (GAR-379 slice 3): return the `MetricsAuthConfig` held
    /// by the gateway. Unlike [`AppState::jwt_signing_secret`] this does
    /// not fail — the default config is loopback-only which preserves
    /// dev ergonomics. The `Result` wrapping keeps the signature uniform
    /// with future plan extensions that may require a fail-closed
    /// metrics path.
    pub fn metrics_auth_config(&self) -> &crate::metrics_auth::MetricsAuthConfig {
        &self.metrics_auth_cfg
    }

    /// Attach a persistent session store used to hydrate and persist chat history.
    pub fn set_session_store(&mut self, store: Arc<Mutex<SessionStore>>) {
        self.session_store = Some(store);
    }

    /// Attach the GAR-201 ChatSessionManager for multi-channel session resolution.
    pub fn set_chat_session_manager(&mut self, manager: Arc<ChatSessionManager>) {
        self.chat_session_manager = Some(manager);
    }

    /// Attach a config watch receiver for hot-reload support.
    pub fn set_config_watcher(&mut self, rx: watch::Receiver<AppConfig>) {
        self.config_rx = Some(rx);
    }

    /// Check if config hot-reload watcher is active.
    pub fn has_config_watcher(&self) -> bool {
        self.config_rx.is_some()
    }

    /// Trigger config hot-reload by sending a new config value through the watcher channel.
    /// Returns Ok(()) if reload was triggered, Err if watcher is not active.
    pub fn trigger_config_reload(&self) -> Result<(), String> {
        if let Some(rx) = &self.config_rx {
            // Clone the current config and send it through to trigger reload
            let _config = rx.borrow().clone();
            // The watcher will detect this as a change and apply it
            // Note: This won't work directly since we can't write to the sender from here
            // Instead, we indicate that reload is possible
            Ok(())
        } else {
            Err("Config watcher not active".to_string())
        }
    }

    /// Get the latest config, preferring the hot-reloaded version if available.
    pub fn current_config(&self) -> AppConfig {
        if let Some(rx) = &self.config_rx {
            rx.borrow().clone()
        } else {
            self.config.clone()
        }
    }

    pub fn create_session(&self) -> String {
        let id = Uuid::new_v4().to_string();
        self.create_session_with_id(id.clone());
        id
    }

    /// Create a session with a specific ID (used by channels like Telegram
    /// where the external chat ID determines the session key).
    pub fn create_session_with_id(&self, id: String) {
        self.create_session_for_tenant(id, "default".to_string());
    }

    /// Create a session with a specific ID scoped to a tenant.
    pub fn create_session_for_tenant(&self, id: String, tenant_id: String) {
        let now = Instant::now();
        self.sessions.insert(
            id.clone(),
            SessionState {
                id,
                tenant_id,
                user_id: None,
                channel_id: None,
                history: Vec::new(),
                agent_id: None,
                connected: true,
                created_at: now,
                last_active: now,
                working_dir: None,
                project_name: None,
                project_id: None,
                canais_dos_turnos: std::collections::BTreeSet::new(),
            },
        );
    }

    /// Resolve the continuity key used by the cross-channel memory bus.
    /// When disabled, returns `None` and memory remains session-scoped.
    ///
    /// **O barramento e global, nao por usuario** (#1012). Ate 2026-09-07 esta
    /// funcao recebia um `_user_id` que nunca usava — o `_` era a unica coisa
    /// separando o leitor da conclusao errada de que a chave era escopada por
    /// pessoa. Dos quatorze chamadores, **sete** passavam um id por pessoa
    /// literal (Telegram x2, Slack, WhatsApp, Discord, iMessage, e a
    /// `task.user_id` do A2A em `server.rs`), tres repassavam o parametro que
    /// receberam, e quatro ja passavam `None` — e todos os quatorze recebiam a
    /// mesma `bus:shared-global` de volta.
    ///
    /// O parametro foi removido em vez de passar a ser usado: honra-lo mudaria
    /// o significado de `memory.shared_continuity` para quem ja o ligou, e
    /// "shared" e literalmente o que a opcao promete. Sem o parametro, a
    /// assinatura para de sugerir uma garantia que nao existe — e o dia em que
    /// alguem quiser um barramento por pessoa, tera de escrever uma funcao
    /// nova e decidir isso de proposito.
    pub fn continuity_key(&self) -> Option<String> {
        if self.config.memory.shared_continuity {
            Some("bus:shared-global".to_string())
        } else {
            None
        }
    }

    /// Get the effective agent configuration for a session.
    /// Returns (provider_id, model, system_prompt, max_tokens) for the agent.
    pub fn get_agent_config(&self, session_id: &str) -> AgentConfigOverride {
        let agent_id = self
            .sessions
            .get(session_id)
            .and_then(|s| s.agent_id.clone())
            .unwrap_or_else(|| "default".to_string());

        if agent_id == "default" {
            // Use global agent config
            return AgentConfigOverride {
                provider_id: self.config.agent.default_provider.clone(),
                model: None,
                system_prompt: self.config.agent.system_prompt.clone(),
                max_tokens: self.config.agent.max_tokens,
            };
        }

        // Use named agent config
        if let Some(named_config) = self.config.agents.get(&agent_id) {
            return AgentConfigOverride {
                provider_id: named_config.provider.clone(),
                model: named_config.model.clone(),
                system_prompt: named_config.system_prompt.clone(),
                max_tokens: named_config.max_tokens,
            };
        }

        // Fallback to default
        AgentConfigOverride {
            provider_id: self.config.agent.default_provider.clone(),
            model: None,
            system_prompt: self.config.agent.system_prompt.clone(),
            max_tokens: self.config.agent.max_tokens,
        }
    }

    /// Get current agent ID for a session.
    pub fn get_session_agent_id(&self, session_id: &str) -> Option<String> {
        self.sessions
            .get(session_id)
            .and_then(|s| s.agent_id.clone())
    }

    /// Return a cloned history snapshot for a session.
    pub fn session_history(&self, session_id: &str) -> Vec<ChatMessage> {
        self.sessions
            .get(session_id)
            .map(|s| s.history.clone())
            .unwrap_or_default()
    }

    /// Ensure a session is present in memory and hydrate recent history from persistent storage.
    pub async fn hydrate_session_history(
        &self,
        session_id: &str,
        channel_id: Option<&str>,
        user_id: Option<&str>,
    ) {
        if !self.sessions.contains_key(session_id) {
            self.create_session_with_id(session_id.to_string());
        }

        if let Some(mut session) = self.sessions.get_mut(session_id) {
            if let Some(channel) = channel_id {
                session.channel_id = Some(channel.to_string());
                session.canais_dos_turnos.insert(channel.to_string());
            }
            if let Some(user) = user_id {
                session.user_id = Some(user.to_string());
            }
            session.connected = true;
            session.last_active = Instant::now();
        }

        let Some(store) = &self.session_store else {
            return;
        };

        let should_load = self
            .sessions
            .get(session_id)
            .map(|s| s.history.is_empty())
            .unwrap_or(false);

        let tenant_id = self
            .sessions
            .get(session_id)
            .map(|s| s.tenant_id.clone())
            .unwrap_or_else(|| "default".to_string());
        let channel = channel_id.unwrap_or("web");
        let user = user_id.unwrap_or("anonymous");
        let metadata = self
            .continuity_key()
            .map(|k| serde_json::json!({ "continuity_key": k }))
            .unwrap_or_else(|| serde_json::json!({}));

        let mut loaded_history = Vec::new();
        {
            let guard = store.lock().await;
            if let Err(e) =
                guard.upsert_session_with_tenant(session_id, &tenant_id, channel, user, &metadata)
            {
                warn!("failed to upsert session {session_id} in session store: {e}");
            }

            if should_load {
                loaded_history = historico_gravado(&guard, session_id);
            }
        }

        if should_load
            && !loaded_history.is_empty()
            && let Some(mut session) = self.sessions.get_mut(session_id)
        {
            session.history = loaded_history;
        }
        // #1379: o projeto que a sessao tinha antes do restart volta do banco,
        // confinado de novo pelas raizes de projeto do operador.
        crate::projetos_da_sessao::restaurar(self, session_id).await;
    }

    /// Append a user/assistant turn to in-memory state and persistent session storage.
    pub async fn persist_turn(
        &self,
        session_id: &str,
        channel_id: Option<&str>,
        user_id: Option<&str>,
        user_text: &str,
        assistant_text: &str,
    ) {
        if !self.sessions.contains_key(session_id) {
            self.create_session_with_id(session_id.to_string());
        }

        if let Some(mut session) = self.sessions.get_mut(session_id) {
            if let Some(channel) = channel_id {
                session.channel_id = Some(channel.to_string());
                session.canais_dos_turnos.insert(channel.to_string());
            }
            if let Some(user) = user_id {
                session.user_id = Some(user.to_string());
            }
            session.last_active = Instant::now();
            session.history.push(ChatMessage {
                role: garraia_agents::ChatRole::User,
                content: garraia_agents::MessagePart::Text(user_text.to_string()),
            });
            session.history.push(ChatMessage {
                role: garraia_agents::ChatRole::Assistant,
                content: garraia_agents::MessagePart::Text(assistant_text.to_string()),
            });
        }

        let Some(store) = &self.session_store else {
            return;
        };

        let tenant_id = self
            .sessions
            .get(session_id)
            .map(|s| s.tenant_id.clone())
            .unwrap_or_else(|| "default".to_string());
        let channel = channel_id.unwrap_or("web");
        let user = user_id.unwrap_or("anonymous");
        let metadata = self
            .continuity_key()
            .map(|k| serde_json::json!({ "continuity_key": k }))
            .unwrap_or_else(|| serde_json::json!({}));

        let guard = store.lock().await;
        if let Err(e) =
            guard.upsert_session_with_tenant(session_id, &tenant_id, channel, user, &metadata)
        {
            warn!("failed to upsert session {session_id}: {e}");
            return;
        }
        if let Err(e) = guard.append_message(
            session_id,
            "user",
            user_text,
            chrono::Utc::now(),
            &serde_json::json!({ "channel_id": channel, "user_id": user }),
        ) {
            warn!("failed to persist user message for {session_id}: {e}");
        }
        if let Err(e) = guard.append_message(
            session_id,
            "assistant",
            assistant_text,
            chrono::Utc::now(),
            &serde_json::json!({ "channel_id": channel, "user_id": user }),
        ) {
            warn!("failed to persist assistant message for {session_id}: {e}");
        }
    }

    /// Mark a session as disconnected (but don't remove it yet).
    pub fn disconnect_session(&self, session_id: &str) {
        if let Some(mut session) = self.sessions.get_mut(session_id) {
            session.connected = false;
            session.last_active = Instant::now();
        }
    }

    /// Try to resume an existing disconnected session. Returns `true` if resumed.
    pub fn resume_session(&self, session_id: &str) -> bool {
        if let Some(mut session) = self.sessions.get_mut(session_id) {
            session.connected = true;
            session.last_active = Instant::now();
            true
        } else {
            false
        }
    }

    /// Re-adopt a session id that is no longer in memory.
    ///
    /// Issue #922: `resume_session` only looks at the in-memory `sessions`
    /// map, so a gateway restart — or the TTL sweep — ended continuity even
    /// though `sessions.db` still held the whole conversation. The client sent
    /// `resume`, the lookup missed, and it got a fresh UUID whose hydration
    /// then found nothing. That is the `history_msgs=0` in the report.
    ///
    /// **Only call this after a session token has validated to this exact
    /// id.** Existence in the database is not authorization: session ids are
    /// UUIDs that appear in logs and client storage, and adopting one on
    /// request alone would let anyone who learned an id resume someone else's
    /// conversation. The token is the proof of ownership; this function
    /// deliberately takes no part in checking it, so the caller cannot forget
    /// that it must.
    pub fn adopt_verified_session(&self, session_id: &str) {
        self.create_session_with_id(session_id.to_string());
        if let Some(mut session) = self.sessions.get_mut(session_id) {
            session.connected = true;
            session.last_active = Instant::now();
        }
    }

    /// A sessao que `/api/sessions/{id}/*` pode servir: a que esta em memoria
    /// ou, fora dela, a que o `sessions.db` diz que **so a superficie REST**
    /// gravou — e essa volta para a memoria aqui.
    ///
    /// # Por que existe
    ///
    /// `GET /api/sessions/{id}/history`, `POST .../messages` e `DELETE` so
    /// olhavam o mapa em memoria, e ele nasce vazio a cada subida: depois de
    /// qualquer restart toda sessao REST virava `404 session not found` com
    /// as linhas inteiras no `sessions.db` (a hidratacao que as carregaria
    /// vinha depois do 404). E o mesmo buraco da #922, na superficie REST.
    ///
    /// # Em memoria: so as superficies locais do operador (#1462)
    ///
    /// Ate a #1462 o ramo em memoria nao consultava regra nenhuma, e a
    /// sessao de um canal esta em memoria no caso normal — a hidratacao do
    /// canal a poe la. `GET /api/sessions/{id}/history` devolvia entao a
    /// transcricao de qualquer conversa de canal, verbatim, por um id
    /// adivinhavel por construcao (`whatsapp-linked-<numero>`,
    /// `telegram-<chat>`), numa rota auth-free por padrao e sem LLM no meio.
    /// Agora vale aqui a mesma regra da escrita por id
    /// ([`sessao_em_memoria_e_local`]): so sessao tocada apenas por
    /// [`SUPERFICIES_LOCAIS`]; a de canal ou do mobile e `NaoEncontrada` —
    /// o mesmo `404` de id inexistente, sem confirmar que existe — e **nao e
    /// tocada**: quem chama ainda nao hidratou nada. A leitura de qualquer
    /// sessao e do operador autenticado, em
    /// [`Self::historico_de_qualquer_sessao`].
    ///
    /// # O que pode voltar do disco — e o que nao pode
    ///
    /// A regra do disco nao pode deixar esta rota alcancar o que ela nao
    /// alcancava antes do restart. Uma sessao de outra superficie (Telegram,
    /// WhatsApp, web, mobile, CLI...) so entra na memoria do gateway pela
    /// propria superficie; trazer ela do disco por aqui seria alcance novo —
    /// e a do `garra chat --persist` nunca esteve na memoria do gateway. Por
    /// isso so volta a sessao cujas marcas no banco sao todas as que a
    /// superficie REST grava e que o `DELETE` nao encerrou (ver
    /// [`sessao_readotavel_pela_api`]). A de outra superficie segue
    /// `NaoEncontrada` ate a propria superficie a trazer de volta.
    ///
    /// A readocao so pos na memoria o que o banco ja dizia — tenant
    /// [`TENANT_DA_API`] e canal [`CANAL_DA_API`] — e nao escreve no banco:
    /// quem escreve e a hidratacao do handler, com o mesmo canal que ela ja
    /// usava. Por isso nada de uma sessao recusada muda, nem a linha, nem as
    /// marcas que as outras superficies e o `--resume latest` do CLI leem.
    ///
    /// # Por que nao pede token, como a #922 no WS
    ///
    /// O WS re-adota do disco so com token porque, la, estar em memoria tem
    /// prazo: sessao desconectada sai pelo TTL, e o token e o que prova dono
    /// depois disso. Aqui a prova nunca foi o token — nenhuma rota HTTP valida
    /// token de sessao (ver `refuse_inert_auth_flag` em `server.rs`) — e a
    /// sessao REST nao desconecta sozinha: so o `DELETE` a marca assim. Ele
    /// revoga os tokens sem apagar a conversa, que seguia legivel por aqui
    /// enquanto estava em memoria (e cada leitura a reconectava) — isso nao
    /// muda. Depois que a memoria a esquece (TTL ou restart), a sessao
    /// encerrada dava `404`, e continua dando: o `DELETE` grava a marca de
    /// logout no banco ([`Self::registrar_logout_da_api`]) e a readocao recusa
    /// quem a carrega. O que protege estas rotas e o gate de `api_key`
    /// (#1045/#1261), que roda antes do handler e nao muda aqui.
    ///
    /// `Err` so quando o banco nao pode ser lido: ai nada e readotado, e o
    /// handler diz que falhou em vez de afirmar que a sessao nao existe.
    pub async fn sessao_da_api(&self, session_id: &str) -> garraia_common::Result<SessaoDaApi> {
        if let Some(sessao) = self.sessions.get(session_id) {
            if sessao_em_memoria_e_local(&sessao) {
                return Ok(SessaoDaApi::EmMemoria);
            }
            // Sem o id no log: o de sessao de canal carrega telefone.
            warn!("sessao de outra superficie em memoria: a rota REST por id nao a alcanca");
            return Ok(SessaoDaApi::NaoEncontrada);
        }
        let Some(store) = &self.session_store else {
            return Ok(SessaoDaApi::NaoEncontrada);
        };
        let superficies = store.lock().await.get_session_surfaces(session_id)?;
        let Some(superficies) = superficies else {
            return Ok(SessaoDaApi::NaoEncontrada);
        };
        if !sessao_readotavel_pela_api(&superficies) {
            // Sem o id nem o canal no log: o id de sessao de canal carrega
            // telefone (`whatsapp-<numero>`), e o `channel_id` que o Chat Sync
            // grava ao criar a sessao e o id externo (o `chat_id`).
            tracing::debug!(
                encerrada = superficies.api_logout,
                "sessao de outra superficie ou encerrada: a rota REST nao a readota do disco"
            );
            return Ok(SessaoDaApi::NaoEncontrada);
        }
        // Reconfere depois do `await` do lock: outra requisicao pode ter
        // readotado (ou a hidratacao de um canal, criado) nesse meio tempo,
        // e recriar apagaria o historico que ela ja carregou. E o mesmo
        // `contains_key` + insercao da hidratacao, com a mesma janela curta.
        if !self.sessions.contains_key(session_id) {
            self.create_session_with_id(session_id.to_string());
            if let Some(mut sessao) = self.sessions.get_mut(session_id) {
                sessao.channel_id = Some(CANAL_DA_API.to_string());
            }
        }
        info!("sessao REST readotada do sessions.db");
        Ok(SessaoDaApi::Readotada)
    }

    /// Um `session_id` que o **cliente escolheu** pode alcancar esta sessao
    /// (#1462)?
    ///
    /// `Ok(true)`: a sessao nao existe (vai nascer agora, da superficie de
    /// quem chama) ou so foi tocada por [`SUPERFICIES_LOCAIS`]. `Ok(false)`:
    /// e de um canal com humano do outro lado, ou do mobile — o chamador
    /// responde como se nao existisse, sem confirmar que existe. `Err`: o
    /// `sessions.db` nao pode ser lido; nada e afirmado.
    ///
    /// Le a memoria primeiro, pelo mesmo motivo do `EmMemoria` de
    /// [`Self::sessao_da_api`]: uma sessao de canal esta em memoria no caso
    /// normal, porque a hidratacao do canal a poe la. Depois o disco, para a
    /// sessao que um restart tirou da memoria — e e por isso que a checagem
    /// vem **antes** de [`Self::hydrate_session_history`]: hidratar primeiro
    /// traria o historico da vitima e gravaria a superficie do atacante na
    /// linha dela.
    pub async fn id_de_sessao_do_cliente_alcanca(
        &self,
        session_id: &str,
    ) -> garraia_common::Result<bool> {
        if let Some(sessao) = self.sessions.get(session_id) {
            return Ok(sessao_em_memoria_e_local(&sessao));
        }
        let Some(store) = &self.session_store else {
            return Ok(true);
        };
        let superficies = store.lock().await.get_session_surfaces(session_id)?;
        Ok(superficies
            .as_ref()
            .is_none_or(sessao_alcancavel_por_id_do_cliente))
    }

    /// O historico de **qualquer** sessao, para a leitura do operador
    /// autenticado (`GET /admin/api/sessions/{id}/history`, #1462).
    ///
    /// Memoria primeiro; se ela nao tem a sessao (ou a tem vazia, recem
    /// readotada), o `sessions.db` — **sem hidratar**. A hidratacao gravaria
    /// `channel_id = api` por cima da linha do canal e anotaria a superficie
    /// REST em `canais_dos_turnos`: exatamente as marcas que
    /// [`sessao_alcancavel_por_id_do_cliente`] e [`sessao_em_memoria_e_local`]
    /// leem para decidir quem alcanca a sessao. Uma leitura administrativa
    /// nao pode reetiquetar a conversa de um terceiro como do operador.
    ///
    /// `Ok(None)`: a sessao nao existe em lugar nenhum. `Err`: o banco nao
    /// pode ser lido; nada e afirmado. Quem chama e que prova a credencial —
    /// esta funcao nao decide autorizacao.
    pub async fn historico_de_qualquer_sessao(
        &self,
        session_id: &str,
    ) -> garraia_common::Result<Option<Vec<ChatMessage>>> {
        let em_memoria = self.sessions.get(session_id).map(|s| s.history.clone());
        if let Some(historico) = &em_memoria
            && !historico.is_empty()
        {
            return Ok(em_memoria);
        }
        let Some(store) = &self.session_store else {
            return Ok(em_memoria);
        };
        let guard = store.lock().await;
        if guard.get_session_surfaces(session_id)?.is_none() {
            return Ok(em_memoria);
        }
        Ok(Some(historico_gravado(&guard, session_id)))
    }

    /// Grava no `sessions.db` que o `DELETE /api/sessions/{id}` encerrou esta
    /// sessao — a marca que [`Self::sessao_da_api`] recusa depois que a
    /// memoria a esquece.
    ///
    /// So o metadado da linha muda (ver
    /// [`garraia_db::SessionStore::mark_api_logout`]): o `DELETE` alcanca
    /// sessao em memoria de qualquer superficie, e nada dela e reetiquetado.
    /// Sem linha no banco, ela nasce com os valores que a hidratacao REST
    /// gravaria (o tenant da memoria, canal [`CANAL_DA_API`], usuario
    /// `anonymous`) e a marca, para uma leitura depois do logout nao criar
    /// uma linha sem ela. Sem banco nao ha de onde readotar, e nao ha o que
    /// gravar.
    ///
    /// `Err` quando a marca nao pode ser gravada: o logout nao e duravel, e o
    /// handler diz isso em vez de responder `ok`.
    pub async fn registrar_logout_da_api(&self, session_id: &str) -> garraia_common::Result<()> {
        let Some(store) = &self.session_store else {
            return Ok(());
        };
        // Clonado antes do `await`: o guard do DashMap nao atravessa o lock.
        let tenant_id = self
            .sessions
            .get(session_id)
            .map(|s| s.tenant_id.clone())
            .unwrap_or_else(|| TENANT_DA_API.to_string());
        store
            .lock()
            .await
            .mark_api_logout(session_id, &tenant_id, CANAL_DA_API, "anonymous")
    }

    /// Remove sessions that have been disconnected longer than the TTL.
    pub fn cleanup_expired_sessions(&self) -> usize {
        self.cleanup_expired_sessions_at(Instant::now())
    }

    fn cleanup_expired_sessions_at(&self, now: Instant) -> usize {
        let mut removed = 0;

        self.sessions.retain(|_id, session| {
            if !session.connected && now.duration_since(session.last_active) > SESSION_TTL {
                removed += 1;
                false
            } else {
                true
            }
        });

        if removed > 0 {
            info!("cleaned up {removed} expired sessions");
        }
        removed
    }

    /// Spawn a background task that periodically cleans up expired sessions.
    pub fn spawn_session_cleanup(self: &Arc<Self>) {
        let state = Arc::clone(self);
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(CLEANUP_INTERVAL);
            loop {
                interval.tick().await;
                state.cleanup_expired_sessions();
            }
        });
    }

    /// O modo que o usuario escolheu para esta sessao, se escolheu (#982).
    ///
    /// `None` quer dizer **nao escolheu**, e nao "modo Ask": ver
    /// `garraia_agents::exec_context::ExecContext::agent_mode`. Tratar os dois
    /// como a mesma coisa quebraria `file_write` por padrao em todo canal.
    ///
    /// Existe para os oito chamadores nao repetirem a danca de destravar o
    /// store — foi a repeticao que deixou o `/mode` gravando numa chave e a
    /// execucao lendo outra por meses.
    ///
    /// # So o modo escolhido, nunca o deduzido
    ///
    /// Le `get_chosen_agent_mode`, e nao `get_agent_mode`: o auto-router
    /// (GAR-227) grava na sessao o modo que deduziu da mensagem, e desde que a
    /// `ToolPolicy` passou a valer no executor (#988) ligar a politica com base
    /// nisso tiraria `file_write` de quem nunca escolheu modo nenhum. Para
    /// **mostrar** o modo corrente — `/mode` sem argumento, `GET
    /// /api/mode/current` — o deduzido conta, e esses caminhos leem o store
    /// direto.
    pub async fn chosen_agent_mode_for(&self, session_id: &str) -> Option<String> {
        let store = self.session_store.as_ref()?;
        let store = store.lock().await;
        store.get_chosen_agent_mode(session_id).ok().flatten()
    }

    /// O `ExecContext` do turno, montado num lugar so.
    ///
    /// Resolve o modo escolhido e, se ele for um modo **customizado**, ja traz
    /// o perfil pronto — porque o perfil mora no banco e nem todo chamador do
    /// runtime tem banco (#986). Os dez pontos que atendem usuario chamam aqui,
    /// pelo mesmo motivo de `chosen_agent_mode_for` existir: foi a repeticao
    /// que deixou o `/mode` gravando numa chave e a execucao lendo outra.
    ///
    /// Modo customizado e procurado **por nome, dentro dos modos do usuario**,
    /// e nunca por id solto. Ver o comentario em `custom_mode_profile`.
    /// `user_id` importa: em grupo do Telegram ou do iMessage a sessao e do
    /// canal, e o objetivo e por pessoa (#983). Quem nao tem usuario
    /// distinguivel — CLI, overlay, `POST /api/chat` — passa `None`, e a sessao
    /// e a pessoa.
    pub async fn exec_context_for(&self, session_id: &str, user_id: Option<&str>) -> ExecContext {
        self.exec_context_for_msg(session_id, user_id, None).await
    }

    /// `exec_context_for` com auto-classify de modo (P1 do gap analysis
    /// 2026-09-15 — o roteador LLM GAR-227 só valia no shim OpenAI).
    ///
    /// Quando: (1) a sessão **não tem modo escolhido**, (2)
    /// `agent.auto_router_llm_enabled = true` e (3) há texto da mensagem —
    /// roda o `auto_classify` (heurística primeiro, LLM depois) e persiste o
    /// modo deduzido com `set_agent_mode_auto`: aparece no `/mode`, mas **não**
    /// liga a ToolPolicy do #988 — deduzir não é consentir. Contrato idêntico
    /// ao do shim OpenAI, agora em todos os pontos de entrada.
    ///
    /// `text = None` preserva o comportamento antigo (a2a, caminhos sem
    /// mensagem disponível).
    pub async fn exec_context_for_msg(
        &self,
        session_id: &str,
        user_id: Option<&str>,
        text: Option<&str>,
    ) -> ExecContext {
        // Auto-classify só na ausência de escolha explícita e com flag ligada.
        if let Some(texto) = text
            && !texto.trim().is_empty()
            && self.chosen_agent_mode_for(session_id).await.is_none()
        {
            let cfg = self.current_config();
            let runtime_ref = self.agents.default_provider().map(|_| &*self.agents);
            if cfg.agent.auto_router_llm_enabled
                && let Some(modo) = garraia_agents::auto_router::auto_classify(
                    texto,
                    true,
                    cfg.agent.auto_router_model.as_deref(),
                    runtime_ref,
                )
                .await
                && let Some(store) = &self.session_store
            {
                match store
                    .lock()
                    .await
                    .set_agent_mode_auto(session_id, modo.as_str())
                {
                    Ok(()) => tracing::debug!(
                        mode = %modo,
                        session = %session_id,
                        "auto_router: modo deduzido persistido (entrada principal)"
                    ),
                    Err(e) => tracing::warn!(
                        session = %session_id,
                        erro = %e,
                        "falhou ao gravar o modo deduzido"
                    ),
                }
            }
        }
        self.exec_context_for_inner(session_id, user_id).await
    }

    /// Contexto do turno com o teto de superficie aplicado (auditoria do modo
    /// `auto`). O teto nao depende do modo: um remoto que troca de modo ou cai
    /// no `auto` continua limitado pela superficie. O operador nao recebe teto.
    async fn exec_context_for_inner(&self, session_id: &str, user_id: Option<&str>) -> ExecContext {
        let mut exec = self.exec_context_base(session_id, user_id).await;
        // Camada PROPRIA e incondicional: o teto da superficie reflete a prova
        // de operador da sessao e nao pode ser ampliado (nem suprimido) pelo
        // teto do principal — `exec.teto` continua sendo a camada do principal,
        // composta por E com esta em `ToolGate`.
        let operador = crate::channels_view::sessao_do_operador(self, session_id).await;
        exec.teto_da_superficie = crate::channels_view::teto_da_superficie(operador);
        exec
    }

    async fn exec_context_base(&self, session_id: &str, user_id: Option<&str>) -> ExecContext {
        let goal = self.session_goal_for(session_id, user_id).await;
        // O diretorio da sessao existe desde a Fase 1.3 (`SessionState::working_dir`,
        // gravado por `POST /api/sessions` com `project_id`/`working_dir`) e nunca
        // chegava aqui: todo turno HTTP saia com `working_dir: None`, e o
        // `resolve_tool_path` recusava qualquer caminho relativo com "a sessao
        // nao tem working_dir". O agente no celular respondia que nao conseguia
        // olhar os proprios arquivos — e nao conseguia mesmo.
        let working_dir = self
            .sessions
            .get(session_id)
            .and_then(|s| s.working_dir.clone());
        let Some(nome) = self.chosen_agent_mode_for(session_id).await else {
            return ExecContext {
                goal,
                working_dir,
                ..ExecContext::default()
            };
        };
        let mut exec = match self.custom_mode_profile(&nome).await {
            Some(perfil) => ExecContext::with_custom_profile(nome, perfil),
            None => ExecContext::with_mode(Some(nome)),
        };
        exec.goal = goal;
        exec.working_dir = working_dir;
        exec
    }

    /// O objetivo declarado por esta pessoa nesta sessao (#983).
    pub async fn session_goal_for(
        &self,
        session_id: &str,
        user_id: Option<&str>,
    ) -> Option<String> {
        let store = self.session_store.as_ref()?;
        let store = store.lock().await;
        store
            .get_session_goal(session_id, Self::goal_key(user_id))
            .ok()
            .flatten()
    }

    /// A chave sob a qual o objetivo de alguem e gravado.
    pub fn goal_key(user_id: Option<&str>) -> &str {
        user_id
            .map(str::trim)
            .filter(|u| !u.is_empty())
            .unwrap_or(garraia_db::SessionStore::GOAL_SOLO)
    }

    /// O perfil de um modo customizado, procurado por nome.
    ///
    /// # Por nome dentro do usuario, nunca por id solto
    ///
    /// `SessionStore::get_custom_mode(id)` nao filtra por usuario — e o
    /// `GET /api/modes/custom/{id}` herdou isso. Hoje o impacto e baixo porque
    /// todo modo e gravado sob o mesmo `api:default` e o `/api/*` e auth-free
    /// por desenho (local-first, mono-usuario); mas fazer a **execucao** passar
    /// a depender de uma busca sem escopo seria transformar um buraco inerte em
    /// caminho ativo. Entao aqui e `get_custom_modes(user_id)` e comparacao de
    /// nome, que respeita a fronteira que o schema declara.
    ///
    /// Nome de modo nativo nunca chega a consultar o banco: `AgentMode::from_str`
    /// decide antes, e isso tambem impede um modo customizado chamado `code` de
    /// sequestrar o nativo.
    async fn custom_mode_profile(&self, nome: &str) -> Option<ModeProfile> {
        if AgentMode::from_str(nome).is_some() {
            return None;
        }
        let store = self.session_store.as_ref()?;
        let store = store.lock().await;
        let modos = store.get_custom_modes(CUSTOM_MODE_USER_ID).ok()?;
        let cm = modos
            .iter()
            .find(|m| m.name.eq_ignore_ascii_case(nome) || m.id == nome)?;
        let base = AgentMode::from_str(&cm.base_mode).unwrap_or(AgentMode::Ask);
        Some(ModeProfile::from_custom(
            base,
            &cm.name,
            cm.prompt_override.as_deref(),
            &cm.tool_policy_overrides,
            &cm.defaults,
        ))
    }

    /// A chave de sessao do Telegram, resolvida do mesmo jeito em todo lugar.
    ///
    /// # Por que isto e uma funcao, e nao tres copias
    ///
    /// O GAR-202 migrou a execucao de `telegram-{chat_id}` — adivinhavel — para
    /// uma chave UUID do `ChatSessionManager`. A migracao pegou o caminho de
    /// execucao (`bootstrap/telegram.rs`) e **nao pegou a camada de comandos**,
    /// que continuou montando a string antiga em tres lugares.
    ///
    /// O efeito era um recurso que parecia funcionar e nao funcionava: `/mode
    /// code` gravava numa linha do banco que a execucao nunca lia, e `/mode`
    /// sem argumento lia da chave errada — o usuario via "modo atual: ask"
    /// logo depois de setar `code`. Idem `/model`. So nao aparecia quando o
    /// `chat_session_manager` era `None`, que e o caminho de fallback.
    ///
    /// Duplicar a resolucao foi o que permitiu a divergencia, entao a correcao
    /// e ter **um** lugar. Quem precisar da chave chama aqui.
    ///
    /// O fallback para `telegram-{chat_id}` fica: e o que a execucao faz quando
    /// nao ha manager, e divergir dela seria recriar o mesmo bug ao contrario.
    ///
    /// # O `user_id` nao muda a chave, mas muda o dono
    ///
    /// `resolve_session` procura por `(source, external_id)` — o `chat_id`
    /// sozinho ja acha a sessao. O `user_id` so e usado no `upsert` de
    /// **criacao**, para registrar de quem ela e. Passar `None` numa primeira
    /// interacao criaria a sessao com dono `"anonymous"`, entao quem tem o id
    /// em maos passa; quem nao tem, passa `None` sem mudar qual sessao e
    /// encontrada.
    pub async fn telegram_session_id(&self, chat_id: i64, user_id: Option<i64>) -> String {
        match &self.chat_session_manager {
            Some(mgr) => {
                let hints = garraia_db::SessionHints::from_telegram(chat_id, user_id);
                mgr.resolve_session(&hints)
                    .await
                    .unwrap_or_else(|_| format!("telegram-{chat_id}"))
            }
            None => format!("telegram-{chat_id}"),
        }
    }

    /// GAR-202: Spawn a background task that cleans up expired session tokens every 5 min.
    pub fn spawn_token_cleanup(self: &Arc<Self>) {
        let Some(manager) = self.chat_session_manager.clone() else {
            return;
        };
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(std::time::Duration::from_secs(300));
            loop {
                interval.tick().await;
                let n = manager.cleanup_expired_tokens().await;
                if n > 0 {
                    info!("cleaned up {n} expired session tokens");
                }
            }
        });
    }

    /// Spawn a background task that logs hot-reloaded config changes.
    /// Note: Agent-level settings (system_prompt, max_tokens) will take effect
    /// on next restart. Provider and channel changes also require restart.
    pub fn spawn_config_applier(self: &Arc<Self>) {
        let Some(mut rx) = self.config_rx.clone() else {
            return;
        };

        tokio::spawn(async move {
            while rx.changed().await.is_ok() {
                let new_config = rx.borrow().clone();

                if let Some(prompt) = &new_config.agent.system_prompt {
                    info!(
                        "config reloaded: system_prompt updated (len={})",
                        prompt.len()
                    );
                }
                if let Some(max_tokens) = new_config.agent.max_tokens {
                    info!("config reloaded: max_tokens={max_tokens}");
                }
                if let Some(level) = &new_config.log_level {
                    info!("config reloaded: log_level={level}");
                }
            }

            warn!("config watcher channel closed");
        });
    }
}

/// O `user_id` sob o qual todo modo customizado e gravado hoje.
///
/// O CRUD inteiro (`api.rs`) usa esta string fixa, e o `/api/*` e auth-free por
/// desenho — local-first e mono-usuario. Nomear a constante aqui e o que impede
/// a resolucao de execucao e o CRUD divergirem no dia em que houver identidade
/// de verdade: quem trocar isto por um usuario real troca num lugar so.
pub const CUSTOM_MODE_USER_ID: &str = "api:default";

pub type SharedState = Arc<AppState>;

#[cfg(test)]
mod tests {

    /// P1 gap analysis 2026-09-15: `exec_context_for_msg` com flag desligada
    /// (default) NÃO muda o comportamento — sem modo escolhido, `exec` sai
    /// sem política, exatamente como `exec_context_for` de sempre. (O caminho
    /// com LLM ligado depende de provider e é exercitado pelo auto-router do
    /// shim OpenAI, que já tem cobertura própria.)
    #[tokio::test]
    async fn exec_context_for_msg_sem_flag_preserva_comportamento() {
        let st = test_state();
        let sid = "sess-autorouter-off";

        // Flag desligada (default da config de teste).
        let a = st.exec_context_for(sid, None).await;
        let b = st
            .exec_context_for_msg(sid, None, Some("escreve uma funcao que soma"))
            .await;
        assert_eq!(a.agent_mode, b.agent_mode);
        assert_eq!(a.agent_mode, None);
        // E nada foi gravado como modo deduzido.
        assert_eq!(st.chosen_agent_mode_for(sid).await, None);
    }

    /// Estado num tempdir com o dono `7978617919` pareado SO em memoria
    /// (`Allowlist::restricted` nao tem caminho: nada e gravado em disco).
    fn estado_com_dono(dir: &std::path::Path) -> Arc<AppState> {
        let config = AppConfig {
            data_dir: Some(dir.to_path_buf()),
            ..Default::default()
        };
        let st = Arc::new(AppState::with_config_dir(
            config,
            Arc::new(AgentRuntime::new()),
            ChannelRegistry::new(),
            dir,
        ));
        let mut lista = garraia_security::Allowlist::restricted(Vec::<String>::new());
        assert!(lista.claim_owner("7978617919"));
        *st.allowlist.lock().expect("lock") = lista;
        st
    }

    /// #1905 → #1910: a prova do dono e do TURNO, nao da sessao. Depois do
    /// turno do dono, o proximo turno na MESMA sessao — inclusive sem canal
    /// (web chat) — nao ve o relatorio aberto: nao ha marca na sessao para
    /// zerar ou esquecer de zerar; o escopo do dono acabou com o turno dele.
    #[tokio::test]
    async fn proximo_turno_na_sessao_nao_herda_a_prova_do_dono() {
        let dir = tempfile::tempdir().expect("tempdir");
        let st = estado_com_dono(dir.path());
        let sid = "sess-dono-reset";
        st.hydrate_session_history(sid, Some("telegram"), Some("7978617919"))
            .await;
        let no_turno_do_dono = crate::prova_do_dono::no_turno_do_telegram(
            &st,
            sid,
            7978617919,
            "7978617919",
            crate::channels_view::relatorio_aberto_para_dono(&st, sid, Some("7978617919")),
        )
        .await;
        assert!(no_turno_do_dono, "o dono precisa ver o relatorio aberto");

        // Turno seguinte sem canal (ex.: web chat) na mesma sessao.
        st.hydrate_session_history(sid, None, None).await;
        assert!(
            !crate::channels_view::relatorio_aberto_para_dono(&st, sid, Some("7978617919")).await,
            "a prova do dono sobreviveu ao fim do turno dele"
        );
    }

    /// #1905 (revisao dupla, bloqueante B1): a prova do dono NAO pode virar
    /// teto. Se `sessao_do_operador` passar a consultar a prova, o turno do
    /// Telegram perde o piso Read e ganha `bash`/`file_write`/envio de
    /// mensagem — foi exatamente a regressao que este teste guarda. #1910: a
    /// prova agora e o escopo do turno, e o teste roda dentro dele.
    #[tokio::test]
    async fn prova_do_dono_nao_zera_o_teto_de_capacidades() {
        let dir = tempfile::tempdir().expect("tempdir");
        let st = estado_com_dono(dir.path());
        let sid = "telegram-7978617919";
        st.hydrate_session_history(sid, Some("telegram"), Some("7978617919"))
            .await;
        let (provou, operador, teto) =
            crate::prova_do_dono::no_turno_do_telegram(&st, sid, 7978617919, "7978617919", async {
                (
                    crate::prova_do_dono::dono_provado_neste_turno(&st, sid, Some("7978617919")),
                    crate::channels_view::sessao_do_operador(&st, sid).await,
                    // Camada propria desde a fronteira de autorizacao
                    // (follow-up do #1666): e nela que o piso Read mora.
                    st.exec_context_for(sid, None)
                        .await
                        .teto_da_superficie
                        .is_some(),
                )
            })
            .await;
        assert!(
            provou,
            "a prova do dono precisa estar ativa para o teste valer"
        );
        assert!(
            !operador,
            "a prova do dono virou operador: o teto de capacidades caiu"
        );
        assert!(
            teto,
            "turno do dono do Telegram saiu sem teto de superficie"
        );
    }

    /// A chave de sessao do Telegram e montada **num lugar so**.
    ///
    /// Este teste existe porque a divergencia ja aconteceu: o GAR-202 migrou a
    /// execucao para chave UUID e deixou a camada de comandos montando
    /// `telegram-{chat_id}` a mao, em tres lugares. O resultado foi `/mode` e
    /// `/model` gravando numa linha que o runtime nunca lia — recurso que
    /// parece funcionar e nao funciona.
    ///
    /// Varre o fonte porque e o unico jeito de pegar a proxima copia antes de
    /// ela divergir: um teste de comportamento so falharia depois de alguem
    /// reintroduzir o bug e alguem mais notar.
    #[test]
    fn a_chave_do_telegram_e_montada_num_lugar_so() {
        use std::path::Path;

        let raiz = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut infratores = Vec::new();

        fn varrer(dir: &Path, infratores: &mut Vec<String>) {
            let Ok(entradas) = std::fs::read_dir(dir) else {
                return;
            };
            for e in entradas.flatten() {
                let caminho = e.path();
                if caminho.is_dir() {
                    varrer(&caminho, infratores);
                } else if caminho.extension().is_some_and(|x| x == "rs") {
                    let Ok(texto) = std::fs::read_to_string(&caminho) else {
                        continue;
                    };
                    // `state.rs` e a fonte unica; o resto nao pode montar.
                    if caminho.file_name().is_some_and(|f| f == "state.rs") {
                        continue;
                    }
                    if texto.contains("format!(\"telegram-{") {
                        infratores.push(caminho.display().to_string());
                    }
                }
            }
        }

        varrer(&raiz, &mut infratores);
        assert!(
            infratores.is_empty(),
            "a chave de sessao do Telegram foi montada fora do \
             `AppState::telegram_session_id`, que e como o GAR-202 ficou pela \
             metade: {infratores:?}"
        );
    }

    /// Todo canal que executa o agente respeita o modo escolhido (#988).
    ///
    /// Os wrappers `process_message_with_context` /
    /// `process_message_streaming_with_context` passam
    /// `ExecContext::default()` — nenhum modo, nenhuma politica. Enquanto o
    /// modo era so decoracao de prompt isso nao aparecia; depois que a
    /// `ToolPolicy` passou a valer no executor, usa-los virou uma assimetria
    /// que o usuario nao consegue ver: `/mode search` respondia "modo
    /// definido" no Slack, no Discord e no WhatsApp, e a restricao valia so no
    /// Telegram. Acreditar numa restricao que nao existe e pior que nao ter
    /// restricao.
    ///
    /// A varredura e do fonte porque o proximo canal e escrito copiando o
    /// anterior: um teste de comportamento so acusaria depois de alguem
    /// adicionar o canal, publicar, e outra pessoa reparar.
    ///
    /// `a2a.rs` e a excecao registrada: a sessao `a2a:{task_id}` nasce e morre
    /// na propria requisicao, entao nao ha modo escolhido para ler. O motivo
    /// esta escrito la.
    #[test]
    fn nenhum_canal_executa_o_agente_sem_o_modo_escolhido() {
        use std::path::Path;

        let raiz = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut infratores = Vec::new();

        fn varrer(dir: &Path, infratores: &mut Vec<String>) {
            let Ok(entradas) = std::fs::read_dir(dir) else {
                return;
            };
            for e in entradas.flatten() {
                let caminho = e.path();
                if caminho.is_dir() {
                    varrer(&caminho, infratores);
                } else if caminho.extension().is_some_and(|x| x == "rs") {
                    // `state.rs` carrega este teste, e o teste cita os nomes
                    // que procura; nao executa agente nenhum. `a2a.rs` e a
                    // excecao documentada no proprio arquivo.
                    if caminho
                        .file_name()
                        .is_some_and(|f| f == "state.rs" || f == "a2a.rs")
                    {
                        continue;
                    }
                    let Ok(texto) = std::fs::read_to_string(&caminho) else {
                        continue;
                    };
                    if texto.contains("process_message_with_context(")
                        || texto.contains("process_message_streaming_with_context(")
                    {
                        infratores.push(caminho.display().to_string());
                    }
                }
            }
        }

        varrer(&raiz, &mut infratores);
        assert!(
            infratores.is_empty(),
            "estes chamam o wrapper que descarta o modo escolhido; use \
             `process_message[_streaming]_with_agent_config` com \
             `state.exec_context_for(..).await`: \
             {infratores:?}"
        );
    }

    use super::*;
    use garraia_agents::AgentRuntime;

    // ─── #1462: id escolhido pelo cliente so alcanca superficie local ───

    fn superficies(canal: &str, tocaram: &[&str]) -> garraia_db::SessionSurfaces {
        garraia_db::SessionSurfaces {
            tenant_id: TENANT_DA_API.to_string(),
            channel_id: canal.to_string(),
            key_sources: Default::default(),
            token_sources: Default::default(),
            message_channels: tocaram.iter().map(|s| s.to_string()).collect(),
            unreadable_message_metadata: false,
            api_logout: false,
            unreadable_session_metadata: false,
        }
    }

    /// Tabela da regra: so as quatro superficies locais passam, em qualquer
    /// combinacao; qualquer canal de terceiro, o mobile, uma chave do Chat
    /// Sync ou um metadado ilegivel fecham a sessao.
    #[test]
    fn id_do_cliente_alcanca_so_superficies_locais() {
        for canal in ["api", "vscode", "web", "parrot"] {
            assert!(
                sessao_alcancavel_por_id_do_cliente(&superficies(canal, &[canal])),
                "{canal} sozinho e local"
            );
        }
        assert!(sessao_alcancavel_por_id_do_cliente(&superficies(
            "vscode",
            &["web", "api", "parrot"]
        )));

        for canal in [
            "telegram",
            "whatsapp",
            "whatsapp_linked",
            "discord",
            "imessage",
            "mobile",
            "a2a",
            "openclaw",
        ] {
            assert!(
                !sessao_alcancavel_por_id_do_cliente(&superficies(canal, &[canal])),
                "{canal} na linha fecha"
            );
            assert!(
                !sessao_alcancavel_por_id_do_cliente(&superficies("api", &["api", canal])),
                "{canal} num turno fecha, mesmo com a linha em api"
            );
        }

        let mut com_chave = superficies("api", &["api"]);
        com_chave.key_sources.insert("telegram".to_string());
        assert!(!sessao_alcancavel_por_id_do_cliente(&com_chave));

        let mut token_de_canal = superficies("web", &["web"]);
        token_de_canal.token_sources.insert("mobile".to_string());
        assert!(!sessao_alcancavel_por_id_do_cliente(&token_de_canal));

        let mut ilegivel = superficies("api", &["api"]);
        ilegivel.unreadable_message_metadata = true;
        assert!(!sessao_alcancavel_por_id_do_cliente(&ilegivel));
        let mut ilegivel = superficies("api", &["api"]);
        ilegivel.unreadable_session_metadata = true;
        assert!(!sessao_alcancavel_por_id_do_cliente(&ilegivel));
    }

    /// #2027: nos testes de unidade o `AppState::new` nao monta o estado sobre
    /// o config dir de quem roda `cargo test`. O config dir e um temporario do
    /// processo e o `data_dir`, de onde saem as raizes do MCP e o
    /// `data/workspace/`, fica dentro dele.
    #[tokio::test]
    async fn app_state_new_dos_testes_de_unidade_nao_usa_o_config_dir_padrao() {
        let st = AppState::new(
            AppConfig::default(),
            Arc::new(AgentRuntime::new()),
            ChannelRegistry::new(),
        );
        let data_dir = st
            .config
            .data_dir
            .clone()
            .expect("o AppState::new dos testes de unidade define o data_dir");
        let padrao = garraia_config::ConfigLoader::default_config_dir();
        assert!(
            !data_dir.starts_with(&padrao),
            "o data_dir {} esta no config dir padrao {}",
            data_dir.display(),
            padrao.display()
        );
        assert!(
            data_dir.starts_with(std::env::temp_dir()),
            "o data_dir {} devia estar no temp do sistema",
            data_dir.display()
        );
    }

    /// Em memoria a regra le `channel_id` e `canais_dos_turnos`; sem sessao
    /// e sem store, o id e novo e passa.
    #[tokio::test]
    async fn id_do_cliente_em_memoria_le_os_canais_dos_turnos() {
        let st = AppState::new(
            AppConfig::default(),
            Arc::new(AgentRuntime::new()),
            ChannelRegistry::new(),
        );
        assert!(st.id_de_sessao_do_cliente_alcanca("nova").await.unwrap());

        st.hydrate_session_history("do-web", Some("web"), None)
            .await;
        assert!(st.id_de_sessao_do_cliente_alcanca("do-web").await.unwrap());

        st.hydrate_session_history("do-telegram", Some("telegram"), Some("7"))
            .await;
        assert!(
            !st.id_de_sessao_do_cliente_alcanca("do-telegram")
                .await
                .unwrap()
        );

        // Uma sessao compartilhada (VS Code + Telegram) guarda os dois nomes:
        // o turno remoto fecha, mesmo que o ultimo a escrever seja local.
        st.hydrate_session_history("do-telegram", Some("vscode"), None)
            .await;
        assert!(
            !st.id_de_sessao_do_cliente_alcanca("do-telegram")
                .await
                .unwrap()
        );

        // `POST /api/sessions` com `agent_id` etiqueta a sessao em memoria
        // como `api:<agent>` (`api.rs`, `projects_handler.rs`): continua
        // sendo a superficie REST. A regra le a superficie ANTES do `:`.
        st.hydrate_session_history("do-api-com-agente", Some("api"), None)
            .await;
        st.sessions
            .get_mut("do-api-com-agente")
            .expect("sessao")
            .channel_id = Some("api:reachy_voice".to_string());
        assert!(
            st.id_de_sessao_do_cliente_alcanca("do-api-com-agente")
                .await
                .unwrap(),
            "api:<agent> e a superficie REST"
        );

        // O mesmo corte NAO alarga nada: um prefixo de canal segue fechado.
        st.hydrate_session_history("do-telegram-etiquetado", Some("api"), None)
            .await;
        st.sessions
            .get_mut("do-telegram-etiquetado")
            .expect("sessao")
            .channel_id = Some("telegram:123".to_string());
        assert!(
            !st.id_de_sessao_do_cliente_alcanca("do-telegram-etiquetado")
                .await
                .unwrap()
        );
    }

    // ─── issue #922: continuidade sobrevive à perda da sessão em memória ───

    fn state_with_store(dir: &std::path::Path) -> AppState {
        let store = SessionStore::open(&dir.join("sessions.db")).expect("abrir store");
        let store = Arc::new(Mutex::new(store));
        let mut st = AppState::new(
            AppConfig::default(),
            Arc::new(AgentRuntime::new()),
            ChannelRegistry::new(),
        );
        st.set_session_store(Arc::clone(&store));
        st.set_chat_session_manager(Arc::new(ChatSessionManager::new(store)));
        st
    }

    /// O `working_dir` da sessao chega ao `ExecContext` — com e sem modo.
    ///
    /// Antes, `exec_context_for` montava o contexto so com objetivo e modo, e
    /// o diretorio que `POST /api/sessions` grava em `SessionState` morria ali.
    /// Este teste cobre os dois ramos da funcao, porque o bug era justamente
    /// um ramo lembrar de um campo e o outro nao.
    #[tokio::test]
    async fn working_dir_da_sessao_chega_ao_exec_context() {
        let dir = tempfile::tempdir().unwrap();
        let st = state_with_store(dir.path());
        let sid = "sessao-com-diretorio";
        st.hydrate_session_history(sid, Some("api"), None).await;

        assert_eq!(
            st.exec_context_for(sid, None).await.working_dir,
            None,
            "sessao sem diretorio nao inventa um"
        );

        st.sessions
            .get_mut(sid)
            .expect("sessao hidratada")
            .working_dir = Some("/tmp/garra-projeto".to_string());

        // Sem modo escolhido: ramo do early-return.
        let exec = st.exec_context_for(sid, None).await;
        assert_eq!(exec.working_dir.as_deref(), Some("/tmp/garra-projeto"));
        assert_eq!(exec.agent_mode, None);

        // Com modo escolhido: ramo que monta pelo perfil.
        {
            let store = st.session_store.as_ref().expect("store").lock().await;
            store.set_agent_mode(sid, "search").expect("gravar o modo");
        }
        let exec = st.exec_context_for(sid, None).await;
        assert_eq!(exec.working_dir.as_deref(), Some("/tmp/garra-projeto"));
        assert_eq!(exec.agent_mode.as_deref(), Some("search"));
    }

    /// O objetivo da sessao chega ao `ExecContext` (#983).
    ///
    /// O criterio de aceite pede que o runtime receba o objetivo
    /// **explicitamente**, e nao concatenado no prompt por quem chama. Este
    /// teste percorre o caminho: gravar, montar o contexto, e conferir que o
    /// campo veio — inclusive junto com um modo, porque os dois moram no mesmo
    /// metadado.
    #[tokio::test]
    async fn objetivo_da_sessao_chega_ao_exec_context() {
        let dir = tempfile::tempdir().unwrap();
        let st = state_with_store(dir.path());
        let sid = "sessao-com-objetivo";
        st.hydrate_session_history(sid, Some("api"), None).await;

        assert_eq!(
            st.exec_context_for(sid, Some("u1")).await.goal,
            None,
            "sem objetivo definido, o campo fica vazio"
        );

        {
            let store = st.session_store.as_ref().expect("store").lock().await;
            store
                .set_session_goal(sid, "u1", "revisar a seguranca do gateway")
                .expect("gravar o objetivo");
            store.set_agent_mode(sid, "search").expect("gravar o modo");
        }

        let exec = st.exec_context_for(sid, Some("u1")).await;
        assert_eq!(exec.goal.as_deref(), Some("revisar a seguranca do gateway"));
        assert_eq!(
            exec.agent_mode.as_deref(),
            Some("search"),
            "o objetivo nao pode ter apagado o modo"
        );

        // E sobrevive ao turno, como o modo.
        st.persist_turn(sid, Some("api"), None, "oi", "ola!").await;
        assert_eq!(
            st.exec_context_for(sid, Some("u1")).await.goal.as_deref(),
            Some("revisar a seguranca do gateway"),
            "o persist_turn apagou o objetivo"
        );
    }

    /// Um modo customizado escolhido chega ao `ExecContext` como perfil (#986).
    ///
    /// O CRUD existia e a execucao nunca o lia. Este teste percorre o caminho
    /// inteiro: criar no banco, selecionar como modo da sessao, e conferir que
    /// o `ExecContext` do turno traz o perfil com o override aplicado — nao so
    /// o nome.
    #[tokio::test]
    async fn modo_customizado_escolhido_chega_ao_exec_context() {
        let dir = tempfile::tempdir().unwrap();
        let st = state_with_store(dir.path());
        let sid = "sessao-modo-custom";
        st.hydrate_session_history(sid, Some("api"), None).await;

        {
            let store = st.session_store.as_ref().expect("store").lock().await;
            store
                .create_custom_mode(
                    CUSTOM_MODE_USER_ID,
                    "Rust Strict",
                    None,
                    "code",
                    &serde_json::json!({ "deny": ["bash"] }),
                    None,
                    &serde_json::json!({}),
                )
                .expect("criar modo customizado");
            store
                .set_agent_mode(sid, "Rust Strict")
                .expect("selecionar o modo");
        }

        let exec = st.exec_context_for(sid, Some("u1")).await;
        assert_eq!(exec.agent_mode.as_deref(), Some("Rust Strict"));
        let perfil = exec
            .custom_profile
            .as_ref()
            .expect("o perfil customizado tem de vir resolvido");
        assert_eq!(perfil.base_mode.as_deref(), Some("code"));
        assert!(perfil.tool_policy.denied.contains(&"bash".to_string()));

        // E o portao do turno usa esse perfil.
        let g = garraia_agents::modes::ToolGate::para_o_turno(&exec, "escreve uma funcao");
        assert!(!g.permite("bash"), "o override do modo customizado vale");
        assert!(g.permite("file_write"), "o resto do `code` fica");
    }

    /// Nome nativo nunca vira consulta ao banco de modos customizados.
    ///
    /// Alem de poupar a consulta, e o que impede um modo customizado chamado
    /// `code` de sequestrar o nativo.
    #[tokio::test]
    async fn modo_nativo_nao_e_sequestrado_por_customizado_homonimo() {
        let dir = tempfile::tempdir().unwrap();
        let st = state_with_store(dir.path());
        let sid = "sessao-homonimo";
        st.hydrate_session_history(sid, Some("api"), None).await;

        {
            let store = st.session_store.as_ref().expect("store").lock().await;
            store
                .create_custom_mode(
                    CUSTOM_MODE_USER_ID,
                    "code",
                    None,
                    "search",
                    &serde_json::json!({ "deny": ["file_write"] }),
                    None,
                    &serde_json::json!({}),
                )
                .expect("criar homonimo");
            store.set_agent_mode(sid, "code").expect("selecionar");
        }

        let exec = st.exec_context_for(sid, Some("u1")).await;
        assert!(
            exec.custom_profile.is_none(),
            "o nativo `code` decide antes de consultar o banco"
        );
        let g = garraia_agents::modes::ToolGate::para_o_turno(&exec, "oi");
        assert!(g.permite("file_write"), "o `code` nativo permite escrita");
    }

    /// O modo escolhido sobrevive ao turno inteiro (#988).
    ///
    /// Esta e a sequencia real de producao, na ordem em que ela acontece:
    /// `/mode search` grava, o turno roda, e o `persist_turn` do fim do turno
    /// faz upsert da sessao. Enquanto o upsert substituia o metadado inteiro
    /// por `{"continuity_key": ...}`, esse ultimo passo apagava a escolha —
    /// e a mensagem seguinte rodava sem politica, com o usuario acreditando
    /// estar restrito.
    ///
    /// A sonda no binario nao pegou: sem provider de LLM o turno falhava antes
    /// e o `persist_turn` nunca rodava. Foi a auditoria que achou, lendo o SQL.
    #[tokio::test]
    async fn o_modo_escolhido_sobrevive_ao_persist_turn() {
        let dir = tempfile::tempdir().unwrap();
        let st = state_with_store(dir.path());
        let sid = "sessao-com-modo";

        st.hydrate_session_history(sid, Some("vscode"), Some("u1"))
            .await;
        {
            let store = st.session_store.as_ref().expect("store").lock().await;
            store.set_agent_mode(sid, "search").expect("gravar o modo");
        }
        assert_eq!(
            st.chosen_agent_mode_for(sid).await,
            Some("search".to_string()),
            "pre-condicao: o modo foi gravado"
        );

        st.persist_turn(sid, Some("vscode"), Some("u1"), "oi", "ola!")
            .await;

        assert_eq!(
            st.chosen_agent_mode_for(sid).await,
            Some("search".to_string()),
            "o persist_turn apagou a escolha do usuario"
        );

        // E numa instancia nova, como depois de um restart do gateway.
        let fresh = state_with_store(dir.path());
        assert_eq!(
            fresh.chosen_agent_mode_for(sid).await,
            Some("search".to_string()),
            "a escolha nao sobreviveu ao restart"
        );
    }

    /// O mecanismo em que os dois lados da #922 se apoiam: um turno
    /// persistido volta por `hydrate_session_history` + `session_history`
    /// numa instância **nova**, sem nada em memória. Se este par quebrar, a
    /// correção do `mobile_chat` e a re-adoção no WS voltam a entregar vazio.
    #[tokio::test]
    async fn a_persisted_turn_comes_back_in_a_fresh_state() {
        let dir = tempfile::tempdir().unwrap();
        let sid = "sessao-de-teste";

        {
            let st = state_with_store(dir.path());
            st.persist_turn(sid, Some("mobile"), Some("u1"), "oi", "olá!")
                .await;
        } // instância morre — como num restart do gateway

        let fresh = state_with_store(dir.path());
        assert!(
            fresh.session_history(sid).is_empty(),
            "sem hidratar, a sessão nova não sabe de nada"
        );

        fresh
            .hydrate_session_history(sid, Some("mobile"), Some("u1"))
            .await;
        let history = fresh.session_history(sid);
        assert_eq!(history.len(), 2, "histórico = {history:?}");
        let texts: Vec<&str> = history
            .iter()
            .filter_map(|m| match &m.content {
                garraia_agents::MessagePart::Text(t) => Some(t.as_str()),
                _ => None,
            })
            .collect();
        assert!(texts.contains(&"oi"), "textos = {texts:?}");
        assert!(texts.contains(&"olá!"), "textos = {texts:?}");
    }

    /// `adopt_verified_session` traz o id de volta para a memória sem inventar
    /// histórico — quem carrega o histórico é a hidratação, logo em seguida.
    #[test]
    fn adopting_a_session_marks_it_connected_and_empty() {
        let st = AppState::new(
            AppConfig::default(),
            Arc::new(AgentRuntime::new()),
            ChannelRegistry::new(),
        );
        assert!(!st.resume_session("s-nova"), "não existe ainda");

        st.adopt_verified_session("s-nova");
        assert!(st.resume_session("s-nova"), "agora existe e retoma");
        assert!(st.session_history("s-nova").is_empty());
    }

    /// A regra de readocao REST: toda marca tem de ser a que a superficie
    /// REST grava. Cada linha da tabela troca uma marca so, para uma regra que
    /// olhe menos fontes do que deveria falhar aqui.
    #[test]
    fn so_volta_do_disco_a_sessao_que_so_a_api_gravou() {
        use std::collections::BTreeSet;
        let um = |s: &str| BTreeSet::from([s.to_string()]);
        let so_api = garraia_db::SessionSurfaces {
            tenant_id: TENANT_DA_API.to_string(),
            channel_id: CANAL_DA_API.to_string(),
            key_sources: BTreeSet::new(),
            token_sources: um(CANAL_DA_API),
            message_channels: um(CANAL_DA_API),
            unreadable_message_metadata: false,
            api_logout: false,
            unreadable_session_metadata: false,
        };
        assert!(sessao_so_da_api(&so_api));
        assert!(sessao_readotavel_pela_api(&so_api));
        assert!(
            sessao_so_da_api(&garraia_db::SessionSurfaces {
                token_sources: BTreeSet::new(),
                message_channels: BTreeSet::new(),
                ..so_api.clone()
            }),
            "sessao da API recem-criada, sem turno nem token"
        );

        let casos: Vec<(&str, garraia_db::SessionSurfaces)> = vec![
            (
                "ultimo canal do cli",
                garraia_db::SessionSurfaces {
                    channel_id: "cli".to_string(),
                    ..so_api.clone()
                },
            ),
            (
                "prefixo parecido nao e o canal",
                garraia_db::SessionSurfaces {
                    channel_id: "api:reachy".to_string(),
                    ..so_api.clone()
                },
            ),
            (
                "outro tenant",
                garraia_db::SessionSurfaces {
                    tenant_id: "tenant-a".to_string(),
                    ..so_api.clone()
                },
            ),
            (
                "chave do Chat Sync",
                garraia_db::SessionSurfaces {
                    key_sources: um("telegram"),
                    ..so_api.clone()
                },
            ),
            (
                // A REST nunca mapeia chave externa; nem a da fonte `api` do
                // Chat Sync e dela.
                "chave do Chat Sync com fonte api",
                garraia_db::SessionSurfaces {
                    key_sources: um(CANAL_DA_API),
                    ..so_api.clone()
                },
            ),
            (
                "token do WS",
                garraia_db::SessionSurfaces {
                    token_sources: um("web"),
                    ..so_api.clone()
                },
            ),
            (
                "turno gravado por outro canal",
                garraia_db::SessionSurfaces {
                    message_channels: BTreeSet::from([
                        CANAL_DA_API.to_string(),
                        "whatsapp".to_string(),
                    ]),
                    ..so_api.clone()
                },
            ),
            (
                "metadado ilegivel",
                garraia_db::SessionSurfaces {
                    unreadable_message_metadata: true,
                    ..so_api.clone()
                },
            ),
        ];
        for (caso, s) in casos {
            assert!(!sessao_so_da_api(&s), "{caso}: {s:?}");
            assert!(!sessao_readotavel_pela_api(&s), "{caso}: {s:?}");
        }

        // So da API, mas encerrada pelo `DELETE` — ou sem como saber: a
        // superficie e a da API e mesmo assim nao volta do disco.
        for (caso, s) in [
            (
                "marca de logout",
                garraia_db::SessionSurfaces {
                    api_logout: true,
                    ..so_api.clone()
                },
            ),
            (
                "metadado da linha ilegivel",
                garraia_db::SessionSurfaces {
                    unreadable_session_metadata: true,
                    ..so_api.clone()
                },
            ),
        ] {
            assert!(sessao_so_da_api(&s), "{caso}: a superficie e a da API");
            assert!(!sessao_readotavel_pela_api(&s), "{caso}: {s:?}");
        }
    }

    /// #1462: em memoria, `sessao_da_api` aplica a regra das superficies
    /// locais. Ate entao o ramo retornava cedo sem olhar superficie, e a
    /// sessao de um canal — que esta em memoria no caso normal — era servida
    /// pela rota REST por id.
    #[tokio::test]
    async fn sessao_em_memoria_de_outra_superficie_nao_e_da_api() {
        let dir = tempfile::tempdir().unwrap();
        let st = state_with_store(dir.path());
        st.hydrate_session_history("telegram-7", Some("telegram"), Some("7"))
            .await;
        assert_eq!(
            st.sessao_da_api("telegram-7").await.expect("ler"),
            SessaoDaApi::NaoEncontrada,
            "sessao de canal em memoria: o mesmo 404 de id inexistente"
        );
        st.hydrate_session_history("mobile-u1", Some("mobile"), Some("u1"))
            .await;
        assert_eq!(
            st.sessao_da_api("mobile-u1").await.expect("ler"),
            SessaoDaApi::NaoEncontrada
        );
        // Sessao local em memoria segue servida — inclusive a etiquetada com
        // `agent_id` (`api:<agent>`), que e a mesma superficie REST.
        st.hydrate_session_history("do-web", Some("web"), None)
            .await;
        assert_eq!(
            st.sessao_da_api("do-web").await.expect("ler"),
            SessaoDaApi::EmMemoria
        );
        st.hydrate_session_history("do-api", Some("api"), None)
            .await;
        st.sessions.get_mut("do-api").unwrap().channel_id = Some("api:reachy".to_string());
        assert_eq!(
            st.sessao_da_api("do-api").await.expect("ler"),
            SessaoDaApi::EmMemoria
        );
        assert_eq!(
            st.sessao_da_api("nunca-existiu").await.expect("ler"),
            SessaoDaApi::NaoEncontrada
        );
        // Sem banco nao ha de onde readotar.
        assert_eq!(
            test_state().sessao_da_api("qualquer").await.expect("ler"),
            SessaoDaApi::NaoEncontrada
        );
    }

    /// #1462: a leitura do operador le de qualquer sessao, em memoria ou so
    /// no disco, e nao hidrata — a linha do canal fica como estava.
    #[tokio::test]
    async fn historico_de_qualquer_sessao_le_memoria_e_disco_sem_hidratar() {
        let dir = tempfile::tempdir().unwrap();
        let st = state_with_store(dir.path());
        let sid = "telegram-77";
        st.hydrate_session_history(sid, Some("telegram"), Some("77"))
            .await;
        st.persist_turn(sid, Some("telegram"), Some("77"), "oi", "ola")
            .await;

        let em_memoria = st
            .historico_de_qualquer_sessao(sid)
            .await
            .expect("ler")
            .expect("existe");
        assert_eq!(em_memoria.len(), 2);

        st.sessions.remove(sid);
        let do_disco = st
            .historico_de_qualquer_sessao(sid)
            .await
            .expect("ler")
            .expect("existe no disco");
        assert_eq!(do_disco.len(), 2);
        assert!(!st.sessions.contains_key(sid), "nao hidratou");
        let superficies = st
            .session_store
            .as_ref()
            .unwrap()
            .lock()
            .await
            .get_session_surfaces(sid)
            .unwrap()
            .unwrap();
        assert_eq!(superficies.channel_id, "telegram", "linha intacta");

        assert!(
            st.historico_de_qualquer_sessao("nunca-existiu")
                .await
                .expect("ler")
                .is_none()
        );
        // Sem banco: so o que estiver em memoria.
        let sem_banco = test_state();
        assert!(
            sem_banco
                .historico_de_qualquer_sessao("x")
                .await
                .expect("ler")
                .is_none()
        );
    }
    use garraia_channels::ChannelRegistry;
    use garraia_config::AppConfig;

    fn test_state() -> AppState {
        AppState::new(
            AppConfig::default(),
            Arc::new(AgentRuntime::new()),
            ChannelRegistry::new(),
        )
    }

    /// Estado montado sobre um config dir de teste (o mesmo caminho que a
    /// casca usa com o diretorio escolhido na tela).
    fn estado_em(dir: &std::path::Path) -> AppState {
        let config = AppConfig {
            data_dir: Some(dir.join("data")),
            ..Default::default()
        };
        AppState::with_config_dir(
            config,
            Arc::new(AgentRuntime::new()),
            ChannelRegistry::new(),
            dir,
        )
    }

    // ── #2085 S02: identidade da instalacao relatada pelo processo vivo ──
    //
    // A conferência pós-restart precisa de um fato que só o processo vivo
    // pode dar. Ler `instalacao.id` por request faria um processo antigo
    // (binário velho ainda no ar) relatar a identidade NOVA que o atualizador
    // gravou — a conferência aprovaria sem restart nenhum. O relato tem de ser
    // o do boot.

    #[test]
    fn identidade_da_instalacao_e_a_do_boot_e_nao_a_do_disco_de_agora() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(
            dir.path().join("instalacao.id"),
            "instalacao-de-teste-2085\n",
        )
        .expect("grava identidade");
        let st = estado_em(dir.path());
        assert_eq!(
            st.instalacao_id.as_deref(),
            Some("instalacao-de-teste-2085"),
            "o processo relata a identidade que carregou no boot"
        );

        std::fs::write(dir.path().join("instalacao.id"), "outra-instalacao-2085\n")
            .expect("troca identidade com o processo vivo");
        assert_eq!(
            st.instalacao_id.as_deref(),
            Some("instalacao-de-teste-2085"),
            "processo antigo nao pode reivindicar a identidade nova do disco"
        );
    }

    #[test]
    fn instalacao_sem_identidade_nao_relata_id() {
        let dir = tempfile::tempdir().expect("tempdir");
        let st = estado_em(dir.path());
        assert_eq!(
            st.instalacao_id, None,
            "sem identidade legivel nao ha relato"
        );
    }

    #[test]
    fn create_session_returns_unique_ids() {
        let state = test_state();
        let id1 = state.create_session();
        let id2 = state.create_session();
        assert_ne!(id1, id2);
        assert_eq!(state.sessions.len(), 2);
    }

    #[test]
    fn disconnect_and_resume_session_round_trip() {
        let state = test_state();
        let id = state.create_session();

        // Initially connected
        assert!(state.sessions.get(&id).unwrap().connected);

        state.disconnect_session(&id);
        assert!(!state.sessions.get(&id).unwrap().connected);

        let resumed = state.resume_session(&id);
        assert!(resumed);
        assert!(state.sessions.get(&id).unwrap().connected);
    }

    #[test]
    fn resume_nonexistent_session_returns_false() {
        let state = test_state();
        assert!(!state.resume_session("does-not-exist"));
    }

    #[test]
    fn cleanup_expired_sessions_removes_only_disconnected_expired() {
        let state = test_state();

        // Create two sessions; record their last_active timestamps
        let active_id = state.create_session();
        let expired_id = state.create_session();

        // Disconnect the expired session. Its last_active is set to Instant::now()
        // at creation time. We simulate expiry by running cleanup with a "now"
        // 2 hours in the future, which avoids subtracting from Instant (UB on
        // systems that have been running < 2 h).
        state.disconnect_session(&expired_id);
        let future_now = Instant::now() + Duration::from_secs(7200);

        let removed = state.cleanup_expired_sessions_at(future_now);
        assert_eq!(removed, 1);
        assert!(state.sessions.contains_key(&active_id));
        assert!(!state.sessions.contains_key(&expired_id));
    }

    #[test]
    fn cleanup_does_not_remove_connected_sessions() {
        let state = test_state();
        let id = state.create_session();

        // Session is still connected. Even with a "now" 2 hours in the future
        // the connected session must NOT be removed.
        let future_now = Instant::now() + Duration::from_secs(7200);

        let removed = state.cleanup_expired_sessions_at(future_now);
        assert_eq!(removed, 0);
        assert!(state.sessions.contains_key(&id));
    }

    #[test]
    fn session_history_returns_empty_for_unknown_session() {
        let state = test_state();
        let history = state.session_history("nonexistent");
        assert!(history.is_empty());
    }

    #[test]
    fn continuity_key_with_shared_continuity_enabled() {
        let mut config = AppConfig::default();
        config.memory.shared_continuity = true;
        let state = AppState::new(
            config,
            Arc::new(AgentRuntime::new()),
            ChannelRegistry::new(),
        );
        let key = state.continuity_key();
        assert_eq!(key, Some("bus:shared-global".to_string()));
    }

    #[test]
    fn continuity_key_with_shared_continuity_disabled() {
        let mut config = AppConfig::default();
        config.memory.shared_continuity = false;
        let state = AppState::new(
            config,
            Arc::new(AgentRuntime::new()),
            ChannelRegistry::new(),
        );
        let key = state.continuity_key();
        assert_eq!(key, None);
    }

    // ── Plan 0046 slice 3: JWT secret getter behaviour ────────────────────

    #[test]
    fn jwt_signing_secret_fails_when_auth_config_absent() {
        // Fresh AppState without `set_auth_config` → fail-closed sentinel.
        let state = test_state();
        let err = state
            .jwt_signing_secret()
            .expect_err("expected AuthConfigMissing");
        // Sentinel is zero-sized; asserting the Debug output is stable.
        assert_eq!(
            format!("{err:?}"),
            "AuthConfigMissing",
            "sentinel must be the bare type marker"
        );
    }

    #[test]
    fn jwt_signing_secret_returns_configured_secret() {
        use garraia_config::AuthConfig;
        use secrecy::{ExposeSecret, SecretString};

        let mut state = test_state();
        let cfg = AuthConfig {
            jwt_secret: SecretString::from("J".repeat(32)),
            refresh_hmac_secret: SecretString::from("r".repeat(32)),
            login_database_url: SecretString::from(
                "postgres://garraia_login:pw@localhost/garraia".to_string(),
            ),
            signup_database_url: SecretString::from(
                "postgres://garraia_signup:pw@localhost/garraia".to_string(),
            ),
            app_database_url: None,
            purge_database_url: None,
        };
        state.set_auth_config(Arc::new(cfg));

        let got = state.jwt_signing_secret().expect("should be Some");
        assert_eq!(got.expose_secret(), "J".repeat(32));
    }
}
