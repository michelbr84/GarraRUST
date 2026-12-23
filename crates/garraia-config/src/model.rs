use secrecy::{ExposeSecret, SecretString};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default)]
    pub gateway: GatewayConfig,

    #[serde(default)]
    pub channels: HashMap<String, ChannelConfig>,

    #[serde(default)]
    pub llm: HashMap<String, LlmProviderConfig>,

    #[serde(default)]
    pub embeddings: HashMap<String, EmbeddingProviderConfig>,

    #[serde(default)]
    pub memory: MemoryConfig,

    #[serde(default)]
    pub agent: AgentConfig,

    #[serde(default)]
    pub data_dir: Option<PathBuf>,

    #[serde(default)]
    pub log_level: Option<String>,

    #[serde(default)]
    pub mcp: HashMap<String, McpServerConfig>,

    /// Named agent configurations for multi-agent routing.
    /// If empty, the single `agent:` block is used as "default".
    #[serde(default)]
    pub agents: HashMap<String, NamedAgentConfig>,

    /// Voice (TTS/STT) configuration.
    #[serde(default)]
    pub voice: VoiceConfig,

    /// Per-type timeout configuration.
    #[serde(default)]
    pub timeouts: TimeoutConfig,

    /// GAR-261: File-system glob and ignore configuration.
    #[serde(default)]
    pub fs: FsConfig,

    /// #1227 (slice 5): retencao do ledger de runs de agente
    /// (`agent_runs`). Secao de topo, e nao `agents.runs_retention_days`:
    /// `agents` e um mapa de agentes nomeados, e a chave viraria um agente.
    #[serde(default)]
    pub runs: RunsConfig,

    /// GAR-379 slice 2 (plan 0042) — typed overrides for the mobile
    /// chat stack. Currently carries only the assistant persona; future
    /// slices will fold in more mobile-specific runtime knobs.
    #[serde(default)]
    pub mobile: MobileConfig,

    /// Plan 0044 (GAR-395 slice 2) — object storage backend selection.
    /// Consumed by `garraia-gateway` bootstrap to construct the
    /// `ObjectStore` trait object that the tus PATCH commit flow uses.
    #[serde(default)]
    pub storage: StorageConfig,

    /// Plan 0046 (GAR-379 slice 3) — non-secret auth knobs (JWT algorithm,
    /// access/refresh TTLs, metrics-token hint). Secrets stay env-only
    /// (plan 0046 §5.1) — see [`crate::AuthConfig`] for the env contract.
    #[serde(default)]
    pub auth: AuthSection,

    /// ADR 0020 / #1126 — transporte de hardware (adapter MQTT). `None`
    /// (o default) = nenhum transporte compilado/configurado; o registry
    /// de dispositivos segue vazio (fail-closed).
    #[serde(default)]
    pub hardware: HardwareConfig,

    /// ADR 0024 / #1329 — perfil de execucao (`standard` | `isolated-pod`).
    /// Secao ausente = `standard` = comportamento de hoje. A env
    /// `GARRAIA_EXECUTION_PROFILE` vence o arquivo e e aplicada pelo
    /// `ConfigLoader`, nunca por `Default`. Ver [`crate::execution`].
    #[serde(default)]
    pub execution: crate::execution::ExecutionConfig,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            gateway: GatewayConfig::default(),
            channels: HashMap::new(),
            llm: HashMap::new(),
            embeddings: HashMap::new(),
            memory: MemoryConfig::default(),
            agent: AgentConfig::default(),
            data_dir: None,
            log_level: Some("info".to_string()),
            mcp: HashMap::new(),
            agents: HashMap::new(),
            voice: VoiceConfig::default(),
            timeouts: TimeoutConfig::default(),
            fs: FsConfig::default(),
            runs: RunsConfig::default(),
            mobile: MobileConfig::default(),
            storage: StorageConfig::default(),
            auth: AuthSection::default(),
            hardware: HardwareConfig::default(),
            execution: crate::execution::ExecutionConfig::default(),
        }
    }
}

/// ADR 0020 / #1126 — configuração do transporte de hardware.
///
/// Hoje os adapters MQTT e Home Assistant; adapters futuros (#1130
/// Serial/GPIO) entram como campos aditivos desta seção.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HardwareConfig {
    /// Adapter MQTT (rumqttc). `None` = sem MQTT — o gateway não sobe o
    /// loop de descoberta e o registry fica vazio (fail-closed).
    #[serde(default)]
    pub mqtt: Option<MqttConfig>,
    /// Adapter Home Assistant (REST + WebSocket). `None` = sem HA — o
    /// registry não ganha as entidades do hub (fail-closed).
    #[serde(default)]
    pub home_assistant: Option<HaConfig>,
    /// Motor de automações (#1128). `None` = sem automações — o motor não
    /// sobe e nenhum arquivo de regra é lido (fail-closed).
    #[serde(default)]
    pub automations: Option<AutomationsConfig>,
}

/// ADR 0020 / #1128 — configuração do motor de automações.
///
/// As regras são arquivos declarativos TOML/JSON versionáveis no `dir`; o
/// teto de risco (`risk_ceiling`) é a policy do que uma automação pode
/// pedir — o análogo dos modos do runtime para quem não está no chat. R3 e
/// acima **não é configurável**: automação roda desacompanhada, não há quem
/// confirme (approval que ninguém pode dar não é approval).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutomationsConfig {
    /// Diretório com os arquivos de regras (`*.toml`/`*.json`). Caminho
    /// relativo resolve contra o data dir efetivo (ver
    /// [`AppConfig::automations_dir`]).
    pub dir: String,
    /// Teto de risco das execuções: `"r0"`, `"r1"` ou `"r2"`. Default
    /// `"r1"` — power/brightness/temperature sem confirmação; covers só
    /// com o teto explicitamente em `"r2"`.
    #[serde(default = "default_risk_ceiling")]
    pub risk_ceiling: String,
}

fn default_risk_ceiling() -> String {
    "r1".to_string()
}

/// Conexão com o broker MQTT (#1126). Credencial de senha é **write-only**:
/// config carrega o nome da env var, nunca o valor — mesma disciplina do
/// settings registry ("secrets are write-only — value never echoed back").
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MqttConfig {
    /// Endereço do broker, `host:port` (ex.: `"127.0.0.1:1883"`).
    pub broker: String,
    /// Usuário do broker, quando o broker exige autenticação.
    #[serde(default)]
    pub username: Option<String>,
    /// Nome da env var que guarda a senha. `None` = conexão anônima
    /// (aceitável em brokers locais sem ACL).
    #[serde(default)]
    pub password_env: Option<String>,
    /// Prefixo do client id MQTT (o pid completa a unicidade). Default
    /// `"garra"`.
    #[serde(default = "default_mqtt_client_prefix")]
    pub client_id_prefix: String,
}

fn default_mqtt_client_prefix() -> String {
    "garra".to_string()
}

/// Conexão com o Home Assistant (#1127). O `token_env` é **obrigatório** —
/// a API do HA não tem modo anônimo e o long-lived access token é
/// credencial de admin do hub. Write-only como o resto: config carrega o
/// nome da env, o boot resolve o valor e **nunca loga**.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HaConfig {
    /// URL base do HA, com esquema e porta (`"http://homeassistant.local:8123"`).
    /// A chamada REST passa pelo guard de SSRF (`vet_url` + `pinned_client`
    /// com `IpScope::AllowPrivate` — o HA é alvo legítimo da LAN, e o guard
    /// ainda bloqueia link-local/CGNAT/multicast).
    pub url: String,
    /// Nome da env var que guarda o long-lived access token. Obrigatório
    /// e não vazio — sem token, o adapter nem sobe.
    pub token_env: String,
}

/// Non-secret auth knobs (plan 0046 / GAR-379 slice 3).
///
/// Secrets (`jwt_secret`, `refresh_hmac_secret`, metrics token) are
/// **never** stored in the config file — they are loaded exclusively
/// from environment variables via [`crate::AuthConfig`]. See
/// `docs/auth-config.md` for the full precedence matrix.
///
/// Fields here drive operational behavior that is safe to commit to
/// source control: which JWT algorithm to accept, how long access and
/// refresh tokens live, and a documentation-only hint about the
/// metrics-token rotation cadence.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthSection {
    /// JWT signing algorithm. Only `"HS256"` is accepted today; any
    /// other value is flagged as a validation error by `config check`.
    /// Plan 0046 §5.5.
    #[serde(default = "default_jwt_algorithm")]
    pub jwt_algorithm: String,

    /// Lifetime of an issued access JWT in seconds. Must be in the
    /// inclusive range `[60, 86_400]` (1 min .. 24 h). Default: `900`
    /// (15 min) matches the `garraia-auth` HS256 issuer.
    #[serde(default = "default_access_token_ttl_secs")]
    pub access_token_ttl_secs: u32,

    /// Lifetime of a refresh token (opaque, HMAC-signed) in seconds.
    /// Must be in the inclusive range `[60, 2_592_000]` (1 min .. 30
    /// days) **and** `>= access_token_ttl_secs`. Default: `604_800`
    /// (7 days).
    #[serde(default = "default_refresh_token_ttl_secs")]
    pub refresh_token_ttl_secs: u32,

    /// Documentation-only hint in seconds for how frequently operators
    /// are expected to rotate `GARRAIA_METRICS_TOKEN`. `0` (default)
    /// means "indefinite". Not consumed by runtime code; surfaced by
    /// `config check` as a soft signal.
    #[serde(default)]
    pub metrics_token_ttl_hint_secs: u32,
}

fn default_jwt_algorithm() -> String {
    "HS256".to_string()
}

fn default_access_token_ttl_secs() -> u32 {
    900
}

fn default_refresh_token_ttl_secs() -> u32 {
    604_800
}

impl Default for AuthSection {
    fn default() -> Self {
        Self {
            jwt_algorithm: default_jwt_algorithm(),
            access_token_ttl_secs: default_access_token_ttl_secs(),
            refresh_token_ttl_secs: default_refresh_token_ttl_secs(),
            metrics_token_ttl_hint_secs: 0,
        }
    }
}

/// Minimum / maximum for `AuthSection::access_token_ttl_secs`.
pub const AUTH_ACCESS_TTL_MIN_SECS: u32 = 60;
pub const AUTH_ACCESS_TTL_MAX_SECS: u32 = 86_400;

/// Minimum / maximum for `AuthSection::refresh_token_ttl_secs`.
pub const AUTH_REFRESH_TTL_MIN_SECS: u32 = 60;
pub const AUTH_REFRESH_TTL_MAX_SECS: u32 = 2_592_000;

/// Algorithms that `AuthSection::jwt_algorithm` may take. Kept as a
/// static list so `check.rs` + docs stay in sync.
pub const AUTH_SUPPORTED_JWT_ALGORITHMS: &[&str] = &["HS256"];

/// Mobile-chat runtime overrides (plan 0042).
///
/// Currently carries only the assistant `persona` — a multi-line
/// system prompt injected into the agent runtime for the mobile
/// app's `/chat` endpoint. When absent, the gateway falls back to
/// the `GARRA_MOBILE_PERSONA` env var, then to a built-in default
/// shipped with the binary.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MobileConfig {
    /// Plan 0042 §5.1 — authoritative persona string. When `Some`,
    /// precedence is config > env > default.
    #[serde(default)]
    pub persona: Option<String>,
}

