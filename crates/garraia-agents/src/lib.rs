pub mod capacidades;
#[cfg(feature = "mcp")]
pub mod mcp;

pub mod a2a;
pub mod anthropic;
pub mod auto_router;
/// #1778: o cliente HTTP dos providers a partir de `timeouts`, compartilhado
/// entre o bootstrap do gateway e a CLI.
pub mod cliente_llm;
pub mod context_policy;
pub mod delegacao;
#[cfg(feature = "dev-echo-provider")]
pub mod echo;
pub mod embeddings;
pub mod evidence;
pub mod exec_context;
pub mod execution_budget;
/// #1272 S3: argv e env endurecidos do `git` das tools de leitura.
mod git_endurecido;
pub mod isolamento;
pub mod llama_cpp;
pub mod memory_extractor;
pub mod memory_noise;
pub mod memory_reindex;
pub mod modes;
pub mod multi_agent;
/// #1438: observabilidade local de confiabilidade (ferramentas, MCP, canal).
pub mod observabilidade;
pub mod ollama;
pub mod openai;
pub mod openai_codex;
pub mod orchestrator;
pub mod persona;
pub mod provider_resilience;
pub mod providers;
pub mod quantization;
pub mod runtime;
pub mod sandbox;
/// #1225 S2: spawn das tools de programa pela `SandboxPolicy`.
pub(crate) mod sandbox_spawn;
pub mod tools;
pub use delegacao::{Concessao, NivelDeAcesso, PedidoDeDelegacao, RecusaDeDelegacao};
pub use sandbox::{SandboxBackend, SandboxMode, SandboxPolicy};
/// #1712: coletor comum do inventário + liberação de ferramentas.
pub mod ferramentas_visiveis;
pub mod recusa_de_credencial;
pub mod turn_events;
pub mod turn_stats;

pub use ferramentas_visiveis::{FerramentaVisivel, OrigemDaPermissao, VisaoDeFerramentas};
pub use recusa_de_credencial::RecusaDeCredencial;

pub use anthropic::AnthropicProvider;
#[cfg(feature = "dev-echo-provider")]
pub use echo::EchoProvider;
pub use embeddings::{
    CohereEmbeddingProvider, EmbeddingProvider, OllamaEmbeddingProvider, OpenAiEmbeddingProvider,
    ResilientEmbeddingProvider,
};
pub use evidence::{
    AlegacaoOperacional, Claim, ClaimError, Divergencia, EvidenceRef, LinhaSuperficie,
    PolaridadeAlegada, SurfaceSummary, VerificationStatus, detect_divergencia, evidence_from_event,
};
pub use execution_budget::ExecutionBudget;
pub use llama_cpp::{KvCacheType, LlamaCppConfig, LlamaCppProvider};
pub use memory_noise::{DEFAULT_MIN_CHARS, DEFAULT_NOISE_PHRASES, MIN_CHARS_MAX, NoisePolicy};
pub use memory_reindex::{
    DEFAULT_REINDEX_BATCH_SIZE, ReindexOptions, ReindexReport, preview_reindex,
    reindex_missing_embeddings,
};
pub use modes::{
    AgentMode, ModeContext, ModeEngine, ModeLimits, ModeLlmConfig, ModeProfile, ToolPolicy,
};
pub use multi_agent::{
    AgentCoordinator, AgentHandle, AgentProgress, AgentResult, AgentStatus, DbRunLedger,
    MultiAgentSummary, NoopLedger, RunLedger, SubAgentConfig,
};
pub use ollama::{OllamaProvider, PullProgress, normalize_ollama_tag};
pub use openai::OpenAiProvider;
pub use orchestrator::{
    Orchestrator, OrchestratorLimits, OrchestratorPlan, OrchestratorStep, OrchestratorSummary,
    StepDetail, StepStatus, ValidationResult,
};
pub use persona::{
    DEFAULT_PERSONA_EN, DEFAULT_PERSONA_PT, Lang, PersonaMode, default_persona,
    resolve_system_prompt,
};
pub use provider_resilience::{CircuitBreaker, FallbackConfig, ResilienceManager, RetryPolicy};
pub use providers::{
    ChatMessage, ChatRole, ContentBlock, LlmProvider, LlmRequest, LlmResponse, MessagePart,
    PresetDoOpenRouter, StreamEvent, ToolDefinition, ValidacaoDeModelo, VarianteDoOpenRouter,
    preset_do_openrouter, status_http_do_erro, variante_do_openrouter,
};
pub use quantization::{ModelQuant, auto_select_quant, detect_vram_bytes};
pub use runtime::{
    AgentRuntime, NOTA_GARRA_STATUS_EN, NOTA_GARRA_STATUS_PT, resolve_provider_from_model,
};
pub use tools::{
    BashTool, CodeReviewTool, DeviceExecuteTool, DeviceListTool, DeviceReadTool, DeviceToolsConfig,
    EventTrigger, EventType, FileJail, FileJailDenial, FileReadTool, FileWriteTool, ListDirTool,
    RepoSearchTool, RunTestsTool, ScheduleHeartbeat, ScheduleRecurring, ScheduledTask, TaskStatus,
    Tool, ToolContext, ToolOutput, TriggerRegistry, WebFetchTool, WebSearchTool, WebhookTrigger,
};
pub use turn_events::{
    DesfechoDaChamada, TurnEvent, TurnSink, summarize_tool_input, summarize_tool_output,
};
// #1343: o escopo de aprovacao entre turnos, para os canais aderirem.
pub use tools::pending_approval::ApprovalScope;

pub use capacidades::Capacidade;
#[cfg(feature = "mcp")]
pub use mcp::{McpFailureCause, McpServerState, McpServerStatus};
#[cfg(feature = "mcp")]
pub use mcp::{McpManager, McpPromptInfo, McpResourceInfo, McpToolInfo};