/// Object storage backend configuration (plan 0044 / GAR-395 slice 2).
///
/// Three backends supported — same set documented in ADR 0004:
///
/// - `local`: filesystem-backed `LocalFs`. Default. Uses
///   [`StorageConfig::local_fs_root`] as the base directory.
/// - `s3`: AWS S3 or S3-compatible (MinIO). Requires
///   [`StorageConfig::s3`] to be populated and the gateway to be built
///   with `garraia-storage/storage-s3`. Without the feature, validation
///   warns the operator.
/// - `none`: no backend wired; tus PATCH commit answers 503.
///
/// `staging_dir` is the filesystem path where partial tus uploads are
/// appended. Required for any backend (the tus PATCH commit path is
/// staging-FS-first regardless of final backend — plan 0044 §5.2).
///
/// `max_patch_bytes` is a soft operational cap on the size of a single
/// PATCH body (bytes accepted into memory at commit time). Plan 0044
/// §5.1 tradeoff — slice 3 lifts this by adding streaming `put_stream`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageConfig {
    #[serde(default)]
    pub backend: StorageBackend,
    /// Filesystem path for the `LocalFs` backend root. Only consulted
    /// when `backend = local`. Default: `<data_dir>/storage` or
    /// `./data/storage` when `data_dir` is unset.
    #[serde(default)]
    pub local_fs_root: Option<PathBuf>,
    /// S3 / MinIO configuration. Only consulted when `backend = s3`.
    #[serde(default)]
    pub s3: Option<S3StorageConfig>,
    /// Staging directory for tus partial uploads. Required for PATCH
    /// path regardless of backend. Default: `<data_dir>/uploads-staging`
    /// or `./data/uploads-staging` when `data_dir` is unset.
    #[serde(default)]
    pub staging_dir: Option<PathBuf>,
    /// Per-upload cap on total bytes accepted across PATCH requests
    /// (streaming is slice 3). Default: 100 MiB. Must be in the range
    /// `[1 MiB, 5 GiB]`.
    #[serde(default = "default_max_patch_bytes")]
    pub max_patch_bytes: u64,
}

/// Supported object storage backends. Lowercase wire form matches the
/// `.env.example` documentation (`local`, `s3`, `none`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum StorageBackend {
    /// Filesystem-backed `LocalFs`. Safe default for dev + tests.
    #[default]
    Local,
    /// AWS S3 or S3-compatible (MinIO). Requires `storage-s3` feature.
    S3,
    /// No backend wired; tus PATCH commit answers 503.
    None,
}

/// S3 / MinIO specific fields. Populated only when
/// `StorageConfig::backend = s3`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct S3StorageConfig {
    /// Bucket name. Required.
    #[serde(default)]
    pub bucket: Option<String>,
    /// Region (e.g., `us-east-1`). Required.
    #[serde(default)]
    pub region: Option<String>,
    /// Optional endpoint override (for MinIO or other S3-compatible
    /// gateways). Must begin with `http://` or `https://`.
    #[serde(default)]
    pub endpoint: Option<String>,
    /// Access key id. Read from env when absent
    /// (`GARRAIA_STORAGE_S3_ACCESS_KEY`).
    #[serde(default)]
    pub access_key: Option<String>,
    /// Secret access key. Read from env when absent
    /// (`GARRAIA_STORAGE_S3_SECRET_KEY`). PII-safe — never logged.
    #[serde(default)]
    pub secret_key: Option<String>,
}

impl Default for StorageConfig {
    fn default() -> Self {
        Self {
            backend: StorageBackend::default(),
            local_fs_root: None,
            s3: None,
            staging_dir: None,
            max_patch_bytes: default_max_patch_bytes(),
        }
    }
}

fn default_max_patch_bytes() -> u64 {
    100 * 1024 * 1024
}

/// Minimum cap on `max_patch_bytes`. Anything smaller breaks common
/// tus clients.
pub const MAX_PATCH_BYTES_MIN: u64 = 1024 * 1024;

/// Maximum cap on `max_patch_bytes`. Aligns with `files.size_bytes`
/// CHECK from migration 003 (5 GiB).
pub const MAX_PATCH_BYTES_MAX: u64 = 5 * 1024 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GatewayConfig {
    #[serde(default = "default_host")]
    pub host: String,

    #[serde(default = "default_port")]
    pub port: u16,

    #[serde(default)]
    pub api_key: Option<String>,

    #[serde(default)]
    pub rate_limit: RateLimitConfig,

    /// GAR-202: LLM session token absolute TTL in seconds (default: 86400 = 24 h).
    #[serde(default = "default_session_ttl_secs")]
    pub session_ttl_secs: i64,

    /// GAR-202: LLM session idle timeout in seconds (default: 3600 = 1 h).
    /// Token is revoked if no message arrives within this window. 0 = disabled.
    #[serde(default = "default_session_idle_secs")]
    pub session_idle_secs: i64,

    /// GAR-202: Require a valid session token for LLM API endpoints.
    /// When false (default) the global api_key still works without a session token.
    #[serde(default)]
    pub session_tokens_required: bool,

    /// Allowed CORS origins. Vazio = nenhuma origem cross-origin
    /// (same-origin apenas, default seguro desde #1182). O Web Console e
    /// servido pelo proprio gateway (`GET /`) e e same-origin, entao por IP
    /// ou `localhost` ele **nao** precisa desta lista.
    ///
    /// A lista tem dois efeitos: o `Access-Control-Allow-Origin` do CORS e a
    /// ancora anti-DNS-rebinding da guarda anti-CSRF
    /// (`garraia_gateway::origin_guard`) — um **nome DNS** so atravessa a
    /// ancora se estiver aqui. Isso vale para qualquer nome pelo qual o
    /// console seja alcancado: reverse proxy com dominio proprio, mDNS
    /// (`nas.local`), Tailscale, nome de servico Docker, ingress. Sem a
    /// entrada, POST/PATCH/DELETE e o WebSocket do chat vindos do navegador
    /// contra esse nome voltam 403. Entrada `*` e ignorada com aviso.
    ///
    /// Example: ["https://app.garraia.org", "http://nas.local:3888"]
    #[serde(default)]
    pub allowed_origins: Vec<String>,

    /// Path to TLS certificate file (PEM). Enables HTTPS when set with tls_key_path.
    #[serde(default)]
    pub tls_cert_path: Option<String>,

    /// Path to TLS private key file (PEM).
    #[serde(default)]
    pub tls_key_path: Option<String>,

    /// #1261: opt-out explicito da recusa de boot em bind nao-loopback sem
    /// credencial de gateway. Para a implantacao que e aberta **de
    /// proposito**, atras de um proxy que autentica ou de um firewall.
    ///
    /// So existe no arquivo, de proposito: nao ha env nem flag, para que a
    /// mesma injecao de `HOST` que expoe o bind nao consiga tambem desligar a
    /// guarda. Cada boot com ele ligado sai com aviso alto, e o
    /// `garraia config check` sempre o reporta como Warning.
    #[serde(default)]
    pub allow_unauthenticated_network_bind: bool,

    /// #1513: a ponte MCP Streamable HTTP em `POST /mcp`, para orquestrador
    /// externo (Paperclip, Claude Code, qualquer host MCP que fale HTTP).
    ///
    /// Secao sob `gateway:` e nao sob o `mcp:` de topo de proposito: aquele e
    /// um `HashMap<String, McpServerConfig>` dos servidores MCP que este
    /// gateway **consome** como cliente, e uma chave `http` ali viraria um
    /// servidor chamado "http". Esta e a direcao oposta — o gateway como
    /// servidor — e e uma superficie HTTP dele.
    #[serde(default)]
    pub mcp_http: McpHttpConfig,

    /// #1261: a credencial vinda de `GARRAIA_GATEWAY_API_KEY`, aplicada por
    /// [`crate::ConfigLoader::load`].
    ///
    /// Campo a parte, e nao escrita por cima de [`Self::api_key`], por um
    /// motivo concreto: o `load()` alimenta caminhos que **salvam** a config
    /// de volta (`ConfigLoader::set_channel_enabled`, o wizard, o console). Um
    /// segredo de env copiado para `api_key` iria parar no `config.yml` na
    /// primeira dessas escritas. `serde(skip)` garante que ele nunca e lido
    /// do arquivo nem escrito nele, e o `SecretString` o esconde do `Debug`.
    #[serde(skip)]
    pub api_key_env: Option<SecretString>,
}

impl GatewayConfig {
    /// A credencial de gateway **normalizada**: `None` quando o campo esta
    /// ausente, vazio ou so com espaco em branco.
    ///
    /// Fonte unica da regra "ha gate de `/api/*` e de `/ws`?" (#1241). Antes
    /// dela, tres superficies respondiam coisas diferentes para o mesmo
    /// `api_key: "  "`: o gate (`garraia_gateway::gateway_auth::ApiKeyGate`)
    /// ficava desligado, enquanto `garra config check` e o
    /// `GET /api/settings/effective` do Web Console diziam `configured:
    /// true` — falsa garantia justamente para quem foi consultar o
    /// diagnostico. Qualquer consumidor novo deve chamar isto em vez de
    /// `api_key.is_some()`.
    ///
    /// #1261: `GARRAIA_GATEWAY_API_KEY` (em [`Self::api_key_env`]) vence o
    /// arquivo, na mesma precedencia env-sobre-arquivo dos outros segredos.
    pub fn api_key_normalizada(&self) -> Option<&str> {
        let do_env = self
            .api_key_env
            .as_ref()
            .map(|s| s.expose_secret().trim())
            .filter(|k| !k.is_empty());
        do_env.or_else(|| {
            self.api_key
                .as_deref()
                .map(str::trim)
                .filter(|k| !k.is_empty())
        })
    }

    /// Acucar para [`Self::api_key_normalizada`] quando so a presenca importa.
    pub fn api_key_configurada(&self) -> bool {
        self.api_key_normalizada().is_some()
    }
}

fn default_session_ttl_secs() -> i64 {
    86_400
}
fn default_session_idle_secs() -> i64 {
    3_600
}

impl Default for GatewayConfig {
    fn default() -> Self {
        Self {
            host: default_host(),
            port: default_port(),
            api_key: None,
            rate_limit: RateLimitConfig::default(),
            session_ttl_secs: default_session_ttl_secs(),
            session_idle_secs: default_session_idle_secs(),
            session_tokens_required: false,
            allowed_origins: Vec::new(),
            tls_cert_path: None,
            tls_key_path: None,
            allow_unauthenticated_network_bind: false,
            mcp_http: McpHttpConfig::default(),
            api_key_env: None,
        }
    }
}

/// #1513 — a ponte MCP Streamable HTTP (`POST /mcp`).
///
/// **Tudo desligado por default, e nao e descuido.** Um endpoint MCP entrega a
/// um orquestrador externo a lista de conversas do dono, o historico delas e —
/// com `allow_send` — a capacidade de falar em nome dele num canal real. O
/// operador liga isso explicitamente ou nao existe.
///
/// As chaves sao independentes por desenho: `enabled` sozinho da uma ponte
/// **so de leitura**, que e o caso de uso comum (um orquestrador que consulta
/// estado). Escrever exige a segunda chave *e* a allowlist de destinos por
/// canal (`channels.<canal>.proactive_chat_ids`) — ver
/// `garraia_gateway::mcp_http::politica`. Gastar inferencia (`garra_ask`,
/// #1612) exige a terceira, `allow_ask`, com seu proprio orcamento: nenhuma
/// delas destrava a outra.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpHttpConfig {
    /// Monta `POST /mcp` no router. `false` (default) = a rota nao existe, e
    /// um pedido nela cai no 404 do fallback como qualquer caminho invalido.
    #[serde(default)]
    pub enabled: bool,

    /// Destrava a tool `garra_send_message`. `false` (default) = a tool
    /// **nao e anunciada** em `tools/list` e uma chamada direta a ela e
    /// recusada — nao ha "desligada mas chamavel".
    ///
    /// Ligar isto **nao** basta para enviar: o destino ainda precisa estar em
    /// `proactive_chat_ids` do canal. Um interruptor sem allowlist nao envia
    /// nada, e e a forma de errar para o lado certo.
    #[serde(default)]
    pub allow_send: bool,

    /// Teto de mensagens que `garra_read_history` devolve por chamada.
    /// Tambem e o valor usado quando o chamador omite `limit`.
    #[serde(default = "default_mcp_http_history_limit")]
    pub max_history_messages: usize,

    /// Destrava a tool `garra_ask` (#1612): o Garra chama o LLM a pedido de um
    /// orquestrador externo, gastando a chave de provider do dono. `false`
    /// (default) = a tool **nao e anunciada** e uma chamada direta e recusada.
    #[serde(default)]
    pub allow_ask: bool,

    /// Modelos que `garra_ask` aceita. Vazio (default) = so o modelo default do
    /// projeto (`garraia_config::defaults::DEFAULT_CLOUD_MODEL`) e aceito.
    /// Preenchido, a lista **substitui** o default: o modelo do projeto so entra
    /// se estiver listado. Modelos mais caros entram aqui por escolha explicita
    /// do operador, nunca por omissao do chamador.
    #[serde(default)]
    pub ask_allowed_models: Vec<String>,

    /// Chamadas de `garra_ask` por minuto, na janela da ponte inteira. Teto
    /// anti-amplificacao com orcamento proprio: nunca divide o de envio.
    #[serde(default = "default_mcp_http_ask_budget_per_minute")]
    pub ask_budget_per_minute: u32,

    /// Destrava a tool `garra_agent` (#1615): o Garra roda o agente COMPLETO a
    /// pedido de um orquestrador — file read/write presos ao jail, web, git e,
    /// so com sandbox valido (#1272), `bash`. `false` (default) = a tool **nao
    /// e anunciada** e uma chamada direta e recusada com `agent_disabled`.
    /// E a capacidade de maior risco da ponte: por isso fica fora de
    /// `garra_ask` e tem orcamento proprio.
    #[serde(default)]
    pub allow_agent: bool,

    /// Nivel de acesso de uma execucao de `garra_agent` por esta ponte:
    /// `consultation` (default: so o LLM, nenhuma tool), `read_only` ou
    /// `restricted_execution`. O mesmo vocabulario de `GARRAIA_MCP_ACCESS_LEVEL`
    /// no MCP stdio; valor desconhecido vale `consultation`. `allow_agent`
    /// continua sendo o interruptor: sozinho ele nao da tool nenhuma.
    #[serde(default = "default_mcp_http_agent_access_level")]
    pub agent_access_level: String,

    /// Execucoes de `garra_agent` por minuto, na janela da ponte inteira. Orcamento
    /// PROPRIO (sessao `mcp-http-agent`): nunca divide o de envio nem o de
    /// `garra_ask`. Default baixo de proposito, porque cada execucao pode rodar
    /// varias chamadas de LLM e tools.
    #[serde(default = "default_mcp_http_agent_budget_per_minute")]
    pub agent_budget_per_minute: u32,

    /// Teto, em segundos, do tempo de uma execucao de `garra_agent`. O relogio
    /// cobre o laco INTEIRO (cada ida ao LLM e cada tool). O chamador pode pedir
    /// menos, nunca mais. Faixa [5, 600]; default 300.
    #[serde(default = "default_mcp_http_agent_max_seconds")]
    pub agent_max_seconds: u64,

    /// Orquestradores externos com identidade propria (#1613). Vazio (default)
    /// = so o dono (`gateway.api_key`) autentica, como antes.
    ///
    /// Cada entrada tem um token Bearer proprio, lido do ambiente pelo NOME que
    /// a entrada declara em `key_env`, e uma politica: as tools que pode
    /// chamar e os chats para os quais pode enviar. Nenhuma entrada aqui
    /// destrava o que o operador nao liberou nos interruptores globais.
    #[serde(default)]
    pub orchestrators: Vec<OrchestratorMcpHttp>,

    /// Expressoes regulares do operador (opt-in, #1626) que a ponte redige alem
    /// dos padroes conhecidos (`sk-`, `ghp_`, AKIA, PEM, Bearer...). Vazio
    /// (default) = so os padroes embutidos. Cada trecho que casa vira
    /// `[REDACTED]` em tudo que a ponte devolve ou publica. Maximo
    /// [`MCP_HTTP_REDACT_PATTERNS_MAX`] entradas de ate
    /// [`MCP_HTTP_REDACT_PATTERN_LEN_MAX`] caracteres; a sintaxe e a do crate
    /// `regex` (tempo linear, sem backtracking).
    #[serde(default)]
    pub redact_patterns: Vec<String>,
}

/// Quantas entradas `gateway.mcp_http.redact_patterns` aceita (#1626).
pub const MCP_HTTP_REDACT_PATTERNS_MAX: usize = 32;
/// Tamanho maximo, em caracteres, de cada padrao de redacao (#1626).
pub const MCP_HTTP_REDACT_PATTERN_LEN_MAX: usize = 512;
/// Teto de memoria da automata compilada de cada padrao (#1626).
const MCP_HTTP_REDACT_REGEX_SIZE_LIMIT: usize = 256 * 1024;

/// Um orquestrador externo da ponte MCP (#1613).
///
/// Exemplo (YAML, em `gateway.mcp_http.orchestrators`):
///
/// ```yaml
/// - nome: badgood
///   key_env: BADGOOD_MCP_KEY
///   tools: [status, list_chats, read_history, send_message]
///   chats: [-100123456789]
/// ```
///
/// O valor do token **nunca** vai para a config: `key_env` e o nome da variavel
/// de ambiente que o guarda. Por isso `Debug` derivado nao mostra segredo.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct OrchestratorMcpHttp {
    /// Id estavel de auditoria: aparece no log de cada chamada. Unico entre
    /// as entradas, e nao pode ser `dono` (esse rotulo e o do `gateway.api_key`).
    #[serde(default)]
    pub nome: String,

    /// Nome da variavel de ambiente com o token Bearer deste orquestrador.
    #[serde(default)]
    pub key_env: String,

    /// Tools que este orquestrador pode chamar, pelo nome curto (sem `garra_`).
    /// Lista de [`FERRAMENTAS_DE_ORQUESTRADOR`]. Vazia = nenhuma.
    #[serde(default)]
    pub tools: Vec<String>,

    /// Destinos de `garra_send_message`. Vale a **interseccao** com
    /// `channels.<canal>.proactive_chat_ids`: o chat precisa estar nos dois.
    #[serde(default)]
    pub chats: Vec<i64>,
}

/// As tools que um orquestrador pode receber em `tools`, pelo nome curto.
///
/// Nomes sem o prefixo `garra_`, porque e o que o operador escreve na config.
/// O mapa para o nome anunciado na ponte mora em
/// `garraia_gateway::mcp_http::ferramentas::tool_por_nome_curto`, e um teste la
/// garante que as duas listas cobrem o mesmo conjunto.
pub const FERRAMENTAS_DE_ORQUESTRADOR: &[&str] = &[
    "status",
    "list_chats",
    "read_history",
    "pair_status",
    "send_message",
    "ask",
    "agent",
];

/// O rotulo reservado do dono nos logs de auditoria. Um orquestrador com este
/// nome se confundiria com ele, entao e recusado.
const ROTULO_DO_DONO: &str = "dono";

/// `key_env` e um nome de variavel de ambiente: letras, digitos e `_`. Um
/// token colado ali (com `-`, `.`, `=`) e erro de quem configurou, e a
/// validacao recusa em vez de tratar o token como nome.
fn e_nome_de_variavel(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

impl OrchestratorMcpHttp {
    /// `true` quando a entrada pode autenticar alguem: nome nao vazio e que
    /// nao seja o rotulo do dono, e `key_env` com forma de nome de variavel.
    /// Entradas invalidas sao ignoradas (ver [`McpHttpConfig::orquestradores_validos`]).
    fn e_valido(&self) -> bool {
        !self.nome.trim().is_empty()
            && self.nome != ROTULO_DO_DONO
            && e_nome_de_variavel(self.key_env.trim())
    }

    /// O token Bearer desta entrada, lido do ambiente agora. `None` quando a
    /// variavel nao existe ou esta em branco: a entrada entao nao autentica
    /// ninguem, e a chamada cai na recusa `unauthorized`.
    pub fn token(&self) -> Option<String> {
        let nome = self.key_env.trim();
        if nome.is_empty() {
            return None;
        }
        std::env::var(nome)
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    }
}

impl McpHttpConfig {
    /// As entradas de `orchestrators` que valem de fato: nome e `key_env`
    /// validos e nome unico. Um nome repetido invalida **todas** as suas
    /// ocorrencias — nao da para dizer qual delas e a certa, e o log nao
    /// poderia atribuir a chamada a um orquestrador so.
    pub fn orquestradores_validos(&self) -> Vec<&OrchestratorMcpHttp> {
        self.orchestrators
            .iter()
            .filter(|o| {
                o.e_valido()
                    && self
                        .orchestrators
                        .iter()
                        .filter(|outro| outro.nome == o.nome)
                        .count()
                        == 1
            })
            .collect()
    }

    /// Os problemas da secao `orchestrators`, em pt-BR, cada um com o passo que
    /// destrava. Nenhuma mensagem ecoa `key_env`: se ele tiver um token dentro,
    /// o erro nao pode vaza-lo.
    pub fn problemas_dos_orquestradores(&self) -> Vec<String> {
        let mut problemas = Vec::new();
        for (indice, o) in self.orchestrators.iter().enumerate() {
            let rotulo = if o.nome.trim().is_empty() {
                format!("entrada #{}", indice + 1)
            } else {
                format!("orquestrador `{}`", o.nome)
            };
            if o.nome.trim().is_empty() {
                problemas.push(format!(
                    "{rotulo}: falta `nome`. Dê a ela um id unico (ex.: `badgood`); \
                     sem ele a entrada e ignorada."
                ));
            } else if o.nome == ROTULO_DO_DONO {
                problemas.push(format!(
                    "{rotulo}: `dono` e o rotulo reservado do gateway.api_key. Escolha outro \
                     nome; a entrada e ignorada."
                ));
            }
            if o.key_env.trim().is_empty() {
                problemas.push(format!(
                    "{rotulo}: `key_env` esta vazio. Informe o NOME da variavel de ambiente \
                     que guarda o token (ex.: `BADGOOD_MCP_KEY`). A entrada e ignorada."
                ));
            } else if !e_nome_de_variavel(o.key_env.trim()) {
                problemas.push(format!(
                    "{rotulo}: `key_env` deve ser o NOME de uma variavel de ambiente \
                     (ex.: `BADGOOD_MCP_KEY`), nao o token. Tire o valor da config e exporte-o \
                     no ambiente. A entrada e ignorada ate la."
                ));
            }
            if self
                .orchestrators
                .iter()
                .filter(|x| x.nome == o.nome)
                .count()
                > 1
            {
                problemas.push(format!(
                    "{rotulo} aparece mais de uma vez em `gateway.mcp_http.orchestrators`. \
                     Cada nome e unico; as entradas repetidas sao ignoradas."
                ));
            }
            for tool in &o.tools {
                if !FERRAMENTAS_DE_ORQUESTRADOR.contains(&tool.as_str()) {
                    problemas.push(format!(
                        "{rotulo}: tool `{tool}` nao existe. Use uma de: {}. A tool e ignorada.",
                        FERRAMENTAS_DE_ORQUESTRADOR.join(", ")
                    ));
                }
            }
        }
        problemas
    }
}

impl Default for McpHttpConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            allow_send: false,
            max_history_messages: default_mcp_http_history_limit(),
            allow_ask: false,
            ask_allowed_models: Vec::new(),
            ask_budget_per_minute: default_mcp_http_ask_budget_per_minute(),
            allow_agent: false,
            agent_access_level: default_mcp_http_agent_access_level(),
            agent_budget_per_minute: default_mcp_http_agent_budget_per_minute(),
            agent_max_seconds: default_mcp_http_agent_max_seconds(),
            orchestrators: Vec::new(),
            redact_patterns: Vec::new(),
        }
    }
}

impl McpHttpConfig {
    /// Compila `redact_patterns` (#1626). Devolve os que valem e, para cada
    /// entrada recusada (vazia, longa demais, excesso de entradas ou regex
    /// invalida), uma mensagem com o passo que a destrava. Uma entrada ruim
    /// nunca derruba as demais: a redacao e defesa em profundidade, e perder
    /// todas por causa de uma seria pior.
    pub fn compilar_redact_patterns(&self) -> (Vec<regex::Regex>, Vec<String>) {
        let mut validos = Vec::new();
        let mut problemas = Vec::new();
        if self.redact_patterns.len() > MCP_HTTP_REDACT_PATTERNS_MAX {
            problemas.push(format!(
                "gateway.mcp_http.redact_patterns tem {} entradas; so as primeiras \
                 {MCP_HTTP_REDACT_PATTERNS_MAX} valem. Remova ou una padroes.",
                self.redact_patterns.len()
            ));
        }
        for (indice, padrao) in self
            .redact_patterns
            .iter()
            .take(MCP_HTTP_REDACT_PATTERNS_MAX)
            .enumerate()
        {
            let n = indice + 1;
            if padrao.trim().is_empty() {
                problemas.push(format!(
                    "redact_patterns #{n}: padrao vazio casaria em todo lugar. Remova a \
                     entrada ou escreva o padrao; ela e ignorada."
                ));
                continue;
            }
            if padrao.chars().count() > MCP_HTTP_REDACT_PATTERN_LEN_MAX {
                problemas.push(format!(
                    "redact_patterns #{n}: passa de {MCP_HTTP_REDACT_PATTERN_LEN_MAX} \
                     caracteres. Encurte o padrao; a entrada e ignorada."
                ));
                continue;
            }
            match regex::RegexBuilder::new(padrao)
                .size_limit(MCP_HTTP_REDACT_REGEX_SIZE_LIMIT)
                .build()
            {
                // Um padrao que casa o texto vazio redigiria entre cada
                // caractere e destruiria a mensagem inteira.
                Ok(re) if re.is_match("") => problemas.push(format!(
                    "redact_patterns #{n}: o padrao casa o texto vazio (ex.: `a*`). Exija \
                     ao menos um caractere (ex.: `a+`); a entrada e ignorada."
                )),
                Ok(re) => validos.push(re),
                Err(_) => problemas.push(format!(
                    "redact_patterns #{n}: regex invalida ou complexa demais (sintaxe do \
                     crate `regex`). Corrija a expressao; a entrada e ignorada."
                )),
            }
        }
        (validos, problemas)
    }
}

/// Faixa aceita de `gateway.mcp_http.agent_max_seconds` (#1615).
pub const MCP_HTTP_AGENT_MAX_SECONDS_MIN: u64 = 5;
pub const MCP_HTTP_AGENT_MAX_SECONDS_MAX: u64 = 600;

fn default_mcp_http_agent_budget_per_minute() -> u32 {
    2
}

fn default_mcp_http_agent_max_seconds() -> u64 {
    300
}

fn default_mcp_http_history_limit() -> usize {
    50
}

fn default_mcp_http_ask_budget_per_minute() -> u32 {
    10
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RateLimitConfig {
    #[serde(default = "default_rate_per_second")]
    pub per_second: u64,

    #[serde(default = "default_rate_burst_size")]
    pub burst_size: u32,
}

impl Default for RateLimitConfig {
    fn default() -> Self {
        Self {
            per_second: default_rate_per_second(),
            burst_size: default_rate_burst_size(),
        }
    }
}

fn default_rate_per_second() -> u64 {
    1
}

fn default_rate_burst_size() -> u32 {
    60
}

fn default_host() -> String {
    "127.0.0.1".to_string()
}

fn default_port() -> u16 {
    3888
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChannelConfig {
    #[serde(rename = "type")]
    pub channel_type: String,

    pub enabled: Option<bool>,

    #[serde(flatten)]
    pub settings: HashMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmProviderConfig {
    pub provider: String,
    pub model: Option<String>,
    pub api_key: Option<String>,
    pub base_url: Option<String>,

    #[serde(flatten)]
    pub extra: HashMap<String, serde_json::Value>,
}

impl LlmProviderConfig {
    /// #1593: janela de timeout própria deste provider, em segundos.
    ///
    /// `llm.<nome>.timeout_secs` no YAML — declarada, sobrescreve
    /// `timeouts.llm.default_secs` para as chamadas deste provider. O caso
    /// real é um host local lento (build Rust de 20-40 min no Termux, modelo
    /// grande sem GPU) onde a janela global de 120s descarta a resposta
    /// inteira antes de ela terminar. Ausente = usa a janela global. O
    /// `config check` avisa sobre o risco de um valor 0, idêntico ao aviso
    /// do valor global.
    ///
    /// A chave entra pelo `extra` (flatten) — o campo é lido daqui para não
    /// quebrar os ~20 sites de construtor literal deste tipo.
    pub fn timeout_secs(&self) -> Option<u64> {
        self.extra.get("timeout_secs").and_then(|v| v.as_u64())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmbeddingProviderConfig {
    pub provider: String,
    pub model: Option<String>,
    pub api_key: Option<String>,
    pub base_url: Option<String>,
    pub dimensions: Option<usize>,

    #[serde(flatten)]
    pub extra: HashMap<String, serde_json::Value>,
}

impl AppConfig {
    /// Diretorio de dados efetivo: o configurado, ou `<config_dir>/data`.
    pub fn resolved_data_dir(&self) -> std::path::PathBuf {
        self.data_dir
            .clone()
            .unwrap_or_else(|| crate::ConfigLoader::default_config_dir().join("data"))
    }

    /// Caminho do banco da memoria semantica.
    ///
    /// Fonte **unica**: o gateway e a CLI (`garra memory`) precisam abrir
    /// exatamente o mesmo arquivo. Duas copias desta resolucao divergiriam no
    /// dia em que uma delas mudasse, e o sintoma seria o pior possivel — a CLI
    /// relatando uma memoria vazia enquanto o agente conversa com outra.
    pub fn memory_db_path(&self) -> std::path::PathBuf {
        self.resolved_data_dir().join("memory.db")
    }

    /// Caminho do banco de estado de hardware (presenca online/offline dos
    /// dispositivos, #1126).
    ///
    /// Fonte **unica**, mesmo contrato do `memory_db_path`: gateway e CLI
    /// precisam abrir o mesmo arquivo, senao a CLI listaria offline um
    /// dispositivo que o gateway acabou de ver online — e cada processo
    /// reconectado do adapter reescreveria so a sua copia.
    pub fn hardware_db_path(&self) -> std::path::PathBuf {
        self.resolved_data_dir().join("hardware.db")
    }

    /// Caminho do banco de automações (#1128) — retrato das regras no ar e
    /// auditoria de execuções. Mesmo contrato do `hardware_db_path`: fonte
    /// única, a CLI e o gateway abrem o mesmo arquivo.
    pub fn automations_db_path(&self) -> std::path::PathBuf {
        self.resolved_data_dir().join("automations.db")
    }

    /// O diretório das regras de automação (#1128), já resolvido: caminho
    /// absoluto vence; relativo resolve contra o data dir efetivo. `None`
    /// quando a seção `hardware.automations` não existe — sem seção, o
    /// motor não sobe.
    pub fn automations_dir(&self) -> Option<std::path::PathBuf> {
        self.hardware.automations.as_ref().map(|a| {
            let caminho = std::path::Path::new(&a.dir);
            if caminho.is_absolute() {
                caminho.to_path_buf()
            } else {
                self.resolved_data_dir().join(caminho)
            }
        })
    }

    /// O teto de risco declarado, já validado pela forma canônica. `None`
    /// quando a seção não existe.
    pub fn automations_risk_ceiling(&self) -> Option<&str> {
        self.hardware
            .automations
            .as_ref()
            .map(|a| a.risk_ceiling.as_str())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryConfig {
    #[serde(default = "default_memory_enabled")]
    pub enabled: bool,

    pub embedding_provider: Option<String>,

    #[serde(default)]
    pub shared_continuity: bool,

    /// Politica de retencao da memoria do agente (#956, #959).
    #[serde(default)]
    pub retention: RetentionConfig,

    /// O que merece vetor na ingestao (#952).
    #[serde(default)]
    pub ingestion: IngestionConfig,

    /// Auto-learning de fatos: liga/desliga a chamada LLM **extra** que roda
    /// a cada turno do usuário para extrair `[FACT]`s para o `memory.db`
    /// (`MemoryExtractor::extract_facts`). Default `true` — preserva o
    /// comportamento atual; `false` economiza uma chamada por turno sem
    /// desligar a memória semântica inteira. (TODO 2026-09-02.)
    #[serde(default = "default_memory_auto_extract")]
    pub auto_extract: bool,

    /// Teto de fatos gravados **por turno** (após o filtro de confiança
    /// minima de 0.80), mantendo os de maior confidence. `None` = sem teto
    /// (comportamento histórico).
    #[serde(default)]
    pub max_facts: Option<u32>,
}

fn default_memory_auto_extract() -> bool {
    true
}

impl Default for MemoryConfig {
    fn default() -> Self {
        Self {
            enabled: default_memory_enabled(),
            embedding_provider: None,
            shared_continuity: false,
            retention: RetentionConfig::default(),
            ingestion: IngestionConfig::default(),
            auto_extract: default_memory_auto_extract(),
            max_facts: None,
        }
    }
}

/// Filtro de ruido na ingestao da memoria semantica (#952).
///
/// **Ligado por padrao**, ao contrario da retencao — e a diferenca e o que
/// esta em jogo. A retencao **apaga** memoria, entao so roda quando o
/// operador pede. Este filtro nao apaga nada: a entrada continua gravada,
/// continua no historico e continua achavel pelo recall textual; o que ela
/// nao ganha e um vetor. Desligar a chave e reindexar devolve o vetor.
///
/// O que ele nao faz: limpar o que ja esta no indice. Vetor de "oi" gravado
/// antes desta versao continua la. Isto e um filtro de ingestao, e limpar o
/// passado apaga dado — decisao do operador, via `garra memory compact`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IngestionConfig {
    /// `false` restaura o comportamento anterior ao #952: todo turno nao
    /// vazio recebe vetor.
    #[serde(default = "default_filter_noise")]
    pub filter_noise: bool,

    /// Piso de caracteres uteis (ja sem acento, pontuacao e emoji) abaixo do
    /// qual o conteudo nao recebe vetor. `0` desliga so o piso; a lista de
    /// frases segue valendo. Faixa aceita (0..=40) cobrada pelo
    /// `garra config check`.
    #[serde(default = "default_ingestion_min_chars")]
    pub min_chars: usize,

    /// Frases que, sozinhas, sao o conteudo inteiro de uma entrada de ruido.
    /// **Somam** a lista embutida, nunca a substituem: uma lista escrita a
    /// mao nao pode apagar a cobertura padrao numa atualizacao.
    #[serde(default)]
    pub extra_noise_phrases: Vec<String>,
}

impl Default for IngestionConfig {
    fn default() -> Self {
        Self {
            filter_noise: default_filter_noise(),
            min_chars: default_ingestion_min_chars(),
            extra_noise_phrases: Vec::new(),
        }
    }
}

/// Faixa aceita para `memory.ingestion.min_chars`. O teto nao e arbitrario:
/// acima disso a chave deixa de ser "filtro de ruido" e vira uma politica de
/// o que lembrar, que ninguem consegue prever pelo nome.
pub const INGESTION_MIN_CHARS_MAX: usize = 40;

fn default_filter_noise() -> bool {
    true
}

/// Quatro. O mesmo default do `garraia-agents::memory_noise`, e a razao esta
/// documentada la: a lista de frases faz o trabalho de precisao, entao o piso
/// pode ficar baixo o bastante para nao derrubar um fato curto de verdade.
fn default_ingestion_min_chars() -> usize {
    4
}

/// Quando o gateway apaga memoria velha sozinho (#956).
///
/// **Desligada por padrao, de proposito.** O `compact()` existe desde sempre e
/// nunca rodou em producao; liga-lo por default numa atualizacao apagaria
/// memoria de quem so quis atualizar a versao — e memoria e o ativo que este
/// projeto mais preza. Enquanto estiver desligada o gateway avisa no boot,
/// uma vez, quantas entradas existem e como ligar: o operador ganha o sinal
/// sem pagar com dado.
///
/// Entrada fixada (`pinned_at`) nunca e apagada, com a politica ligada ou nao.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RetentionConfig {
    #[serde(default)]
    pub enabled: bool,

    /// Idade a partir da qual uma entrada nao-fixada e apagada. Faixa aceita
    /// (1..=3650) cobrada pelo `garra config check`.
    #[serde(default = "default_retention_max_age_days")]
    pub max_age_days: u32,

    /// De quanto em quanto tempo a varredura roda. Faixa aceita (1..=720).
    #[serde(default = "default_retention_interval_hours")]
    pub interval_hours: u32,
}

impl Default for RetentionConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            max_age_days: default_retention_max_age_days(),
            interval_hours: default_retention_interval_hours(),
        }
    }
}

/// Faixa aceita para `memory.retention.max_age_days`. O teto de 10 anos nao e
/// arbitrario: acima disso o numero deixa de ser politica e vira "nunca", que
/// se escreve com `enabled: false`.
pub const RETENTION_MAX_AGE_MIN_DAYS: u32 = 1;
pub const RETENTION_MAX_AGE_MAX_DAYS: u32 = 3650;

/// Faixa aceita para `memory.retention.interval_hours` (1 hora a 30 dias).
pub const RETENTION_INTERVAL_MIN_HOURS: u32 = 1;
pub const RETENTION_INTERVAL_MAX_HOURS: u32 = 720;

/// 90 dias: o mesmo default do `garra memory compact`, para o automatico e o
/// manual nao discordarem sobre o que e "velho".
fn default_retention_max_age_days() -> u32 {
    90
}

fn default_retention_interval_hours() -> u32 {
    24
}

/// #1227 (slice 5): politica de retencao do ledger `agent_runs`.
///
/// **`retention_days: 0` (o default) = nunca apaga.** O ledger e auditoria;
/// ligar uma varredura por default numa atualizacao apagaria historico de
/// quem so quis atualizar a versao — o mesmo raciocinio da
/// `memory.retention`. Com 0 o gateway avisa uma vez no boot quantos runs
/// existem e como ligar. Run `running` nunca e apagado, qualquer que seja a
/// idade.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunsConfig {
    /// Idade (em dias, contada do fim do run) a partir da qual um run
    /// terminal sai do ledger. `0` = desligado. Faixa aceita: `0` ou
    /// `1..=`[`RUNS_RETENTION_MAX_DAYS`], cobrada pelo `garraia config check`.
    #[serde(default)]
    pub retention_days: u32,
}

/// Teto de `runs.retention_days`. Acima de 10 anos o numero deixa de ser
/// politica e vira "nunca", que se escreve com `0`.
pub const RUNS_RETENTION_MAX_DAYS: u32 = 3650;

/// Plan 0250 (GAR-771): default voice Garra uses when no `system_prompt` is set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PersonaMode {
    /// Warm "Garra" persona (default — plan 0250).
    #[default]
    Friendly,
    /// No default system prompt; the base model's neutral tone (pre-0250).
    Neutral,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AgentConfig {
    pub system_prompt: Option<String>,
    /// Plan 0250 (GAR-771): which default persona to use when `system_prompt`
    /// is empty. Defaults to the warm "friendly" Garra voice; set to `neutral`
    /// to restore the pre-0250 behavior (no default system prompt).
    #[serde(default)]
    pub persona: PersonaMode,
    /// Plan 0250: language for the default persona copy (e.g. "pt-BR", "en").
    /// Defaults to PT-BR when unset.
    pub persona_lang: Option<String>,
    pub default_provider: Option<String>,
    pub max_tokens: Option<u32>,
    pub max_context_tokens: Option<usize>,
    /// Maximum total tool calls per task (default: 50).
    /// Increase for complex agentic workflows.
    pub max_tool_calls: Option<usize>,
    /// GAR-210: Ordered list of fallback provider keys to try when the primary fails
    /// with a retryable error (429, 502, 503). Example: ["openrouter", "anthropic"]
    #[serde(default)]
    pub fallback_providers: Vec<String>,
    /// GAR-187: When true, bash commands matching CONFIRM_LIST require user approval
    /// before execution. The agent loop pauses and waits for "sim"/"yes" before proceeding.
    /// Default: false (opt-in).
    #[serde(default)]
    pub tool_confirmation_enabled: bool,
    /// #1105: command patterns the operator declares trustworthy, so they skip
    /// the risky-tier confirmation. Positive list — only what is here is
    /// exempt — and it is read *after* the hard denylist, so it can never
    /// un-block a dangerous command.
    ///
    /// Syntax is deliberately poor on purpose: `prefix*` (wildcard at the end
    /// only) or an exact command. Patterns with a wildcard anywhere else are
    /// refused with a warning rather than guessed at.
    ///
    /// A prefix never covers a compound command (`;`, `&&`, `||`, pipe,
    /// `$(...)`, redirection): those fall back to the risky tier, which
    /// analyses each segment. Empty or blank patterns are refused too, and so
    /// is a bare `"*"`: a wildcard without a prefix matches every simple
    /// command, which is the risky tier switched off — not a pattern.
    #[serde(default)]
    pub bash_allowlist: Vec<String>,
    /// #1858 fatia 2: o que o runtime faz com o **tier arriscado** de comando
    /// (o que pede confirmação humana hoje). Default `always` = comportamento
    /// atual, preservado para quem nunca configurou nada.
    ///
    /// `session` mantém o primeiro pedido de cada ação; o "sim" do humano
    /// passa a cobrir o MESMO pedido (igualdade da impressão digital) no
    /// resto da sessão, só no `(canal, instância, sessão, remetente)` que
    /// aprovou.
    ///
    /// `never-confirm` pula o **pedido** de confirmação onde existe canal de
    /// confirmação — é o que a flag `--yolo`/`--dangerously-skip-permissions`
    /// do `garra chat` liga por sessão. Ele NUNCA desarma o hard-deny
    /// (`safety_gate`) e NUNCA cria canal onde não há: o caminho sem humano
    /// verificável continua fail-closed. Ver `garraia_common::ApprovalLevel`.
    ///
    /// A flag vence o config na sessão em que foi passada; o config vale para
    /// os runtimes que o gateway e a CLI constroem dela — é o ato explícito
    /// do operador, não um default de fábrica.
    #[serde(default)]
    pub approval: garraia_common::ApprovalLevel,
    /// #1244: raizes adicionais que as file tools (`file_read`, `file_write`,
    /// `list_dir`) podem tocar, alem do `working_dir` da sessao.
    ///
    /// Lista vazia (o default) **nao** significa "tudo liberado": significa que
    /// so o diretorio da sessao autoriza alguma coisa, e uma sessao sem
    /// `working_dir` nao le nem escreve nada. Fail-closed de proposito — sem
    /// raiz conhecida nao ha como afirmar que um caminho e seguro.
    ///
    /// Caminho que nao existe e descartado com `warn!` no boot. `garra config
    /// check` avisa quando a lista inclui `/` ou o proprio `$HOME`, que
    /// devolvem `~/.ssh` e `.env` ao alcance do modelo.
    #[serde(default)]
    pub file_roots: Vec<String>,
    /// GAR-227: When true, a short LLM call classifies the user's intent into an agent mode
    /// (code/debug/review/search/architect/ask) when the keyword heuristic is ambiguous.
    /// Requires a working LLM provider. Default: false (opt-in).
    #[serde(default)]
    pub auto_router_llm_enabled: bool,
    /// GAR-227: Model to use for the micro-router classify call (e.g. "openrouter/free").
    /// Defaults to the runtime's default provider model when absent.
    #[serde(default)]
    pub auto_router_model: Option<String>,
    /// GAR-208: Sliding window — keep only the last N messages sent to the LLM.
    /// Does not affect DB storage; only trims the in-memory slice passed to the provider.
    /// When absent, all hydrated history is forwarded (bounded by max_context_tokens).
    pub max_history_messages: Option<usize>,
    /// GAR-208: Trigger auto-summarization after this many new messages since the last summary.
    /// E.g. `20` means: when (total_db_messages - last_summarized_message_count) >= 20, summarize.
    /// When absent, auto-summarization is disabled.
    pub summarize_threshold: Option<usize>,
    /// GAR-208: Provider model to use for summarization calls (e.g. "openrouter/mistral-7b-instruct").
    /// Defaults to the runtime's default provider when absent.
    pub summarizer_model: Option<String>,
    /// Model to use when tool/function calling is required and the default model may not support it.
    ///
    /// When set, this model replaces `model_override` (or the provider default) for any request
    /// that has tools available. Useful when the conversational default is a free-tier model
    /// that does not guarantee function-calling support (e.g. `openrouter/free`).
    ///
    /// Example: `"google/gemini-2.0-flash-exp:free"` (free, supports tools).
    #[serde(default)]
    pub tools_model: Option<String>,
    /// #1034: de onde a tool `web_search` tira os resultados. Sem esta secao
    /// o comportamento e o de sempre: a tool so existe quando uma chave do
    /// Brave resolve (`llm.brave.api_key`, cofre ou `BRAVE_API_KEY`).
    #[serde(default)]
    pub web_search: WebSearchConfig,
    /// #1225: secao `agent.sandbox` — a chave que faltava para o sandbox por
    /// tool entregue na #1222 ser alcancavel. Ate aqui `SandboxPolicy` so era
    /// construida pelo `default()` (= `off`) nos tres pontos de producao, e
    /// `set_sandbox_policy` so era chamado pelos proprios testes: a
    /// funcionalidade existia, era testada, e nenhum operador conseguia
    /// liga-la. Ausente => `mode = off` => comportamento identico ao de antes.
    #[serde(default)]
    pub sandbox: crate::sandbox::SandboxConfig,
}

/// Backend da tool `web_search` (#1034).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WebSearchBackend {
    /// Brave Search API — precisa de chave (`llm.brave.api_key` ou `BRAVE_API_KEY`).
    Brave,
    /// SearXNG self-hosted, sem chave — precisa de `searxng_url` (ou
    /// `GARRAIA_SEARXNG_URL`) e da instancia com `format: json` habilitado.
    Searxng,
}

/// Secao `agent.web_search` (#1034).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebSearchConfig {
    /// `brave` | `searxng`. Explicito ganha, e se faltar o que ele precisa a
    /// tool fica de fora (cair no outro em silencio seria surpresa). Sem
    /// valor: Brave se houver chave, senao SearXNG se houver URL.
    #[serde(default)]
    pub backend: Option<WebSearchBackend>,
    /// Base da instancia SearXNG, ex.: `http://127.0.0.1:8081`. Loopback e
    /// LAN sao alvos legitimos aqui (self-hosted); link-local, CGNAT e a
    /// metadata de nuvem continuam bloqueados pelo guard de SSRF.
    #[serde(default)]
    pub searxng_url: Option<String>,
}

/// A named agent configuration for multi-agent routing.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NamedAgentConfig {
    /// Which LLM provider key (from `llm:` section) to use.
    pub provider: Option<String>,
    /// Override model name (otherwise uses the provider's default).
    pub model: Option<String>,
    /// Custom system prompt for this agent.
    pub system_prompt: Option<String>,
    /// Max output tokens.
    pub max_tokens: Option<u32>,
    /// Max context window tokens.
    pub max_context_tokens: Option<usize>,
    /// Restrict which tools this agent can use (empty = all tools).
    #[serde(default)]
    pub tools: Vec<String>,
}

fn default_memory_enabled() -> bool {
    true
}

// ─── Timeout Config ────────────────────────────────────────────────────────

fn default_llm_timeout() -> u64 {
    120
}
fn default_tts_timeout() -> u64 {
    120
}
fn default_stt_timeout() -> u64 {
    30
}
fn default_mcp_timeout() -> u64 {
    60
}
fn default_embeddings_timeout() -> u64 {
    30
}
/// Secao inteira, nao so o numero: `TypeTimeout::default()` devolve o default
/// do LLM (120s), que e justamente o que este campo existe para nao herdar.
fn default_embeddings_timeout_section() -> TypeTimeout {
    TypeTimeout {
        default_secs: default_embeddings_timeout(),
    }
}
fn default_health_timeout() -> u64 {
    5
}

/// Per-type timeout configuration.
///
/// ```yaml
/// timeouts:
///   llm:
///     default_secs: 120  # LLM responses podem demorar; 30s era curto demais
///   tts:
///     default_secs: 120
///   stt:
///     default_secs: 30
///   mcp:
///     default_secs: 60   # sem `mcp.<nome>.timeout`; boot e `garra mcp` (#1793)
///   health:
///     default_secs: 5    # sondas: `/health` e a escolha de provider da CLI (#1793)
/// ```
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimeoutConfig {
    #[serde(default)]
    pub llm: TypeTimeout,
    #[serde(default)]
    pub tts: TypeTimeout,
    #[serde(default)]
    pub stt: TypeTimeout,
    #[serde(default)]
    pub mcp: TypeTimeout,
    #[serde(default)]
    pub health: TypeTimeout,
    /// Timeout proprio dos providers de embeddings (#962). Antes o bootstrap
    /// reusava o do LLM — 120s para uma chamada que normalmente responde em
    /// milissegundos, entao um Ollama travado segurava o turno inteiro do
    /// agente, que espera o `query_embedding` para o recall.
    #[serde(default = "default_embeddings_timeout_section")]
    pub embeddings: TypeTimeout,
}

impl Default for TimeoutConfig {
    fn default() -> Self {
        Self {
            llm: TypeTimeout {
                default_secs: default_llm_timeout(),
            },
            tts: TypeTimeout {
                default_secs: default_tts_timeout(),
            },
            stt: TypeTimeout {
                default_secs: default_stt_timeout(),
            },
            mcp: TypeTimeout {
                default_secs: default_mcp_timeout(),
            },
            health: TypeTimeout {
                default_secs: default_health_timeout(),
            },
            embeddings: default_embeddings_timeout_section(),
        }
    }
}

/// Timeout for a specific type of operation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypeTimeout {
    #[serde(default = "default_llm_timeout")]
    pub default_secs: u64,
}

impl Default for TypeTimeout {
    fn default() -> Self {
        Self {
            default_secs: default_llm_timeout(),
        }
    }
}

// ─── FsConfig — GAR-261 ────────────────────────────────────────────────────

/// File-system glob and ignore configuration.
///
/// ```yaml
/// fs:
///   glob:
///     mode: picomatch   # picomatch | bash
///     dot: false        # match dotfiles with * ?
///   ignore:
///     use_gitignore: true
/// ```
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FsConfig {
    #[serde(default)]
    pub glob: FsGlobConfig,
    #[serde(default)]
    pub ignore: FsIgnoreConfig,
}

/// Glob matching configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FsGlobConfig {
    /// Matching mode: `"picomatch"` (default) or `"bash"`.
    #[serde(default = "default_glob_mode")]
    pub mode: String,
    /// If `true`, `*` and `?` will match dotfiles. Default: `false`.
    #[serde(default)]
    pub dot: bool,
}

fn default_glob_mode() -> String {
    "picomatch".to_string()
}

impl Default for FsGlobConfig {
    fn default() -> Self {
        Self {
            mode: default_glob_mode(),
            dot: false,
        }
    }
}

/// Ignore-file configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FsIgnoreConfig {
    /// Respect `.gitignore` files during traversal. Default: `true`.
    #[serde(default = "default_true")]
    pub use_gitignore: bool,
}

fn default_true() -> bool {
    true
}

impl Default for FsIgnoreConfig {
    fn default() -> Self {
        Self {
            use_gitignore: true,
        }
    }
}

// ─── Voice Config ──────────────────────────────────────────────────────────

fn default_tts_endpoint() -> String {
    "http://127.0.0.1:7860".to_string()
}

fn default_stt_endpoint() -> String {
    "http://127.0.0.1:9090".to_string()
}

fn default_voice_language() -> String {
    "pt".to_string()
}

/// Voice / TTS/STT configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceConfig {
    /// Whether voice mode is enabled (set at runtime via `--with-voice`).
    #[serde(default)]
    pub enabled: bool,

    /// TTS provider: "chatterbox", "hibiki", or "lmstudio" (default: "chatterbox").
    #[serde(default = "default_tts_provider")]
    pub tts_provider: String,

    /// TTS model name (only used for lmstudio provider).
    #[serde(default)]
    pub tts_model: Option<String>,

    /// Base URL of the Chatterbox Multilingual TTS server.
    #[serde(default = "default_tts_endpoint")]
    pub tts_endpoint: String,

    /// Base URL of the Whisper STT server.
    #[serde(default = "default_stt_endpoint")]
    pub stt_endpoint: String,

    /// Base URL of the Hibiki TTS server (alternative to Chatterbox).
    #[serde(default = "default_tts_endpoint")]
    pub hibiki_endpoint: String,

    /// Default language for TTS synthesis.
    #[serde(default = "default_voice_language")]
    pub language: String,
}

impl Default for VoiceConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            tts_provider: default_tts_provider(),
            tts_model: None,
            tts_endpoint: default_tts_endpoint(),
            stt_endpoint: default_stt_endpoint(),
            hibiki_endpoint: default_tts_endpoint(),
            language: default_voice_language(),
        }
    }
}

fn default_tts_provider() -> String {
    "chatterbox".to_string()
}

fn default_transport() -> String {
    "stdio".to_string()
}

fn default_mcp_http_agent_access_level() -> String {
    "consultation".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpServerConfig {
    /// Shell command to run (stdio transport).
    ///
    /// #1274: `default` — an HTTP/SSE entry of `mcp.json` has no `command`
    /// and is legitimate. Requiring it here made `load_mcp_json` silently
    /// drop such entries, so the operator's `allowed_tools` never reached
    /// the declared merge the admin restart reads, and a restart reconnected
    /// the server with every tool exposed. A stdio entry without a command
    /// is still refused — now explicitly, at the merge boundary (the loader)
    /// and at the boot arm (bootstrap) — because a defaulted `String` can no
    /// longer carry that guarantee by type.
    #[serde(default)]
    pub command: String,

    #[serde(default)]
    pub args: Vec<String>,

    #[serde(default)]
    pub env: HashMap<String, String>,

    #[serde(default = "default_transport")]
    pub transport: String,

    /// Future: HTTP transport URL
    pub url: Option<String>,

    /// Whether this server is enabled (default: true)
    pub enabled: Option<bool>,

    /// O nivel de acesso que as tools deste servidor exercem em nome de quem
    /// chama: `consultation`, `read_only` ou `restricted_execution`. E o
    /// operador quem declara. Ausente ou desconhecido, o gateway NAO registra
    /// as tools do servidor — e isso que impede um turno de canal remoto de
    /// alcancar, por uma ponte, o terminal de outro agente. Declarado, ele so
    /// entra se o nivel nao passar do que o proprio gateway pode (`read_only`
    /// sem sandbox verificado).
    #[serde(
        default,
        alias = "delegationLevel",
        skip_serializing_if = "Option::is_none"
    )]
    pub delegation_level: Option<String>,

    /// O que o servidor e, para a politica de autorizacao: `standard` (MCP
    /// convencional: busca, calendario, banco, n8n...), `agent` (ponte para
    /// outro agente) ou `execution` (executa comando ou codigo). Sem `kind` o
    /// servidor e desconhecido e o gateway nao registra as tools dele; o
    /// `filesystem` de referencia dispensa (o gateway confina os caminhos).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,

    /// `standard`: das tools em `allowed_tools`, as que o operador autoriza a
    /// escrever ou a ter efeito externo. As outras entram como leitura — e
    /// saem se o proprio servidor as anotar como escrita.
    #[serde(default, alias = "writeTools", skip_serializing_if = "Vec::is_empty")]
    pub write_tools: Vec<String>,

    /// `standard` por stdio: o operador aceita que este programa LOCAL rode
    /// com os direitos do usuario. Sem isto ele nao entra no gateway: um
    /// processo local alcanca o que o usuario alcanca, seja qual for o `kind`.
    #[serde(
        default,
        alias = "trustLocalProcess",
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub trust_local_process: bool,

    /// `agent`/`execution`: a identidade que o atestado do servidor tem de
    /// trazer. Ausente, vale a que ele atestar.
    #[serde(default, alias = "agentId", skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,

    /// Window, in seconds, of every call to this server (spawn + handshake,
    /// `tools/list`, `resources/*`, `prompts/*`, each `tools/call`). Absent =
    /// `timeouts.mcp.default_secs` (60 by default) — see
    /// [`McpServerConfig::timeout_efetivo`]. This line used to say "default:
    /// 30", the value the `garra mcp` subcommands hard-coded (#1793).
    ///
    /// #1273: deliberately NO `alias = "timeoutSecs"` here. The gateway's
    /// registry writer emits `timeoutSecs` on every entry with its own
    /// default (30) even when the operator never chose a timeout; aliasing
    /// it would silently override `timeouts.mcp.default_secs` at boot for
    /// exactly those servers. The tuning fields below are only written when
    /// explicitly set (`skip_serializing_if`), so aliasing them is pure
    /// round-trip fidelity.
    pub timeout: Option<u64>,

    /// GAR-190: Tool allowlist — only these tool names are registered into the agent runtime.
    /// If empty (default), all tools discovered from this server are available.
    /// Use this to restrict which tools an LLM can invoke from a given MCP server.
    ///
    /// Example:
    /// ```yaml
    /// mcp:
    ///   my-server:
    ///     allowed_tools: [web_search, read_file]
    /// ```
    #[serde(default)]
    pub allowed_tools: Vec<String>,

    /// GAR-293: Maximum virtual-memory limit for the child process (Unix only).
    /// Applied via `setrlimit(RLIMIT_AS)` before exec. No effect on Windows.
    /// Default: `None` (no limit).
    ///
    /// `alias = "memoryLimitMb"` (#1273): the gateway's registry writer
    /// spells this field in camelCase; accepting both spellings is what
    /// keeps an admin-written file's tuning values alive across a boot.
    #[serde(alias = "memoryLimitMb")]
    pub memory_limit_mb: Option<u64>,

    /// GAR-293: Maximum number of automatic restart attempts after a crash.
    /// When exceeded, the server stays offline until manually restarted via the admin API.
    /// Default: `5`.
    #[serde(alias = "maxRestarts")]
    pub max_restarts: Option<u32>,

    /// GAR-293: Base delay in seconds before the first restart attempt.
    /// Each subsequent attempt doubles the delay (exponential backoff), capped at 300s.
    /// Default: `5`.
    #[serde(alias = "restartDelaySecs")]
    pub restart_delay_secs: Option<u64>,

    /// #1075 (continuação): válvula de escape para o isolamento de ambiente.
    ///
    /// Por padrão (`false`) o processo do servidor MCP é iniciado com o
    /// ambiente construído do zero — allowlist mínima do gateway (`PATH`,
    /// `HOME`, locale, temp) mais o mapa `env` deste servidor. Segredos do
    /// gateway (`GARRAIA_JWT_SECRET`, chaves de provider, passphrase do
    /// cofre) **não** chegam ao filho.
    ///
    /// `true` restaura o comportamento antigo e entrega ao filho o ambiente
    /// inteiro do gateway, segredos inclusive. Existe apenas para destravar
    /// um servidor legado enquanto o operador migra as variáveis para `env`,
    /// e é registrado com `warn!` a cada conexão.
    ///
    /// ```yaml
    /// mcp:
    ///   meu-servidor:
    ///     env:
    ///       GITHUB_TOKEN: ghp_...
    ///     inherit_env: false   # default
    /// ```
    #[serde(default)]
    pub inherit_env: bool,
}

impl McpServerConfig {
    /// #1793: a janela, em segundos, de cada chamada a este servidor — o
    /// `timeout` da entrada quando declarado, `timeouts.mcp.default_secs`
    /// quando nao.
    ///
    /// Um lugar so para a regra que o boot do gateway aplicava inline: os
    /// subcomandos `garra mcp inspect|resources|prompts` usavam 30s fixos no
    /// lugar da config — um servidor que o gateway sobe em 45s (cache npx
    /// frio) "falhava" no `inspect` — e o `garra mcp list` mostrava esse 30
    /// como se fosse o timeout do servidor.
    pub fn timeout_efetivo(&self, timeouts: &TimeoutConfig) -> u64 {
        self.timeout.unwrap_or(timeouts.mcp.default_secs)
    }
}

#[cfg(test)]
mod tests {
    use super::AppConfig;

    /// #1858 fatia 2: o knob `agent.approval` nasce `always` (comportamento
    /// atual), aceita `never-confirm` e não reage à seção `agent` ausente.
    #[test]
    fn agent_approval_default_always_e_parse_kebab_case() {
        use garraia_common::ApprovalLevel;

        // Default do struct.
        assert_eq!(AppConfig::default().agent.approval, ApprovalLevel::Always);

        // Com a chave, nos dois valores.
        let config: AppConfig = serde_norway::from_str("agent:\n  approval: never-confirm\n")
            .expect("yaml should parse");
        assert_eq!(config.agent.approval, ApprovalLevel::NeverConfirm);

        let config: AppConfig =
            serde_norway::from_str("agent:\n  approval: always\n").expect("yaml should parse");
        assert_eq!(config.agent.approval, ApprovalLevel::Always);

        // #1858 fatia 4: o nível intermediário.
        let config: AppConfig =
            serde_norway::from_str("agent:\n  approval: session\n").expect("yaml should parse");
        assert_eq!(config.agent.approval, ApprovalLevel::Session);

        // Seção ausente => default (não panic, não inverta o default).
        let config: AppConfig = serde_norway::from_str("agent: {}\n").expect("yaml should parse");
        assert_eq!(config.agent.approval, ApprovalLevel::Always);

        // Nome desconhecido é erro, nunca portão aberto.
        assert!(serde_norway::from_str::<AppConfig>("agent:\n  approval: yolo\n").is_err());
    }

    /// TODO 2026-09-02: knobs do auto-learning. O default preserva o
    /// comportamento histórico (extração ligada, sem teto) e o YAML aceita
    /// os dois campos.
    #[test]
    fn memory_auto_extract_defaults_on_and_parses_from_yaml() {
        let padrao = super::MemoryConfig::default();
        assert!(padrao.auto_extract);
        assert_eq!(padrao.max_facts, None);

        let config: AppConfig =
            serde_norway::from_str("memory:\n  auto_extract: false\n  max_facts: 3\n")
                .expect("yaml should parse");
        assert!(!config.memory.auto_extract);
        assert_eq!(config.memory.max_facts, Some(3));

        // Seção ausente => defaults (não panic nem inverta o default).
        let config: AppConfig = serde_norway::from_str("agent: {}\n").expect("yaml should parse");
        assert!(config.memory.auto_extract);
        assert_eq!(config.memory.max_facts, None);
    }

    /// #962: o timeout de embeddings tem default proprio (30s) e NAO herda
    /// o do LLM (120s) — herdar era exatamente o bug, porque uma chamada que
    /// responde em milissegundos segurava o turno por dois minutos.
    #[test]
    fn embeddings_timeout_defaults_to_thirty_seconds_not_the_llm_timeout() {
        let padrao = super::TimeoutConfig::default();
        assert_eq!(padrao.embeddings.default_secs, 30);
        assert_eq!(padrao.llm.default_secs, 120);

        // E o default vale tambem quando a secao `timeouts:` existe sem ele.
        let config: AppConfig = serde_norway::from_str("timeouts:\n  llm:\n    default_secs: 90\n")
            .expect("yaml should parse");
        assert_eq!(config.timeouts.llm.default_secs, 90);
        assert_eq!(config.timeouts.embeddings.default_secs, 30);
    }

    /// #1793: a janela de um servidor MCP e o `timeout` da entrada quando
    /// declarado e `timeouts.mcp.default_secs` quando nao — nunca um 30 fixo,
    /// que era o que os subcomandos `garra mcp` aplicavam no lugar da config.
    #[test]
    fn janela_do_servidor_mcp_vem_da_entrada_ou_de_timeouts_mcp() {
        let config: AppConfig = serde_norway::from_str(
            "timeouts:\n  mcp:\n    default_secs: 77\n\
             mcp:\n  sem_janela:\n    command: x\n  com_janela:\n    command: x\n    timeout: 9\n",
        )
        .expect("yaml should parse");
        let sem = config.mcp.get("sem_janela").expect("entrada");
        let com = config.mcp.get("com_janela").expect("entrada");
        assert_eq!(sem.timeout_efetivo(&config.timeouts), 77);
        assert_eq!(com.timeout_efetivo(&config.timeouts), 9);

        // Sem a secao `timeouts:`, o default documentado (60s), nao 30.
        let padrao: AppConfig =
            serde_norway::from_str("mcp:\n  s:\n    command: x\n").expect("yaml should parse");
        let s = padrao.mcp.get("s").expect("entrada");
        assert_eq!(s.timeout_efetivo(&padrao.timeouts), 60);
    }

    /// #1593: `llm.<nome>.timeout_secs` chega pelo `extra` (flatten) e o
    /// acessor devolve Some/None conforme declarado — sem a chave, sem
    /// override; com a chave não-numérica, sem override tambem (o valor
    /// inutil nao pode virar janela por acidente).
    #[test]
    fn llm_timeout_secs_por_provider_via_accessor() {
        let config: AppConfig = serde_norway::from_str(
            "llm:\n  lento:\n    provider: ollama\n    timeout_secs: 600\n  rapido:\n    provider: openai\n",
        )
        .expect("yaml should parse");
        assert_eq!(
            config.llm.get("lento").and_then(|l| l.timeout_secs()),
            Some(600)
        );
        assert_eq!(
            config.llm.get("rapido").and_then(|l| l.timeout_secs()),
            None
        );

        // Chave presente mas não-numera: accessor devolve None em vez de
        // estourar — flatten guarda o valor cru, o tipo é conferido aqui.
        let config: AppConfig = serde_norway::from_str(
            "llm:\n  esquisito:\n    provider: ollama\n    timeout_secs: 'dez'\n",
        )
        .expect("yaml should parse");
        assert_eq!(
            config.llm.get("esquisito").and_then(|l| l.timeout_secs()),
            None
        );
    }

    #[test]
    fn app_config_defaults_include_memory_block() {
        let config = AppConfig::default();
        assert!(config.memory.enabled);
        assert!(!config.memory.shared_continuity);
        assert!(config.embeddings.is_empty());
    }

    /// #1126: os dois bancos de estado vivem sob o mesmo data_dir resolvido,
    /// e cada um tem o nome que a doc declara — `memory.db` para a memoria
    /// semantica, `hardware.db` para a presenca dos dispositivos. A CLI e o
    /// gateway leem destes metodos, nunca montam o caminho na mao.
    #[test]
    fn db_paths_live_under_the_resolved_data_dir() {
        let config = AppConfig::default();
        let dir = config.resolved_data_dir();
        assert_eq!(config.memory_db_path(), dir.join("memory.db"));
        assert_eq!(config.hardware_db_path(), dir.join("hardware.db"));

        // E o data_dir explicito vence — a resolucao e a mesma para os dois.
        let custom = AppConfig {
            data_dir: Some(std::path::PathBuf::from("/tmp/garra-data")),
            ..AppConfig::default()
        };
        assert_eq!(
            custom.hardware_db_path(),
            std::path::PathBuf::from("/tmp/garra-data/hardware.db")
        );
    }

    /// #1128: o banco de automações segue o mesmo contrato — `automations.db`
    /// sob o data_dir resolvido, fonte única para gateway e CLI.
    #[test]
    fn automations_db_path_lives_under_the_resolved_data_dir() {
        let config = AppConfig::default();
        assert_eq!(
            config.automations_db_path(),
            config.resolved_data_dir().join("automations.db")
        );
        let custom = AppConfig {
            data_dir: Some(std::path::PathBuf::from("/tmp/garra-data")),
            ..AppConfig::default()
        };
        assert_eq!(
            custom.automations_db_path(),
            std::path::PathBuf::from("/tmp/garra-data/automations.db")
        );
    }

    #[test]
    fn agent_persona_defaults_to_friendly() {
        // Plan 0250 (GAR-771): the warm persona is the default; persona_lang
        // is unset (PT-BR resolved at runtime).
        let config = AppConfig::default();
        assert_eq!(config.agent.persona, super::PersonaMode::Friendly);
        assert!(config.agent.persona_lang.is_none());
    }

    #[test]
    fn agent_persona_parses_neutral_lowercase() {
        // Plan 0250: the config contract is lowercase (`friendly` | `neutral`).
        let raw = r#"
gateway:
  host: "127.0.0.1"
  port: 3888
agent:
  persona: neutral
  persona_lang: "en"
"#;
        let config: AppConfig = serde_norway::from_str(raw).expect("parse");
        assert_eq!(config.agent.persona, super::PersonaMode::Neutral);
        assert_eq!(config.agent.persona_lang.as_deref(), Some("en"));
    }

    #[test]
    fn parses_memory_and_embedding_config() {
        let raw = r#"
gateway:
  host: "127.0.0.1"
  port: 3888
memory:
  enabled: true
  embedding_provider: "cohere-main"
  shared_continuity: true
embeddings:
  cohere-main:
    provider: cohere
    model: embed-english-v3.0
    api_key: test-key
    base_url: https://api.cohere.com
    dimensions: 1024
"#;

        let config: AppConfig = serde_norway::from_str(raw).expect("yaml should parse");
        assert!(config.memory.enabled);
        assert_eq!(
            config.memory.embedding_provider.as_deref(),
            Some("cohere-main")
        );
        assert!(config.memory.shared_continuity);

        let cohere = config
            .embeddings
            .get("cohere-main")
            .expect("cohere embedding provider should exist");
        assert_eq!(cohere.provider, "cohere");
        assert_eq!(cohere.model.as_deref(), Some("embed-english-v3.0"));
        assert_eq!(cohere.dimensions, Some(1024));
    }

    // ── ADR 0020 / #1126: seção `hardware:` (transporte MQTT) ──

    #[test]
    fn hardware_mqtt_parses_broker_username_and_password_env() {
        let raw = r#"
hardware:
  mqtt:
    broker: "127.0.0.1:1883"
    username: garra
    password_env: GARRA_MQTT_PASS
"#;
        let config: AppConfig = serde_norway::from_str(raw).expect("yaml should parse");
        let mqtt = config.hardware.mqtt.expect("hardware.mqtt should be Some");
        assert_eq!(mqtt.broker, "127.0.0.1:1883");
        assert_eq!(mqtt.username.as_deref(), Some("garra"));
        assert_eq!(mqtt.password_env.as_deref(), Some("GARRA_MQTT_PASS"));
        assert_eq!(mqtt.client_id_prefix, "garra");
    }

    // ── ADR 0020 / #1128: seção `hardware.automations:` (motor de regras) ──

    #[test]
    fn hardware_automations_parses_dir_e_risk_ceiling() {
        let raw = r#"
hardware:
  automations:
    dir: "rules/automations"
    risk_ceiling: "r2"
"#;
        let config: AppConfig = serde_norway::from_str(raw).expect("yaml should parse");
        let automacoes = config
            .hardware
            .automations
            .as_ref()
            .expect("automations should be Some");
        assert_eq!(automacoes.dir, "rules/automations");
        assert_eq!(automacoes.risk_ceiling, "r2");
        // E os helpers de resolucao.
        assert_eq!(
            config.automations_dir(),
            Some(config.resolved_data_dir().join("rules/automations"))
        );
        assert_eq!(config.automations_risk_ceiling(), Some("r2"));
    }

    #[test]
    fn hardware_automations_risk_ceiling_default_e_r1() {
        let raw = r#"
hardware:
  automations:
    dir: "rules"
"#;
        let config: AppConfig = serde_norway::from_str(raw).expect("yaml should parse");
        let automacoes = config.hardware.automations.expect("automations");
        assert_eq!(automacoes.risk_ceiling, "r1", "teto default é r1");
    }

    #[test]
    fn hardware_sem_automations_e_none_e_dir_none() {
        let config = AppConfig::default();
        assert!(config.hardware.automations.is_none());
        assert!(config.automations_dir().is_none());
        assert!(config.automations_risk_ceiling().is_none());
    }

    #[test]
    fn hardware_automations_dir_absoluto_vence() {
        // Absoluto na forma nativa: `/etc/...` nao tem letra de drive e no
        // Windows e relativo (viraria `<data_dir>/etc/...`). Aspas simples no
        // YAML para o `\` do Windows nao virar escape (#1762).
        let dir = if cfg!(windows) {
            r"C:\etc\garraia\regras"
        } else {
            "/etc/garraia/regras"
        };
        let raw = format!("hardware:\n  automations:\n    dir: '{dir}'\n");
        let config: AppConfig = serde_norway::from_str(&raw).expect("yaml should parse");
        assert_eq!(
            config.automations_dir(),
            Some(std::path::PathBuf::from(dir))
        );
    }

    #[test]
    fn hardware_default_has_no_mqtt() {
        let config = AppConfig::default();
        assert!(config.hardware.mqtt.is_none(), "sem seção, sem transporte");
    }

    #[test]
    fn hardware_mqtt_write_only_password_never_carries_value() {
        // Disciplina write-only do settings registry: config carrega o NOME
        // da env var; o valor só existe no ambiente.
        let raw = "hardware:\n  mqtt:\n    broker: '127.0.0.1:1883'\n";
        let config: AppConfig = serde_norway::from_str(raw).expect("yaml should parse");
        let mqtt = config.hardware.mqtt.expect("mqtt");
        assert!(mqtt.password_env.is_none());
        assert!(mqtt.username.is_none());
    }
}

#[cfg(test)]
mod mcp_http_config_tests {
    //! #1612 — as chaves de `garra_ask` na ponte MCP HTTP. Fail-closed por
    //! padrao: nada novo liga sozinho, e a secao inteira continua opcional.
    use super::{AppConfig, McpHttpConfig, OrchestratorMcpHttp};

    fn com_orquestradores(lista: Vec<OrchestratorMcpHttp>) -> McpHttpConfig {
        McpHttpConfig {
            orchestrators: lista,
            ..Default::default()
        }
    }

    #[test]
    fn redact_patterns_vazio_por_padrao_e_entradas_ruins_sao_ignoradas() {
        assert!(McpHttpConfig::default().redact_patterns.is_empty());
        let cfg = McpHttpConfig {
            redact_patterns: vec![
                r"corp-[0-9]{6}".into(),
                "".into(),
                "(".into(),
                "a*".into(),
                "x".repeat(super::MCP_HTTP_REDACT_PATTERN_LEN_MAX + 1),
            ],
            ..Default::default()
        };
        let (validos, problemas) = cfg.compilar_redact_patterns();
        assert_eq!(validos.len(), 1);
        assert!(validos[0].is_match("corp-123456"));
        assert_eq!(problemas.len(), 4, "{problemas:?}");
    }

    #[test]
    fn redact_patterns_acima_do_maximo_avisa_e_trunca() {
        let cfg = McpHttpConfig {
            redact_patterns: (0..super::MCP_HTTP_REDACT_PATTERNS_MAX + 1)
                .map(|i| format!("seg{i}x"))
                .collect(),
            ..Default::default()
        };
        let (validos, problemas) = cfg.compilar_redact_patterns();
        assert_eq!(validos.len(), super::MCP_HTTP_REDACT_PATTERNS_MAX);
        assert_eq!(problemas.len(), 1);
    }

    #[test]
    fn default_do_struct_e_fail_closed() {
        let padrao = McpHttpConfig::default();
        assert!(!padrao.allow_ask);
        assert!(padrao.ask_allowed_models.is_empty());
        assert_eq!(padrao.ask_budget_per_minute, 10);
        // Os campos antigos seguem como eram.
        assert!(!padrao.enabled);
        assert!(!padrao.allow_send);
        assert_eq!(padrao.max_history_messages, 50);
    }

    #[test]
    fn parseia_as_chaves_de_ask() {
        let config: AppConfig = serde_norway::from_str(
            "gateway:\n  mcp_http:\n    enabled: true\n    allow_ask: true\n    \
             ask_allowed_models:\n      - openrouter/auto\n      - z-ai/glm-5.3-flash\n    \
             ask_budget_per_minute: 3\n",
        )
        .expect("yaml should parse");
        let mcp = &config.gateway.mcp_http;
        assert!(mcp.enabled);
        assert!(mcp.allow_ask);
        assert_eq!(
            mcp.ask_allowed_models,
            vec![
                "openrouter/auto".to_string(),
                "z-ai/glm-5.3-flash".to_string()
            ]
        );
        assert_eq!(mcp.ask_budget_per_minute, 3);
        // `allow_send` nao foi tocado pela chave de ask.
        assert!(!mcp.allow_send);
    }

    /// #1615 — `garra_agent` nasce desligado, com orcamento baixo e teto de 300s.
    #[test]
    fn agent_default_fica_desligado_com_orcamento_e_teto_modestos() {
        let padrao = McpHttpConfig::default();
        assert!(!padrao.allow_agent);
        assert_eq!(padrao.agent_budget_per_minute, 2);
        assert_eq!(padrao.agent_max_seconds, 300);
        assert!(!crate::FERRAMENTAS_DE_ORQUESTRADOR.is_empty());
        assert!(crate::FERRAMENTAS_DE_ORQUESTRADOR.contains(&"agent"));
    }

    #[test]
    fn parseia_as_chaves_de_agent() {
        let config: AppConfig = serde_norway::from_str(
            "gateway:\n  mcp_http:\n    enabled: true\n    allow_agent: true\n    \
             agent_budget_per_minute: 1\n    agent_max_seconds: 120\n",
        )
        .expect("yaml should parse");
        let mcp = &config.gateway.mcp_http;
        assert!(mcp.allow_agent);
        assert_eq!(mcp.agent_budget_per_minute, 1);
        assert_eq!(mcp.agent_max_seconds, 120);
        // `allow_ask` nao foi tocado pela chave de agent.
        assert!(!mcp.allow_ask);
    }

    /// Secao `mcp_http` ausente (instalacao antiga) => defaults, sem erro.
    #[test]
    fn secao_mcp_http_ausente_usa_defaults() {
        let config: AppConfig =
            serde_norway::from_str("gateway:\n  host: 127.0.0.1\n").expect("yaml should parse");
        let mcp = &config.gateway.mcp_http;
        assert!(!mcp.enabled);
        assert!(!mcp.allow_ask);
        assert!(mcp.ask_allowed_models.is_empty());
        assert_eq!(mcp.ask_budget_per_minute, 10);
    }

    /// Config sem nenhuma chave nova (so as antigas) continua valendo: o
    /// default de `allow_ask` nao muda por causa da existencia dos campos.
    #[test]
    fn chaves_antigas_sem_as_novas_mantem_ask_desligado() {
        let config: AppConfig = serde_norway::from_str(
            "gateway:\n  mcp_http:\n    enabled: true\n    allow_send: true\n",
        )
        .expect("yaml should parse");
        assert!(config.gateway.mcp_http.allow_send);
        assert!(!config.gateway.mcp_http.allow_ask);
    }

    /// #1613 — sem `orchestrators`, nao ha orquestrador nenhum: so o dono.
    #[test]
    fn orquestradores_default_e_lista_vazia() {
        assert!(McpHttpConfig::default().orchestrators.is_empty());
        let config: AppConfig =
            serde_norway::from_str("gateway:\n  mcp_http:\n    enabled: true\n").expect("yaml");
        assert!(config.gateway.mcp_http.orchestrators.is_empty());
        assert!(config.gateway.mcp_http.orquestradores_validos().is_empty());
        assert!(
            config
                .gateway
                .mcp_http
                .problemas_dos_orquestradores()
                .is_empty()
        );
    }

    #[test]
    fn parseia_orquestradores_da_forma_documentada() {
        let config: AppConfig = serde_norway::from_str(
            "gateway:\n  mcp_http:\n    orchestrators:\n      - nome: badgood\n        \
             key_env: BADGOOD_MCP_KEY\n        tools: [status, send_message]\n        \
             chats: [-100123456789]\n",
        )
        .expect("yaml should parse");
        let o = &config.gateway.mcp_http.orchestrators[0];
        assert_eq!(o.nome, "badgood");
        assert_eq!(o.key_env, "BADGOOD_MCP_KEY");
        assert_eq!(o.tools, vec!["status", "send_message"]);
        assert_eq!(o.chats, vec![-100123456789]);
        assert!(
            config
                .gateway
                .mcp_http
                .problemas_dos_orquestradores()
                .is_empty()
        );
    }

    /// Cada erro de forma sai com o campo e o passo; nenhum ecoa o `key_env`.
    #[test]
    fn problemas_dos_orquestradores_dizem_o_passo_e_nao_ecoam_o_token() {
        let mcp = com_orquestradores(vec![
            OrchestratorMcpHttp {
                nome: String::new(),
                key_env: "BADGOOD_MCP_KEY".into(),
                ..Default::default()
            },
            OrchestratorMcpHttp {
                nome: "dono".into(),
                key_env: "X_KEY".into(),
                ..Default::default()
            },
            OrchestratorMcpHttp {
                nome: "vazio".into(),
                key_env: String::new(),
                ..Default::default()
            },
            OrchestratorMcpHttp {
                nome: "token-na-config".into(),
                key_env: "sk-or-v1-segredo-colado-por-engano".into(),
                ..Default::default()
            },
            OrchestratorMcpHttp {
                nome: "tools-erradas".into(),
                key_env: "TOOLS_KEY".into(),
                tools: vec!["garra_status".into(), "send_message".into()],
                ..Default::default()
            },
        ]);
        let problemas = mcp.problemas_dos_orquestradores();
        let juntos = problemas.join("\n");
        assert!(juntos.contains("falta `nome`"), "{juntos}");
        assert!(juntos.contains("reservado"), "{juntos}");
        assert!(juntos.contains("`key_env` esta vazio"), "{juntos}");
        assert!(juntos.contains("nao o token"), "{juntos}");
        assert!(
            juntos.contains("tool `garra_status` nao existe"),
            "{juntos}"
        );
        assert!(
            !juntos.contains("segredo-colado"),
            "ecoou o token: {juntos}"
        );
        assert!(!juntos.contains("sk-or-v1"), "ecoou o token: {juntos}");
    }

    /// Nome repetido invalida as duas entradas: nenhuma atribui chamadas.
    #[test]
    fn nome_repetido_invalida_todas_as_ocorrencias() {
        let entrada = |chave: &str| OrchestratorMcpHttp {
            nome: "badgood".into(),
            key_env: chave.into(),
            ..Default::default()
        };
        let mcp = com_orquestradores(vec![entrada("A_KEY"), entrada("B_KEY")]);
        assert!(mcp.orquestradores_validos().is_empty());
        assert!(
            mcp.problemas_dos_orquestradores()
                .iter()
                .any(|p| p.contains("mais de uma vez"))
        );
    }

    /// Entrada valida passa; a invalida sai da lista sem derrubar a outra.
    #[test]
    fn validos_filtra_so_as_entradas_que_autenticam() {
        let mcp = com_orquestradores(vec![
            OrchestratorMcpHttp {
                nome: "badgood".into(),
                key_env: "BADGOOD_MCP_KEY".into(),
                ..Default::default()
            },
            OrchestratorMcpHttp {
                nome: "sem-chave".into(),
                key_env: "tok-com-hifen".into(),
                ..Default::default()
            },
        ]);
        let validos = mcp.orquestradores_validos();
        assert_eq!(validos.len(), 1);
        assert_eq!(validos[0].nome, "badgood");
    }

    /// O token vem do ambiente pelo nome, e nunca da config. Sem a variavel,
    /// ou com ela em branco, nao ha token.
    #[test]
    fn token_vem_do_ambiente_pelo_nome_declarado() {
        const VAR: &str = "GARRA_TESTE_1613_TOKEN_CONFIG";
        let o = OrchestratorMcpHttp {
            nome: "badgood".into(),
            key_env: VAR.into(),
            ..Default::default()
        };
        // SAFETY: nome de variavel exclusivo deste teste; ninguem mais o le.
        unsafe { std::env::remove_var(VAR) };
        assert_eq!(o.token(), None);
        // SAFETY: idem.
        unsafe { std::env::set_var(VAR, "   ") };
        assert_eq!(o.token(), None, "branco nao e token");
        // SAFETY: idem.
        unsafe { std::env::set_var(VAR, "  tok-do-badgood  ") };
        assert_eq!(o.token().as_deref(), Some("tok-do-badgood"));
        // SAFETY: idem.
        unsafe { std::env::remove_var(VAR) };
    }
}
