mod admin_cmd;
mod agents;
mod ask;
mod banner;
mod binario;
mod bind_gate;
mod boot_gate_cli;
mod capability_prompt;
mod chat;
mod chat_input;
mod chatgpt_cmd;
mod cli_args;
mod cli_inspect_tool;
mod config_cmd;
mod defaults;
mod desktop;
mod doctor;
mod doctor_binario;
mod doctor_mcp;
mod doctor_whatsapp;
mod efeitos_de_ferramenta;
mod estado_declarado;
mod glob_cmd;
mod logs_cmd;
mod max_power;
mod mcp_agent;
mod mcp_atestado;
mod mcp_server;
mod memory_cmd;
mod migrate;
mod migrate_workspace;
mod parent_watch;
mod repo_workflow;
mod runs_cmd;
#[cfg(unix)]
mod sigpipe;
mod skills_cmd;
mod sonda_de_provider;
mod systemd_guard;
mod tasks_cmd;
mod team;
mod tool_history;
mod tracing_setup;
mod ui;
mod uninstall;
mod update;
mod update_scan;
mod verify;
mod whatsapp;
mod wizard;

use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::{ArgAction, CommandFactory, Parser, Subcommand};
use garraia_security::{RedactingMakeWriter, RedactingWriter};
use tracing_appender::rolling;
// So o `start_daemon` (unix) monta o filtro aqui; o resto vive em
// `tracing_setup`. Sem o cfg, o clippy do Windows acusa import morto (#1762).
#[cfg(unix)]
use tracing_subscriber::EnvFilter;
use tracing_subscriber::util::SubscriberInitExt;

/// Initialize OpenTelemetry tracing + Prometheus metrics if enabled.
///
/// Fail-soft invariant: any init error is logged internally by
/// `garraia_telemetry::init` via `tracing::warn!` and the gateway continues
/// without telemetry. The returned `Guard` must be bound to a named variable
/// that lives until end of main scope so Drop flushes exporters; the outer
/// `Option` is retained for symmetry with existing call-site patterns but
/// is always `Some(_)` after plan 0026 (GAR-411 M3 signature change —
/// `init()` no longer returns `Result`).
///
/// Plan 0024 (GAR-412) amends the return type to `(Option<Guard>, TelemetryConfig)`
/// so the gateway can consume the same single-snapshot config used here
/// (no second `from_env()` read in `server.rs`, per code review MEDIUM).
#[cfg(feature = "telemetry")]
fn init_telemetry_guard() -> (
    Option<garraia_gateway::garraia_telemetry::Guard>,
    garraia_gateway::garraia_telemetry::TelemetryConfig,
) {
    let telemetry_config =
        garraia_gateway::garraia_telemetry::TelemetryConfig::from_env().unwrap_or_default();
    let guard = garraia_gateway::garraia_telemetry::init(telemetry_config.clone());
    (Some(guard), telemetry_config)
}

#[derive(Parser)]
#[command(name = "garra", version, about = "GarraIA - Personal AI Assistant")]
struct Cli {
    #[command(subcommand)]
    command: Commands,

    /// Log level for the persistent log file (trace, debug, info, warn, error)
    #[arg(long, default_value = "info", global = true)]
    log_level: String,

    /// Show concise operational info (provider, model, tools) on the console
    #[arg(long, global = true)]
    verbose: bool,

    /// Enable debug mode: full tracing on the console and in the log file
    #[arg(long, global = true)]
    debug: bool,
}

#[derive(Subcommand)]
enum Commands {
    /// Start the gateway server
    Start {
        /// Host to bind to. Reads `HOST` env var (Runpod / container
        /// runtimes set this); explicit `--host` flag wins. GAR-603.
        #[arg(long, env = "HOST", default_value = "127.0.0.1")]
        host: String,

        /// Port to listen on. Reads `PORT` env var (Runpod / container
        /// runtimes set this); explicit `--port` flag wins. GAR-603.
        #[arg(long, env = "PORT", default_value = "3888")]
        port: u16,

        /// Run as a background daemon
        #[arg(long, short = 'd')]
        daemon: bool,

        /// Enable voice mode (Chatterbox TTS)
        #[arg(long)]
        with_voice: bool,

        /// Encerra o gateway quando o processo de PID <PID> (quem o lancou, ex.:
        /// o app desktop) sumir. Evita que o sidecar fique orfao numa morte
        /// abrupta do pai no Linux/macOS, onde nao ha equivalente do Job Object
        /// do Windows. So vale em primeiro plano. Flag e nao env, para o PID
        /// nao vazar para processos filhos. #1636.
        ///
        /// `conflicts_with = "daemon"`: um daemon se destaca do pai de
        /// proposito, entao vigia-lo nao faz sentido. Preferimos falhar alto
        /// (`-d --exit-with-parent` e erro de uso) a um no-op silencioso.
        #[arg(
            long = "exit-with-parent",
            value_name = "PID",
            conflicts_with = "daemon"
        )]
        exit_with_parent: Option<u32>,
    },

    /// Show the full GarraIA banner and what each command does
    About,

    /// Stop the running daemon
    Stop,

    /// Restart the daemon (stop if running, then start)
    Restart {
        /// Host to bind to. Reads `HOST` env var like `start` (#1261: without
        /// it, restarting a RunPod/`HOST` daemon rebound it to loopback).
        #[arg(long, env = "HOST", default_value = "127.0.0.1")]
        host: String,

        /// Port to listen on. Reads `PORT` env var like `start`.
        #[arg(long, env = "PORT", default_value = "3888")]
        port: u16,

        /// Run as a background daemon
        #[arg(long, short = 'd')]
        daemon: bool,

        /// Enable voice mode (Chatterbox TTS)
        #[arg(long)]
        with_voice: bool,
    },

    /// Show current status
    Status,

    /// Show the GarraIA log (#943)
    ///
    /// Le o arquivo canonico direto: nao fala com o gateway e nao precisa que
    /// ele esteja rodando — que e justamente quando o log importa.
    Logs {
        /// Follow new entries until interrupted (Ctrl+C)
        #[arg(long, short = 'f')]
        follow: bool,

        /// How many lines from the end to show
        #[arg(long, short = 'n', default_value_t = logs_cmd::LINHAS_PADRAO)]
        lines: usize,

        /// Print the log path and exit
        #[arg(long)]
        path: bool,
    },

    /// Diagnose the installation (platform, dirs, config, providers, daemon)
    Doctor {
        /// Emit a machine-readable JSON report instead of human output
        #[arg(long, global = true)]
        json: bool,

        /// Treat config warnings as errors (exit 2)
        #[arg(long, global = true)]
        strict: bool,

        /// One area end to end instead of the whole installation
        #[command(subcommand)]
        area: Option<DoctorArea>,
    },

    /// Run the onboarding wizard
    Init,

    /// Manage channels
    Channel {
        #[command(subcommand)]
        action: ChannelCommands,
    },

    /// Manage plugins (requires --features plugins)
    #[cfg(feature = "plugins")]
    Plugin {
        #[command(subcommand)]
        action: PluginCommands,
    },

    /// Manage skills
    Skill {
        #[command(subcommand)]
        action: SkillCommands,
    },

    /// Sign in with ChatGPT: usar o plano do ChatGPT no GarraIA (provider
    /// `openai-codex`) — login, logout, status, modelos, teste e configuracao.
    //
    // `name` explicito: o clap derivaria `chat-gpt` de `ChatGpt`.
    #[command(name = "chatgpt")]
    ChatGpt {
        #[command(subcommand)]
        action: ChatGptCommands,
    },

    /// Admin panel helpers that need shell access on the host (#1122)
    Admin {
        #[command(subcommand)]
        action: AdminCommands,
    },

    /// Manage MCP servers
    Mcp {
        #[command(subcommand)]
        action: McpCommands,
    },

    /// Migrate data from other platforms
    Migrate {
        #[command(subcommand)]
        action: MigrateCommands,
    },

    /// Update to the latest release
    Update {
        /// Skip confirmation prompt
        #[arg(long, short = 'y')]
        yes: bool,
        /// Only scan the PATH for other garraia/garra binaries (no download)
        #[arg(long)]
        check_binaries: bool,
    },

    /// Roll back to the previous version
    Rollback,

    /// Uninstall this CLI (binary, alias, Termux wrappers; --purge adds config and data dirs)
    ///
    /// Exit codes: 0 done or nothing to do · 1 cancelled at the prompt · 64 no
    /// terminal and no `--yes` (EX_USAGE) · 70 a removal failed (EX_SOFTWARE) ·
    /// 78 the daemon belongs to a systemd unit (EX_CONFIG) — removing the
    /// binary from under a managed unit leaves it crash-looping.
    Uninstall {
        /// Skip the confirmation prompt (required when stdin is not a terminal)
        #[arg(long, short = 'y')]
        yes: bool,
        /// Also remove the config dir, the data dir and the legacy ~/.garraia
        #[arg(long)]
        purge: bool,
        /// Also scan the PATH and system dirs for other garraia/garra binaries
        #[arg(long)]
        all_binaries: bool,
    },

    /// Test and debug glob patterns
    Glob {
        #[command(subcommand)]
        action: GlobCommands,
    },

    /// Interactive AI chat (local-first REPL)
    Chat {
        /// Override provider: ollama, llamacpp, anthropic, openai, openrouter, or
        /// the name of an `llm:` entry in config.yml. The endpoint and the key
        /// both come from that entry (`llm.<name>.base_url` / `.api_key`).
        #[arg(long, short = 'p')]
        provider: Option<String>,

        /// Override model name
        #[arg(long, short = 'm')]
        model: Option<String>,

        /// Custom LLM endpoint URL (for LM Studio, vLLM, etc.)
        #[arg(long, short = 'u')]
        url: Option<String>,

        /// Optional wall-clock ceiling over the WHOLE turn (LLM + tools), in
        /// seconds, range [1, 600]. Without the flag there is no turn ceiling:
        /// the turn runs until the model finishes — but each individual LLM
        /// call is still capped by `timeouts.llm.default_secs` from config.yml
        /// (120s by default, `0` to disable), overridable per provider with
        /// `llm.<name>.timeout_secs`. Ctrl+C still cancels the turn, and the
        /// 30s per-tool limit and the providers' connect timeout stay in force
        /// regardless. When the ceiling fires, the text already streamed and
        /// the tool evidence stay in the history, marked as interrupted.
        #[arg(long, value_parser = clap::value_parser!(u64).range(1..=600))]
        timeout_secs: Option<u64>,

        /// Pull a missing Ollama model without asking first.
        #[arg(long, short = 'y')]
        yes: bool,

        /// Keep the conversation on disk. Every turn goes to
        /// `<data_dir>/sessions.db` and the session id is printed on start,
        /// so `--resume` can pick the conversation up later. Off by
        /// default: without it nothing is written, and no database is even
        /// opened (#1088). The REPL's line history (arrow keys) follows the
        /// same switch: written to `<garraia_dir>/history` only in this
        /// mode, kept in memory otherwise (#1297).
        #[arg(long)]
        persist: bool,

        /// Reopen a persisted session, loading its history before the first
        /// turn. Implies persistence for the turns that follow, so the
        /// resumed conversation keeps growing in the same session (#1088).
        ///
        /// With no value (or the value `latest`), picks the session with the
        /// most recent activity on this CLI instead of requiring the id —
        /// after a crash/timeout, the interrupted turn IS the target
        /// (#1300).
        #[arg(long, value_name = "SESSION_ID", num_args = 0..=1, default_missing_value = "latest")]
        resume: Option<String>,

        /// Start in an agent mode (#1858): auto, search, architect, code, ask,
        /// debug, orchestrator, review or edit — the same modes the gateway
        /// and the Web Console use, enforced by the same tool gate. `search`
        /// and `architect` are read-only. Without the flag there is no tool
        /// policy, as before; `/mode` changes it inside the session. It only
        /// restricts: the mode's tool policy, plus its own limits, which can
        /// lower the turn budget but never raise it. It never skips the bash
        /// confirmation tier nor the hard-deny. `auto` picks the mode from
        /// each message and runs without policy when the heuristic can't tell.
        #[arg(long, value_name = "MODE")]
        mode: Option<String>,

        /// #1858 fatia 2: run WITHOUT the per-command confirmation tier —
        /// risky commands execute instead of asking. The hard-deny still
        /// blocks (`mkfs`, fork bomb, exfiltration patterns) and the
        /// fail-closed paths without a confirmation channel stay closed.
        /// Every command executed under it is recorded (WARN log + JSONL in
        /// `<data_dir>/audit/never-confirm.jsonl`). Opt-in only: session
        /// scope, never the default, never persisted, never suggested.
        #[arg(long, visible_alias = "dangerously-skip-permissions")]
        yolo: bool,
    },

    /// Non-interactive AI query — single message in, single answer out
    /// (GAR-579). LLM-only, no tools registered, no banner, no ANSI.
    Ask {
        /// Message to send. If absent, reads from stdin (64 KiB cap).
        message: Option<String>,

        /// Override provider: ollama, llamacpp, anthropic, openai, openrouter, or
        /// the name of an `llm:` entry in config.yml. The endpoint and the key
        /// both come from that entry (`llm.<name>.base_url` / `.api_key`).
        #[arg(long, short = 'p')]
        provider: Option<String>,

        /// Override model name
        #[arg(long, short = 'm')]
        model: Option<String>,

        /// Custom LLM endpoint URL (for LM Studio, vLLM, etc.)
        #[arg(long, short = 'u')]
        url: Option<String>,

        /// Emit a single-line JSON envelope (`garra.ask.v1`) on stdout.
        #[arg(long)]
        json: bool,

        /// LLM call timeout in seconds. Default 60, range [1, 600].
        /// Exceeding the timeout returns exit code 124. Each provider call is
        /// also capped by `timeouts.llm.default_secs` from the config, or by
        /// `llm.<name>.timeout_secs` (#1778); when that window fires first it
        /// is a timeout too — exit 124, with a message naming the config key
        /// to raise (#1790).
        #[arg(long, default_value_t = 60, value_parser = clap::value_parser!(u64).range(1..=600))]
        timeout_secs: u64,

        /// Override the system prompt with an inline string.
        #[arg(long)]
        system_prompt: Option<String>,

        /// Pull a missing Ollama model without asking first. `ask` never
        /// prompts, so without this flag a missing model is a clean error.
        #[arg(long, short = 'y')]
        yes: bool,
    },

    /// Inspect, repair, and prune the semantic memory (#950).
    ///
    /// Opens the same `memory.db` the gateway uses (`AppConfig::memory_db_path`)
    /// and, when a subcommand needs one, the same embedding provider — so what
    /// `reindex` writes is exactly what the agent's recall reads back.
    Memory {
        #[command(subcommand)]
        action: MemoryCommands,
    },

    /// Read the durable ledger of agent runs (#1227).
    ///
    /// Opens the same `sessions.db` the gateway writes to, without talking to
    /// it — so it answers "what was in flight?" precisely when the gateway is
    /// down. Read-only: converting leftover `running` rows into `interrupted`
    /// belongs to the boot hook, not to a listing.
    Runs {
        #[command(subcommand)]
        action: RunsCommands,
    },

    /// List scheduled tasks and re-authorize the ones that need it (#1985).
    ///
    /// A scheduled task runs with the authority of whoever created it,
    /// recorded at creation. A task that predates that record runs read-only
    /// on a remote session; `tasks authorize` is how the machine's operator
    /// grants it operator access. Works on `sessions.db` directly, like
    /// `runs`.
    Tasks {
        #[command(subcommand)]
        action: TasksCommands,
    },

    /// Operate the skills pipeline: mine session logs, list candidates and
    /// installed skills (#1901).
    ///
    /// Pipeline de aprendizado — nao confundir com `garra skill` (singular),
    /// que instala/lista o catalogo operacional de skills do agente.
    ///
    /// Uses the learning registry's global and project skill directories.
    /// Mining reads JSON SessionRecord logs from `$HOME/.garra/sessions` and
    /// writes candidates to the global root (`~/.garra/skills/_candidates`);
    /// the candidate listing reads both scopes, like the gateway.
    Skills {
        #[command(subcommand)]
        action: SkillsCommands,
    },

    /// Inspect, validate, and diagnose the effective configuration
    Config {
        #[command(subcommand)]
        action: ConfigCommands,
    },

    /// Start an MCP (Model Context Protocol) server over stdio exposing
    /// the `garra_ask` tool (GAR-583). Designed for Claude Desktop /
    /// Claude Code integration. Stdout is reserved for the JSON-RPC
    /// channel; logs go to stderr.
    McpServer,

    /// Activate GarraMaxPower agent-pipeline mode (GAR-494 / GAR-492 epic).
    ///
    /// Without --goal: prints banner + numbered pipeline menu.
    /// With --goal: detects the best entry point by keyword matching, prints
    /// the selected route + rationale, then runs the agent team over the goal
    /// (brainstorm → spec → plan → execute → review → merge).
    ///
    /// Execution is provider-backed when a default LLM provider resolves (the
    /// same chain as `chat`, one call per pipeline stage), and deterministic
    /// (offline) otherwise; the output line `execution:` says which one ran.
    MaxPower {
        /// Goal or task description for automatic pipeline routing.
        /// Omit to see the interactive menu.
        #[arg(long, short = 'g')]
        goal: Option<String>,

        /// Pipeline mode: `new` (start fresh), `existing` (resume from last
        /// checkpoint), `auto` (detect from project state).
        #[arg(long, short = 'm', default_value = "auto", value_parser = ["new", "existing", "auto"])]
        mode: String,
    },

    /// Provision the external agents (GarraIA, Hermes, OpenClaw, Claude Code)
    /// and point them all at one provider + model.
    ///
    /// Thin front-end over AgentDeck, which owns the adapters, the deck UI and
    /// the agent groups. Flags after the subcommand are passed through verbatim.
    Agents {
        #[command(subcommand)]
        action: AgentsCommands,
    },

    /// Locate and launch the installed GarraIA Desktop app (#1181, M1).
    ///
    /// The CLI never embeds a GUI and gains no Tauri dependency: it resolves
    /// the installed executable (platform install dir -> PATH -> next to this
    /// binary) and spawns it. Exit codes (sysexits): 0 ok, 69 not installed,
    /// 70 found but failed to launch.
    Desktop {
        /// Report whether the app is installed and where, without launching.
        #[arg(long)]
        status: bool,

        /// Print the resolved path and exit, without launching (scriptable).
        #[arg(long)]
        no_launch: bool,
    },

    /// Conecta o WhatsApp ao GarraIA: numero pessoal por QR, ou WhatsApp
    /// Business pela Cloud API da Meta (#1238, ADR 0023).
    ///
    /// Sem subcomando, mostra o menu de duas opcoes. Sem TTY, imprime as duas
    /// opcoes com o comando de cada uma e sai 0 — mesma postura do `garraia
    /// init`. Exit codes (sysexits): 0 ok, 1 cancelado, 69 falta Node / nao ha
    /// sessao, 70 erro interno.
    //
    // `name` explicito porque o clap deriva kebab-case do nome da variante, e
    // `WhatsApp` viraria `whats-app` — um comando que ninguem digitaria. O
    // teste `whatsapp_smoke` e quem pega isso. Comentario comum (`//`), e nao
    // doc comment: o clap publica o doc comment inteiro no `--help`.
    #[command(name = "whatsapp")]
    WhatsApp {
        #[command(subcommand)]
        action: Option<WhatsAppCommands>,
    },

    /// Run the local validation pipeline: fmt check, clippy, test, flutter
    /// analyze, gitleaks detect (GAR-501).
    ///
    /// Exit codes (sysexits): 0 all pass, 2 step failed.
    /// Steps `flutter` and `gitleaks` are auto-skipped when the tool is absent.
    Verify {
        /// Emit JSON report instead of human-readable output.
        #[arg(long)]
        json: bool,

        /// Skip named step(s). Repeatable: --skip fmt --skip test.
        /// Valid names: fmt, clippy, test, flutter, gitleaks.
        #[arg(long, value_name = "STEP")]
        skip: Vec<String>,

        /// Treat any step failure as a hard error (reserved; currently a no-op
        /// since all failures already return exit 2).
        #[arg(long)]
        strict: bool,

        /// Workspace root to run steps from.
        /// Defaults to the current working directory.
        #[arg(long, value_name = "DIR")]
        workspace: Option<std::path::PathBuf>,
    },
}

/// Subcomandos de `garra chatgpt` (Sign in with ChatGPT, provider `openai-codex`).
#[derive(Subcommand)]
enum ChatGptCommands {
    /// Entra com o ChatGPT no navegador (fluxo oficial da OpenAI) e guarda a
    /// conta neste computador.
    Login {
        /// Registrar outra conta ou workspace em vez de reautorizar a atual.
        #[arg(long)]
        nova_conta: bool,
        /// Porta do callback em 127.0.0.1 (padrao: 1455, ou uma livre).
        #[arg(long)]
        porta: Option<u16>,
        /// So imprimir o endereco, sem abrir o navegador.
        #[arg(long)]
        sem_navegador: bool,
        /// Depois do login, gravar `llm.chatgpt` (gpt-6.1-sol, reasoning
        /// high) no config.yml e torna-la o provider padrao.
        #[arg(long)]
        padrao: bool,
    },
    /// Sai da conta em uso: revoga a sessao e apaga os tokens locais.
    Logout,
    /// Conta em uso, outras contas e a entrada do config.yml (sem segredos).
    Status {
        /// Saida em JSON.
        #[arg(long)]
        json: bool,
    },
    /// Modelos do catalogo da conta em uso.
    Modelos,
    /// Troca a conta em uso (client id ou e-mail de uma conta ja registrada).
    Usar {
        /// Client id (`oaiapp_...`) ou e-mail.
        conta: String,
    },
    /// Grava modelo e reasoning effort da entrada openai-codex no config.yml.
    Configurar {
        /// Modelo (ex.: gpt-6.1-sol).
        #[arg(long)]
        modelo: Option<String>,
        /// reasoning.effort: minimal, low, medium, high, xhigh ou max (o que o
        /// modelo aceita; `garra chatgpt modelos` mostra os niveis de cada um).
        #[arg(long)]
        esforco: Option<String>,
        /// Velocidade: thinking (padrao), fast ou ultrafast.
        #[arg(long)]
        velocidade: Option<String>,
        /// Tornar a entrada o provider padrao do agente.
        #[arg(long)]
        padrao: bool,
    },
    /// Inferencia curta e real com a conta em uso (prova login, plano,
    /// modelo, esforco e streaming).
    Testar {
        /// Modelo (padrao: o do config.yml ou gpt-6.1-sol).
        #[arg(long)]
        modelo: Option<String>,
        /// reasoning.effort (padrao: o do config.yml ou high).
        #[arg(long)]
        esforco: Option<String>,
        /// Velocidade: thinking, fast ou ultrafast (padrao: o do config.yml).
        #[arg(long)]
        velocidade: Option<String>,
    },
}

/// Subcomandos de `garra whatsapp`.
#[derive(Subcommand)]
enum WhatsAppCommands {
    /// Vincula o WhatsApp pessoal lendo um QR code (precisa de Node 20+).
    ///
    /// Depois do QR pergunta quem pode falar com o GarraIA (#1345).
    /// `--allow`/`--owner` pre-respondem essa pergunta, mas o comando continua
    /// exigindo terminal: o QR se le daqui.
    Link {
        /// Numero autorizado, com + e codigo do pais (ex.: +55 11 99999-8888).
        #[arg(long, value_name = "NUMERO")]
        allow: Option<String>,
        /// Registra o numero como dono (so em `execution.profile = isolated-pod`).
        #[arg(long)]
        owner: bool,
        /// Modo-maquina (#1636): NAO exige terminal, nao le stdin, emite NDJSON
        /// no stdout (uma linha por evento, com a matriz do QR). Para o app
        /// desktop consumir como sidecar; ver `docs/whatsapp.md`.
        #[arg(long)]
        machine: bool,
    },
    /// Configura um WhatsApp Business pela Cloud API oficial da Meta.
    Cloud,
    /// Mostra se ha WhatsApp pessoal vinculado e onde a sessao esta.
    Status,
    /// Desvincula e apaga a sessao deste aparelho.
    Logout,
    /// Traz de volta a sessao arquivada por um re-vinculo que nao terminou.
    Restore,
    /// Autoteste da ponte (#1636): resolve o Node (GARRAIA_NODE_BIN > privado
    /// empacotado > PATH) e roda `bridge.mjs --self-test`, que importa todas as
    /// dependencias de execucao (Baileys, pino, sharp) sem abrir socket nem
    /// parear. Imprime a origem do Node, o caminho, a versao e o resultado.
    /// Para os smoke tests do app desktop em ambiente sem Node global.
    /// Exit codes: 0 ok, 69 falta Node ou autoteste falhou, 70 erro interno.
    #[command(name = "self-test")]
    SelfTest {
        /// Saida em JSON (uma linha), para script.
        #[arg(long)]
        json: bool,
    },
    /// Autoriza um numero a falar com o GarraIA pelo WhatsApp pessoal (#1345).
    ///
    /// Funciona sem terminal. Acrescenta a `channels.whatsapp_linked.allow`
    /// (ou `owners`, com `--owner`) sem mudar outro valor da config e sem
    /// ligar o canal; o arquivo e reescrito, entao comentarios nao ficam.
    /// Exit codes: 0 ok, 1 cancelado, 64 `--owner` fora de `isolated-pod` ou
    /// sem terminal e sem `--yes`, 65 numero invalido, 70 config ilegivel.
    /// Revogar e `garra whatsapp remove <numero>`.
    Allow {
        /// Numero com + e codigo do pais (ex.: +55 11 99999-8888), ou um
        /// LID `<id>@lid`.
        #[arg(value_name = "NUMERO")]
        numero: String,
        /// Registra como dono (so em `execution.profile = isolated-pod`).
        #[arg(long)]
        owner: bool,
        /// Confirma o `--owner` sem perguntar (obrigatorio fora de terminal).
        #[arg(long)]
        yes: bool,
    },
    /// Lista quem pode falar com o GarraIA por este WhatsApp (#1393).
    ///
    /// So le. Mostra o papel (`allow` ou `owners`) e os QUATRO ULTIMOS
    /// digitos de cada identidade — nunca o numero inteiro, que fica so no
    /// `config.yml` (0600). `--json` imprime o mesmo em JSON, para script.
    /// Exit codes: 0 ok, 70 config ilegivel.
    Users {
        /// Saida em JSON (`{enabled, authorized, owners, users[]}`).
        #[arg(long)]
        json: bool,
    },
    /// Politica de acesso v2 (ADR 0025): quem entra e ate onde cada um vai.
    ///
    /// Sem subcomando imprime a politica EFETIVA (admissao, default do
    /// desconhecido, grupos e cada principal com piso, nivel e o que pode de
    /// fato, pelo mesmo motor do turno). Identidades so por `...1234`;
    /// `--reveal` mostra os valores da config, localmente. Exit codes: 0 ok,
    /// 70 config ilegivel.
    Access {
        #[command(subcommand)]
        cmd: Option<AccessCommands>,
        /// Saida em JSON (so sem subcomando).
        #[arg(long)]
        json: bool,
        /// Mostra as identidades inteiras (valores da config), nao so `...1234`.
        #[arg(long)]
        reveal: bool,
    },
    /// Nivel de acesso de um numero: chat | read | full (#1398).
    ///
    /// O nivel e um TETO composto com o modo da sessao: so tira, nunca poe.
    /// `--dry-run` mostra o impacto sem gravar. Exit codes: 0 ok, 65 numero
    /// ou combinacao invalida (nivel no dono: use `unowner`), 70 config,
    /// 73 gravou mas o audit falhou.
    Level {
        #[arg(value_name = "NUMERO")]
        numero: String,
        #[arg(value_name = "NIVEL", value_parser = ["chat", "read", "full"])]
        nivel: String,
        /// So mostra o impacto; nao grava nem audita.
        #[arg(long)]
        dry_run: bool,
    },
    /// Preset de permissao de um numero: chat_only | read | developer |
    /// full_pod (#1434).
    ///
    /// Atalho nomeado para uma combinacao de nivel + write: `chat_only` =
    /// `chat`/`write off` (nenhuma ferramenta), `read` = `read`/`write off`
    /// (so leitura), `developer` e `full_pod` = `full`/`write on` — as duas
    /// gravam o MESMO teto (`full` nao tem restricao propria). O que de fato
    /// fica disponivel e o piso de modo (`whatsapp access default-mode`,
    /// `search` por padrao) composto com `execution.profile` (ADR 0024): em
    /// `standard` nao ha `bash` sem sandbox, mas escrita de arquivo, MCP,
    /// memoria e mensagem continuam fora do sandbox se o piso os liberar; em
    /// `isolated-pod` o piso do dono chega a `code`. O que vai para o
    /// `config.yml` continua sendo `level` + `write`: nao ha campo novo, e a
    /// escolha entre `developer`/`full_pod` nao fica registrada em lugar
    /// nenhum depois de gravada. Exit codes: 0 ok, 65 numero invalido ou
    /// preset no dono (use `unowner` antes), 70 config, 73 gravou mas o audit
    /// falhou. Nome fora desses quatro nao chega a nada disso: a lista e
    /// fechada na leitura da linha de comando, que recusa com exit 2 antes do
    /// motor de mutacao.
    Preset {
        #[arg(value_name = "NUMERO")]
        numero: String,
        #[arg(value_name = "PRESET", value_parser = PRESETS)]
        preset: String,
        /// So mostra o impacto; nao grava nem audita.
        #[arg(long)]
        dry_run: bool,
    },
    /// Escrita de arquivo (nativa e MCP) de um numero: on | off (#1397).
    ///
    /// Mexe SO em escrita de arquivo: nao liga `bash`, nao desliga sandbox,
    /// jail nem confirmacao. Exit codes como `level` (65 tambem para quem
    /// nao esta autorizado ou esta em `chat`).
    Write {
        #[arg(value_name = "NUMERO")]
        numero: String,
        #[arg(value_name = "ESTADO", value_parser = ["on", "off"])]
        estado: String,
        /// So mostra o impacto; nao grava nem audita.
        #[arg(long)]
        dry_run: bool,
    },
    /// Bloqueia um numero: vence `open`, `allow` e pareamento. Vale na
    /// mensagem seguinte, sem restart.
    Block {
        #[arg(value_name = "NUMERO")]
        numero: String,
        #[arg(long)]
        dry_run: bool,
    },
    /// Desbloqueia um numero (volta ao que a config diz dele).
    Unblock {
        #[arg(value_name = "NUMERO")]
        numero: String,
        #[arg(long)]
        dry_run: bool,
    },
    /// Remove um numero da lista de autorizados (#1394).
    ///
    /// O espelho do `allow`: tira de `channels.whatsapp_linked.allow` e de
    /// `owners`, sem mexer em outro valor e sem desligar o canal; o arquivo e
    /// reescrito, entao comentarios nao ficam. Remover um DONO exige
    /// confirmacao — `--yes` fora de terminal. Exit codes: 0 ok (inclusive
    /// quem nao estava na lista), 1 cancelado, 64 dono sem terminal e sem
    /// `--yes`, 65 numero invalido, 70 config ilegivel.
    Remove {
        /// Numero com + e codigo do pais (ex.: +55 11 99999-8888), ou um
        /// LID `<id>@lid`.
        #[arg(value_name = "NUMERO")]
        numero: String,
        /// Confirma a remocao de um dono sem perguntar (obrigatorio fora de
        /// terminal).
        #[arg(long, short = 'y')]
        yes: bool,
    },
    /// Promove um numero a DONO (#1395).
    ///
    /// Grava em `channels.whatsapp_linked.owners`, a mesma escrita do
    /// `allow --owner`. So vale com `execution.profile = isolated-pod`, e
    /// exige confirmacao — `--yes` fora de terminal. Quem ainda nao estava
    /// autorizado passa a estar (o portao admite a uniao das duas listas) e a
    /// tela avisa. Exit codes: 0 ok (inclusive quem ja era dono), 1
    /// cancelado, 64 fora de `isolated-pod` ou sem terminal e sem `--yes`,
    /// 65 numero invalido, 70 config ilegivel.
    Owner {
        /// Numero com + e codigo do pais (ex.: +55 11 99999-8888), ou um
        /// LID `<id>@lid`.
        #[arg(value_name = "NUMERO")]
        numero: String,
        /// Confirma a promocao sem perguntar (obrigatorio fora de terminal).
        #[arg(long, short = 'y')]
        yes: bool,
    },
    /// Tira o papel de DONO sem tirar o acesso (#1395).
    ///
    /// Sai de `owners` e, se preciso, a entrada passa para `allow` na mesma
    /// escrita: rebaixar nunca revoga o acesso — quem revoga e o `remove`.
    /// Funciona em qualquer perfil, porque um dono esquecido em `standard` e
    /// justamente o privilegio latente que se quer limpar. Rebaixar o ULTIMO
    /// dono exige confirmacao — `--yes` fora de terminal. Exit codes: 0 ok
    /// (inclusive quem nao era dono), 1 cancelado, 64 ultimo dono sem
    /// terminal e sem `--yes`, 65 numero invalido, 70 config ilegivel.
    Unowner {
        /// Numero com + e codigo do pais (ex.: +55 11 99999-8888), ou um
        /// LID `<id>@lid`.
        #[arg(value_name = "NUMERO")]
        numero: String,
        /// Confirma o rebaixamento do ultimo dono sem perguntar (obrigatorio
        /// fora de terminal).
        #[arg(long, short = 'y')]
        yes: bool,
    },
}

/// `garraia whatsapp access <subcomando>` (ADR 0025).
#[derive(Subcommand)]
enum AccessCommands {
    /// Admite QUALQUER numero, com o default do desconhecido (pede confirmacao).
    Open {
        #[arg(long, short = 'y')]
        yes: bool,
        /// So mostra o impacto; nao grava nem audita.
        #[arg(long)]
        dry_run: bool,
    },
    /// So quem esta declarado ou pareou por codigo (o default).
    Restricted {
        #[arg(long)]
        dry_run: bool,
    },
    /// O que um desconhecido recebe em `open`: chat | read (nunca full).
    ///
    /// Ou, no lugar do nivel, `--preset <nome>` (#1434): `chat_only` e `read`
    /// valem aqui; `developer` e `full_pod` sao `full` e o motor os recusa
    /// (exit 65) — desconhecido nunca recebe `full` (#1390).
    #[command(group(clap::ArgGroup::new("alcance_do_default").required(true).multiple(false)))]
    Default {
        #[arg(value_name = "NIVEL", value_parser = ["chat", "read"], group = "alcance_do_default")]
        nivel: Option<String>,
        /// Libera escrita de arquivo (so com `read`).
        #[arg(long, conflicts_with = "preset")]
        write: bool,
        /// Preset nomeado no lugar do nivel: ja traz o `write` canonico.
        #[arg(long, value_name = "PRESET", value_parser = PRESETS, group = "alcance_do_default")]
        preset: Option<String>,
        #[arg(long)]
        dry_run: bool,
    },
    /// Grupos: on | off | default <nivel>.
    Groups {
        #[command(subcommand)]
        cmd: GroupsCommands,
    },
    /// A conversa "Voce" vira turno? on | off (#1822).
    ///
    /// Sem a chave, vale o comportamento de sempre: a conversa "Voce" vira
    /// turno quando o portao admite o proprio numero. `off` e para quem a usa
    /// como bloco de notas (as notas nao vao ao modelo); `on` declara o
    /// opt-in (o portao continua valendo). O assistente de primeiro uso grava
    /// `on` no modo "meu proprio numero" e `off` no restante — instalacoes
    /// novas nascem com a escolha explicita (D16 = opcao 1).
    SelfChat {
        #[command(subcommand)]
        cmd: SelfChatCommands,
    },
    /// Politica de um grupo pelo JID (`<digitos>@g.us`).
    ///
    /// Ou, no lugar do nivel, `--preset <nome>` (#1434): os quatro valem, como
    /// em qualquer alvo que aceita `full`.
    #[command(group(clap::ArgGroup::new("alcance_do_grupo").required(true).multiple(false)))]
    Group {
        #[arg(value_name = "JID")]
        jid: String,
        #[arg(value_name = "NIVEL", value_parser = ["chat", "read", "full"], group = "alcance_do_grupo")]
        nivel: Option<String>,
        #[arg(long, conflicts_with = "preset")]
        write: bool,
        /// Preset nomeado no lugar do nivel: ja traz o `write` canonico.
        #[arg(long, value_name = "PRESET", value_parser = PRESETS, group = "alcance_do_grupo")]
        preset: Option<String>,
        #[arg(long)]
        dry_run: bool,
    },
    /// Volta a politica ao seguro; donos e bloqueios ficam (pede confirmacao).
    Reset {
        #[arg(long, short = 'y')]
        yes: bool,
        #[arg(long)]
        dry_run: bool,
    },
    /// Trilha local de mudancas na politica, mais recente primeiro.
    Audit {
        #[arg(long)]
        json: bool,
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
    /// Exporta a politica (sem segredo) no formato versionado; stdout ou `--out`.
    Export {
        /// Grava num arquivo em vez do stdout.
        #[arg(long, value_name = "ARQUIVO")]
        out: Option<String>,
        /// Mascara as identidades (`…1234`); o export fica nao-importavel.
        #[arg(long)]
        redact_pii: bool,
    },
    /// Importa um export, substituindo a politica; alargar exige confirmacao.
    Import {
        /// O arquivo exportado (`garraia.access-policy`).
        #[arg(value_name = "ARQUIVO")]
        arquivo: String,
        /// Autoriza um import que ALARGA o acesso de algum principal.
        #[arg(long)]
        confirm_widening: bool,
        /// So mostra o impacto; nao grava nem audita.
        #[arg(long)]
        dry_run: bool,
    },
}

/// `garraia whatsapp access groups <subcomando>`.
#[derive(Subcommand)]
enum GroupsCommands {
    /// Responder em grupos.
    On {
        #[arg(long)]
        dry_run: bool,
    },
    /// Nao responder em grupos.
    Off {
        #[arg(long)]
        dry_run: bool,
    },
    /// O nivel de um grupo sem politica propria.
    ///
    /// Ou, no lugar do nivel, `--preset <nome>` (#1434): os quatro valem, como
    /// em qualquer alvo que aceita `full`.
    #[command(group(clap::ArgGroup::new("alcance_do_default_de_grupo").required(true).multiple(false)))]
    Default {
        #[arg(value_name = "NIVEL", value_parser = ["chat", "read", "full"], group = "alcance_do_default_de_grupo")]
        nivel: Option<String>,
        #[arg(long, conflicts_with = "preset")]
        write: bool,
        /// Preset nomeado no lugar do nivel: ja traz o `write` canonico.
        #[arg(long, value_name = "PRESET", value_parser = PRESETS, group = "alcance_do_default_de_grupo")]
        preset: Option<String>,
        #[arg(long)]
        dry_run: bool,
    },
}

/// `garraia whatsapp access self-chat <subcomando>` (#1822, item 3).
#[derive(Subcommand)]
enum SelfChatCommands {
    /// A conversa "Voce" vira turno (opt-in declarado).
    On {
        #[arg(long)]
        dry_run: bool,
    },
    /// A conversa "Voce" nao vira turno (o bloco de notas fica so notas).
    Off {
        #[arg(long)]
        dry_run: bool,
    },
}

/// `chat|read|full` da linha de comando — o `value_parser` ja garantiu o
/// valor; o fallback e fail-closed por principio.
fn nivel_de(nome: &str) -> garraia_agents::modes::Nivel {
    garraia_agents::modes::Nivel::parse(nome).unwrap_or(garraia_agents::modes::Nivel::Chat)
}

/// #1434: os nomes de preset que a CLI aceita, em um so lugar — o
/// `value_parser` fecha a lista antes de qualquer motor (nome desconhecido e
/// recusado pelo proprio clap, exit 2).
const PRESETS: [&str; 4] = ["chat_only", "read", "developer", "full_pod"];

/// #1434: o `value_parser` do clap ja fecha a lista; o fallback existe para
/// nao haver caminho de producao que entregue um preset adivinhado — e o
/// fallback e o mais estreito de todos, como `nivel_de` cai em `chat`.
fn preset_de(nome: &str) -> garraia_gateway::bootstrap::whatsapp_linked_politica::presets::Preset {
    use garraia_gateway::bootstrap::whatsapp_linked_politica::presets::Preset;
    Preset::parse(nome).unwrap_or(Preset::ChatOnly)
}

#[derive(Subcommand)]
enum AdminCommands {
    /// Recupera a senha do painel admin com um codigo de uso unico gerado
    /// no host (#1122). Nada de e-mail: o codigo sai num arquivo 0600 que
    /// so quem tem shell na maquina le.
    Recovery {
        #[command(subcommand)]
        action: RecoveryCommands,
    },
}

#[derive(Subcommand)]
enum RecoveryCommands {
    /// Gera o codigo e mostra ele (quando o gateway roda neste host)
    Start {
        /// Usuario do painel admin
        #[arg(long)]
        username: String,
    },

    /// Troca a senha consumindo o codigo — uma unica vez
    Complete {
        /// Usuario do painel admin
        #[arg(long)]
        username: String,

        /// Codigo de uso unico gerado por `start`
        #[arg(long)]
        code: String,

        /// Nova senha (>=8 caracteres). Se ausente, pergunta sem eco.
        /// Atenção: passar na linha de comando expõe a senha em `ps`.
        #[arg(long)]
        new_password: Option<String>,
    },
}

/// `garraia doctor <area>`: a same-vocabulary report for one path.
#[derive(Subcommand)]
enum DoctorArea {
    /// The personal-WhatsApp path end to end: link, session key, gateway,
    /// access, execution profile, workspace, MCP visibility, provider (#1419)
    Whatsapp,
    /// MCP server liveness (#1595): spawn each configured stdio server through
    /// the gateway's own boot path, count the tools the handshake returns,
    /// and exit nonzero when a server doesn't come up — CI/script-usable.
    Mcp,
}

#[derive(Subcommand)]
enum RunsCommands {
    /// List the most recent agent runs, newest first.
    ///
    /// An empty ledger is not an error: exit 0 with a friendly line (or `[]`
    /// under `--json`).
    List {
        /// Only runs in this status: `running`, `done`, `error`,
        /// `cancelled` or `interrupted`. An unknown value is a usage error,
        /// never a silently empty list.
        #[arg(long)]
        status: Option<String>,

        /// Cap on how many runs to show.
        #[arg(long, default_value_t = runs_cmd::LIMITE_PADRAO)]
        limit: u32,

        /// Emit a stable JSON array instead of the human-friendly listing.
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum TasksCommands {
    /// List scheduled tasks that can still run, soonest first.
    List {
        /// Include finished and failed tasks too.
        #[arg(long)]
        all: bool,

        /// Emit a stable JSON array instead of the human-friendly listing.
        #[arg(long)]
        json: bool,
    },

    /// Grant a scheduled task operator access for its future runs.
    ///
    /// Without `--yes` it only shows the task — channel, schedule and the
    /// exact text the agent will receive — and changes nothing. The channel's
    /// current access policy still applies on top.
    Authorize {
        /// The task id, exactly as `tasks list` prints it.
        id: String,

        /// Actually record the authorization.
        #[arg(long)]
        yes: bool,
    },

    /// Remove a task's recorded authority; it runs by its session's channel
    /// again (read-only on a remote session).
    Revoke {
        /// The task id, exactly as `tasks list` prints it.
        id: String,
    },
}

#[derive(Subcommand)]
enum MemoryCommands {
    /// Counts plus the vector-index integrity report (#960).
    Stats {
        /// Emit machine-readable JSON instead of the human-friendly report.
        #[arg(long)]
        json: bool,
    },

    /// List the most recent entries, newest first.
    List {
        #[arg(long, default_value_t = 20)]
        limit: usize,

        /// Only entries stored without a vector — the `reindex` queue.
        #[arg(long)]
        no_embedding: bool,

        #[arg(long)]
        json: bool,
    },

    /// Add an entry to the memory (#958).
    //
    // O `garraia memory` sabia inspecionar e podar, mas nao semear: a unica
    // forma de por algo na memoria era conversar com o agente, o que exige um
    // provider de LLM. E o que torna possivel medir a qualidade do recall de
    // forma reproduzivel.
    Add {
        /// O texto a lembrar.
        content: String,

        /// A sessao a que a entrada pertence.
        #[arg(long, default_value = "cli-seed")]
        session: String,

        /// Dono da entrada, quando houver.
        #[arg(long)]
        user: Option<String>,

        /// Grava sem vetor, deixando o embedding para o `reindex`.
        #[arg(long)]
        no_embed: bool,

        #[arg(long)]
        json: bool,
    },

    /// Search the memory through the same recall the agent uses.
    ///
    /// Semantic when an embedding provider is configured; textual otherwise.
    /// The output says which of the two ran.
    Search {
        query: String,

        #[arg(long, default_value_t = 10)]
        limit: usize,

        #[arg(long)]
        json: bool,
    },

    /// Re-embed the entries stored without a vector (#953).
    Reindex {
        /// Cap on how many entries to process. Omit to drain the queue.
        #[arg(long)]
        limit: Option<usize>,

        #[arg(long, default_value_t = garraia_agents::DEFAULT_REINDEX_BATCH_SIZE)]
        batch_size: usize,

        /// Report what would be done without calling the provider or writing.
        #[arg(long)]
        dry_run: bool,

        #[arg(long)]
        json: bool,
    },

    /// Snapshot the memory database, consistently, with retention (#955).
    ///
    /// Uses SQLite's `VACUUM INTO`, not `cp`: the database runs in WAL mode,
    /// so a file copy misses transactions still in the `-wal` and produces a
    /// backup that looks fine and is incomplete.
    Backup {
        /// Where to write. Defaults to `<data_dir>/backups`.
        #[arg(long, value_name = "DIR")]
        dir: Option<std::path::PathBuf>,

        /// Delete our own older backups after writing the new one.
        /// Omit to keep every backup forever.
        #[arg(long, value_name = "DAYS")]
        keep_days: Option<i64>,

        #[arg(long)]
        json: bool,
    },

    /// Pin an entry so retention never deletes it (#959).
    Pin {
        id: String,

        /// Release the pin instead, putting the entry back under the policy.
        #[arg(long)]
        unpin: bool,
    },

    /// Set or clear an entry's expiry (#959).
    ///
    /// An expired entry leaves recall immediately and is deleted by the next
    /// compaction — invisible first, gone later, so the change is reversible
    /// until compaction runs.
    Ttl {
        id: String,

        /// Days from now. Negative expires it in the past (hides it now),
        /// which is why the argument accepts a leading `-`.
        #[arg(allow_negative_numbers = true)]
        days: Option<i64>,

        /// Remove the expiry instead.
        #[arg(long)]
        clear: bool,
    },

    /// Delete one entry by id, along with its vector.
    Delete {
        id: String,

        /// Skip the confirmation prompt (required when stdin is not a TTY).
        #[arg(long, short = 'y')]
        yes: bool,
    },

    /// Delete every entry older than N days, along with their vectors.
    Compact {
        #[arg(long, default_value_t = 90)]
        older_than_days: i64,

        /// Skip the confirmation prompt (required when stdin is not a TTY).
        #[arg(long, short = 'y')]
        yes: bool,
    },
}

#[derive(Subcommand)]
enum SkillsCommands {
    /// Mine the session logs for repeated command patterns and write candidates.
    ///
    /// A pattern needs at least `--threshold` distinct sessions containing the
    /// same normalized command pair. Candidates land in `_candidates/` as
    /// `mined-*.md` and are never rewritten once they exist (idempotent).
    ///
    /// Exit codes (sysexits):
    ///   0  — ok (including "no repeated pattern found")
    ///   2  — invalid argument (e.g. `--threshold 0`)
    ///   66 — EX_NOINPUT, the sessions directory is missing or has no `*.json`
    Mine {
        /// Directory holding the `*.json` session logs.
        /// Defaults to `$HOME/.garra/sessions`.
        #[arg(long, value_name = "PATH")]
        sessions_dir: Option<PathBuf>,

        /// Minimum number of distinct sessions that must contain a pattern.
        #[arg(long, default_value_t = 2)]
        threshold: usize,

        /// Emit machine-readable JSON instead of the human-friendly report.
        #[arg(long)]
        json: bool,
    },

    /// List the mined candidates still waiting for promotion.
    Candidates {
        #[arg(long)]
        json: bool,
    },

    /// List the installed skills (global and project scopes).
    List {
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum ConfigCommands {
    /// Load the effective configuration and report precedence + validation findings.
    ///
    /// Exit codes (sysexits):
    ///   0  — ok (no errors; warnings allowed unless --strict)
    ///   2  — validation errors found (or warnings under --strict)
    ///   65 — EX_DATAERR, config file exists but does not parse
    Check {
        /// Emit machine-readable JSON instead of the human-friendly report.
        #[arg(long)]
        json: bool,

        /// Treat warnings as errors (useful for CI).
        #[arg(long)]
        strict: bool,
    },

    /// Point GarraIA at a model non-interactively, writing `config.yml`.
    ///
    /// The headless counterpart to the `garraia init` wizard: it writes one
    /// `llm:` entry and makes it `agent.default_provider`, without prompting.
    /// Intended for unattended installs and for third-party launchers
    /// (`ollama launch garraia --model <tag>`), which configure an agent by
    /// writing its config file before starting it.
    ///
    /// Existing entries under other keys are left untouched; re-running with
    /// a different `--model` updates the same entry in place.
    SetModel {
        /// Model tag, e.g. `qwen3.8:latest` or `openrouter/auto`.
        #[arg(long, short = 'm')]
        model: String,

        /// Key in the `llm:` map that this entry gets. Defaults to
        /// `ollama-launch`, the launcher-owned key — kept separate from a
        /// hand-written `ollama` entry so the two never fight.
        #[arg(long, default_value = "ollama-launch")]
        provider_key: String,

        /// Provider type. Defaults to `openai`, because Ollama's
        /// OpenAI-compatible `/v1` endpoint is what local launchers target.
        #[arg(long, default_value = "openai")]
        provider: String,

        /// Endpoint. Defaults to Ollama's OpenAI-compatible surface.
        #[arg(long, default_value = "http://127.0.0.1:11434/v1")]
        base_url: String,
    },

    /// Configure the primary provider **and** its backup in one write.
    ///
    /// The headless counterpart to picking a provider pair in the wizard, and
    /// what AgentDeck calls when it applies one routing across every agent.
    /// Writes both `llm:` entries, points `agent.default_provider` at the
    /// primary and puts the backup at the head of `agent.fallback_providers`,
    /// which the runtime already honours with a circuit breaker.
    ///
    /// The API key is read from **stdin** (`--api-key-stdin`), never from a
    /// flag: argv is readable by any local process.
    SetRouting {
        /// Primary provider type, e.g. `openrouter`.
        #[arg(long)]
        primary_provider: String,

        /// Primary model, e.g. `z-ai/glm-5.3-flash`.
        #[arg(long)]
        primary_model: String,

        /// Override the primary endpoint. Defaults per provider type.
        #[arg(long)]
        primary_base_url: Option<String>,

        /// Backup provider type, e.g. `ollama`. Requires `--backup-model`.
        #[arg(long)]
        backup_provider: Option<String>,

        /// Backup model, e.g. `qwen3.5:2b`. Requires `--backup-provider`.
        #[arg(long)]
        backup_model: Option<String>,

        /// Override the backup endpoint. Defaults per provider type.
        #[arg(long)]
        backup_base_url: Option<String>,

        /// Read the primary provider's API key from the first line of stdin.
        #[arg(long)]
        api_key_stdin: bool,

        /// Report what would change without writing anything.
        #[arg(long)]
        dry_run: bool,
    },
}

#[derive(Subcommand)]
enum AgentsCommands {
    /// Detect, install/update and configure the LLM for every managed agent.
    Setup {
        /// Flags forwarded to `agentdeck agents setup` (e.g. --dry-run,
        /// --provider, --model, --backup-provider, --backup-model, --per-agent).
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,

        /// Install AgentDeck without asking when it is missing.
        #[arg(long, short = 'y')]
        yes: bool,
    },

    /// Show what is installed and where each agent currently points.
    Status,

    /// Wire the agents so they can call each other.
    Link {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,

        #[arg(long, short = 'y')]
        yes: bool,
    },

    /// Restore agent configs captured before a routing apply.
    Rollback {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,

        #[arg(long, short = 'y')]
        yes: bool,
    },

    /// Open the AgentDeck control panel in a browser.
    Web {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,

        #[arg(long, short = 'y')]
        yes: bool,
    },
}

#[derive(Subcommand)]
enum GlobCommands {
    /// Test a glob pattern against literal paths, a directory tree, or stdin
    ///
    /// Examples:
    ///   garraia glob test "**/*.rs" --dir ./crates
    ///   garraia glob test "!(*.log)" --mode bash --greedy --dir .
    ///   echo "main.rs\nCargo.toml" | garraia glob test "*.rs"
    ///   garraia glob test "*.rs" --debug-regex --json
    Test {
        /// The glob pattern to test (e.g. "**/*.rs", "!(*.log)", "@(src|lib)/**")
        pattern: String,

        /// Literal path strings to test. If omitted and --dir is not set, reads from stdin.
        paths: Vec<String>,

        /// Scan a directory tree instead of literal paths
        #[arg(long, short = 'C', value_name = "DIR")]
        dir: Option<PathBuf>,

        /// Glob mode: picomatch (default) or bash
        #[arg(long, default_value = "picomatch", value_parser = ["picomatch", "bash"])]
        mode: String,

        /// Match dotfiles (hidden components) with * and ?
        #[arg(long)]
        dot: bool,

        /// Bash mode: allow !(pat) to match across path separators (greedy)
        #[arg(long)]
        greedy: bool,

        /// Case-insensitive matching
        #[arg(long)]
        ignore_case: bool,

        /// Disable .gitignore loading during directory scan
        #[arg(long)]
        no_gitignore: bool,

        /// Disable .garraignore loading during directory scan
        #[arg(long)]
        no_garraignore: bool,

        /// Show only matched paths (suppress unmatched lines)
        #[arg(long, short = 'q')]
        only_matched: bool,

        /// Print the compiled regex for debugging the pattern compiler
        #[arg(long)]
        debug_regex: bool,

        /// Output matched results as a JSON array
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum ChannelCommands {
    /// List configured channels
    List,
    /// Show channel status
    Status { name: String },
}

#[cfg(feature = "plugins")]
#[derive(Subcommand)]
enum PluginCommands {
    /// List installed plugins
    List,
    /// Install a plugin
    Install { path: String },
    /// Remove a plugin
    Remove { name: String },
    /// Watch plugin directory and hot-reload on change
    Watch,
}

#[derive(Subcommand)]
enum SkillCommands {
    /// List installed skills
    List,
    /// Install a skill from a URL
    Install { url: String },
    /// Remove a skill by name
    Remove { name: String },
}

#[derive(Subcommand)]
enum McpCommands {
    /// List configured MCP servers, with each one's effective timeout
    List,
    /// Connect to an MCP server and list its tools. Every call to the server
    /// is capped by its `timeout:` or, without one, `timeouts.mcp.default_secs`
    /// (the same window the gateway uses at boot).
    Inspect { name: String },
    /// List resources from a connected MCP server
    Resources { name: String },
    /// List prompts from a connected MCP server
    Prompts { name: String },
}

#[derive(Subcommand)]
enum MigrateCommands {
    /// Import data from OpenClaw
    Openclaw {
        /// Preview changes without importing
        #[arg(long)]
        dry_run: bool,

        /// Path to OpenClaw config directory (default: ~/.config/openclaw/)
        #[arg(long)]
        source: Option<String>,
    },

    /// Migrate workspace data from SQLite (single-user) to Postgres
    /// (multi-tenant). Plan 0039 — Stages 1–2 (users + identities with
    /// PHC reassembly + atomic audit). Plan 0040 — Stage 3 (groups +
    /// group_members with first migrated user as owner).
    Workspace {
        /// Path to the legacy SQLite file (read-only).
        #[arg(long)]
        from_sqlite: PathBuf,

        /// Postgres DSN — user must have BYPASSRLS or SUPERUSER.
        #[arg(long)]
        to_postgres: String,

        /// Preview the migration without committing the transaction.
        #[arg(long)]
        dry_run: bool,

        /// Required when the target Postgres `users` table already has
        /// rows — evidence that the operator has a backup of the SQLite
        /// source (ADR 0003 §Migration Step 1, plan 0034 §6.6).
        #[arg(long)]
        confirm_backup: bool,

        /// Plan 0040 §5 — name of the bucket group created (or reused)
        /// for the migrated users. Defaults to the legacy personal
        /// workspace label. Empty strings are rejected (security audit
        /// SEC-L).
        #[arg(
            long,
            default_value = "Legacy Personal Workspace",
            value_parser = clap::builder::NonEmptyStringValueParser::new()
        )]
        target_group_name: String,

        /// Plan 0040 §5 — `groups.type` for the bucket. Must be one of
        /// `'family'`, `'team'`, or `'personal'`. Default `'personal'`
        /// matches the comment on migration 001 `groups.type` reserving
        /// that value for this very tool.
        #[arg(long, default_value = "personal")]
        target_group_type: String,
    },
}

#[cfg(any(feature = "plugins", test))]
fn validate_plugin_path(path_str: &str) -> Result<PathBuf> {
    if path_str.trim().is_empty() {
        anyhow::bail!("Path cannot be empty");
    }
    let path = PathBuf::from(path_str);
    // On Windows, we might want to ensure it's absolute or canonicalized,
    // but usually PathBuf handles relative paths fine.
    // We just return it as is, wrapped in Result for consistency and future checks.
    Ok(path)
}

pub(crate) fn garraia_dir() -> PathBuf {
    garraia_config::ConfigLoader::default_config_dir()
}

pub(crate) fn pid_file_path() -> PathBuf {
    garraia_dir().join("garraia.pid")
}

#[cfg(unix)]
fn log_file_path() -> PathBuf {
    garraia_dir().join("garraia.log")
}

/// Abre o `garraia.log` que o daemon herda como stdout/stderr.
///
/// Em append, nunca `File::create`. O create fazia duas coisas erradas de uma
/// vez. Truncava: cada `start -d` apagava o log da execucao anterior, justo o
/// que se quer ler ao reiniciar depois de uma queda. E abria o descritor SEM
/// `O_APPEND`: esse descritor vira stdout E stderr do daemon pelo `dup2`, e
/// tudo que escreve cru nele (um `eprintln!`, a mensagem de um panic, um
/// filho que herde o stderr) escrevia no offset proprio do descritor, que
/// comeca em 0 — por cima das linhas que o `tracing` ja tinha posto la pelo
/// `rolling::never`, que abre em append. Era a cabeca rasgada do smoke de
/// instalacao limpa da v0.4.4 ("Secure MCP Filesystem Server running on
/// stdio" seguido de meia linha de tracing).
///
/// Com `O_APPEND` nos dois escritores, cada `write(2)` vai para o fim do
/// arquivo, atomicamente, e as execucoes anteriores ficam. O arquivo cresce
/// sem rotacao — como ja crescia no `start` em foreground, que sempre abriu o
/// mesmo arquivo em append.
#[cfg(unix)]
fn abrir_log_do_daemon(path: &std::path::Path) -> std::io::Result<std::fs::File> {
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
}

/// Read the PID from the PID file.
pub(crate) fn read_pid() -> Option<u32> {
    let path = pid_file_path();
    std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| s.trim().parse().ok())
}

/// Check if a process with the given PID is running.
#[cfg(unix)]
pub(crate) fn is_process_running(pid: u32) -> bool {
    // Signal 0 checks existence without sending a signal
    let existe = unsafe { libc::kill(pid as libc::pid_t, 0) == 0 };
    existe && !e_zumbi(pid)
}

/// #1426: `kill(pid, 0)` devolve 0 para um zumbi — o processo ja saiu, so
/// falta o pai colher a saida. Um daemon cujo pai nao colhe filhos (um
/// container cujo PID 1 e `sleep`, um `docker exec` sem `--init`) encerra
/// limpo no SIGTERM e mesmo assim o `stop` esperava os 5 s, mandava SIGKILL e
/// anunciava "survived SIGTERM and SIGKILL" de um processo morto. Um zumbi
/// nao esta rodando. So o Linux tem `/proc/<pid>/stat`; fora dele fica o
/// `kill`, que e o que sempre foi.
#[cfg(target_os = "linux")]
fn e_zumbi(pid: u32) -> bool {
    // Formato: `pid (comm) estado ...` — `comm` pode ter espaco e parentese,
    // por isso o estado e o que vem depois do ULTIMO `)`.
    std::fs::read_to_string(format!("/proc/{pid}/stat"))
        .ok()
        .and_then(|stat| {
            stat.rsplit(')')
                .next()
                .map(|depois| depois.trim_start().starts_with('Z'))
        })
        .unwrap_or(false)
}

#[cfg(all(unix, not(target_os = "linux")))]
fn e_zumbi(_pid: u32) -> bool {
    false
}

#[cfg(windows)]
pub(crate) fn is_process_running(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, FALSE, STILL_ACTIVE};
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid);
        if handle.is_null() {
            return false;
        }

        let mut exit_code = 0;
        let result = GetExitCodeProcess(handle, &mut exit_code);
        CloseHandle(handle);

        if result == 0 {
            return false;
        }

        exit_code == STILL_ACTIVE as u32
    }
}

#[cfg(not(any(unix, windows)))]
pub(crate) fn is_process_running(_pid: u32) -> bool {
    false
}

/// Find the PID of a process listening on the given port.
/// `-sTCP:LISTEN` restricts the match to the actual listener — a plain
/// `lsof -ti :PORT` also returns connected clients (browser, curl), and the
/// stop fallback would SIGTERM whichever came first.
#[cfg(unix)]
fn find_pid_on_port(port: u16) -> Option<u32> {
    let output = std::process::Command::new("lsof")
        .args([&format!("-tiTCP:{port}"), "-sTCP:LISTEN"])
        .output()
        .ok()?;
    let own_pid = std::process::id();
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.trim().parse::<u32>().ok())
        .find(|&pid| pid != own_pid)
}

/// Find all PIDs listening on the given port (excluding our own).
#[cfg(unix)]
fn find_pids_on_port(port: u16) -> Vec<u32> {
    let Ok(output) = std::process::Command::new("lsof")
        .args([&format!("-tiTCP:{port}"), "-sTCP:LISTEN"])
        .output()
    else {
        return vec![];
    };
    let own_pid = std::process::id();
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.trim().parse::<u32>().ok())
        .filter(|&pid| pid != own_pid)
        .collect()
}

/// Find the PID of a process listening on the given port (Windows: uses netstat).
#[cfg(windows)]
fn find_pid_on_port(port: u16) -> Option<u32> {
    let output = std::process::Command::new("netstat")
        .args(["-ano"])
        .output()
        .ok()?;
    let own_pid = std::process::id();
    let needle = format!(":{port}");
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter(|line| line.contains(&needle) && line.contains("LISTENING"))
        .filter_map(|line| line.split_whitespace().last()?.parse::<u32>().ok())
        .find(|&pid| pid != own_pid)
}

/// Find all PIDs listening on the given port (Windows: uses netstat).
#[cfg(windows)]
fn find_pids_on_port(port: u16) -> Vec<u32> {
    let Ok(output) = std::process::Command::new("netstat")
        .args(["-ano"])
        .output()
    else {
        return vec![];
    };
    let own_pid = std::process::id();
    let needle = format!(":{port}");
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter(|line| line.contains(&needle) && line.contains("LISTENING"))
        .filter_map(|line| line.split_whitespace().last()?.parse::<u32>().ok())
        .filter(|&pid| pid != own_pid)
        .collect()
}

#[cfg(not(any(unix, windows)))]
fn find_pid_on_port(_port: u16) -> Option<u32> {
    None
}

/// RAII guard for the PID file. Writes the current PID on creation and
/// removes the file on Drop — which the gateway's graceful-shutdown path
/// reaches on Ctrl+C/SIGTERM too. A SIGKILL leaves a stale file behind;
/// `status` already detects and cleans that case.
///
/// The daemon path (`start -d`) manages its own PID file in `start_daemon`
/// and never constructs this guard.
struct PidFileGuard {
    path: PathBuf,
}

impl PidFileGuard {
    /// Best-effort: a write failure is reported but never blocks the gateway.
    fn write() -> Option<Self> {
        let path = pid_file_path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        match std::fs::write(&path, std::process::id().to_string()) {
            Ok(()) => Some(Self { path }),
            Err(e) => {
                tracing::warn!("could not write PID file {}: {e}", path.display());
                None
            }
        }
    }
}

impl Drop for PidFileGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

#[cfg(all(test, target_os = "linux"))]
mod stop_tests;

/// Start-time do processo (campo 22 de `/proc/<pid>/stat`, em ticks desde o
/// boot) — a identidade mais barata que o Linux oferece sem `pidfd` aberto.
///
/// Serve para uma coisa só: depois do grace, saber se o PID que vamos escalar
/// ainda é o MESMO processo que recebeu o SIGTERM. Um PID reciclado tem outro
/// start-time, e escalar nele mataria um processo alheio (#1913).
#[cfg(target_os = "linux")]
fn identidade_do_processo(pid: u32) -> Option<u64> {
    start_time_do_stat(&std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?)
}

/// O parsing do start-time, separado da leitura do arquivo para ter teste com
/// literal: `comm` pode conter espaço e parêntese, então os campos só começam
/// depois do ÚLTIMO `)`. Depois de `comm`, o start-time (campo 22) é o 20º
/// token (campos 3..=22).
#[cfg(target_os = "linux")]
fn start_time_do_stat(stat: &str) -> Option<u64> {
    stat.rsplit(')')
        .next()?
        .split_whitespace()
        .nth(19)?
        .parse()
        .ok()
}

/// Sem procfs portátil não há start-time barato: a escalada mantém o
/// comportamento anterior (ver [`pode_escalar`]).
#[cfg(all(unix, not(target_os = "linux")))]
fn identidade_do_processo(_pid: u32) -> Option<u64> {
    None
}

/// Decide a escalada para `SIGKILL` comparando a identidade registrada antes
/// do `SIGTERM` com a de agora.
///
/// Só a divergência entre duas identidades conhecidas impede a escalada. Com
/// identidade indisponível em qualquer dos lados (`None` — procfs ilegível,
/// plataforma sem start-time), vale o comportamento anterior: escalar. Deixar
/// um processo vivo por falta de leitura seria pior que o risco de corrida.
#[cfg(unix)]
fn pode_escalar(esperada: Option<u64>, atual: Option<u64>) -> bool {
    match (esperada, atual) {
        (Some(esperada), Some(atual)) => esperada == atual,
        _ => true,
    }
}

/// Um alvo de [`kill_and_wait_many`]: o que precisa sobreviver entre o
/// `SIGTERM` e a escalada.
#[cfg(unix)]
struct AlvoDaParada {
    pid: u32,
    /// Grupo do líder, quando ele lidera um grupo que não é o nosso.
    grupo: Option<libc::pid_t>,
    /// Identidade lida ANTES do `SIGTERM` — a do processo que recebeu o sinal.
    identidade: Option<u64>,
}

#[cfg(unix)]
impl AlvoDaParada {
    /// O PID ainda é o processo que recebeu o `SIGTERM`? Falso também quando o
    /// número já foi reciclado: quem o ocupa agora não é o nosso alvo.
    fn ainda_e_o_mesmo(&self) -> bool {
        pode_escalar(self.identidade, identidade_do_processo(self.pid))
    }

    /// Ainda há trabalho pendente neste alvo? Um PID reciclado conta como
    /// encerrado — esperar por ele gastaria o grace e faria o `stop` relatar
    /// falha (citando um `SIGKILL` que não saiu) por causa de um processo alheio.
    fn pendente(&self) -> bool {
        is_process_running(self.pid) && self.ainda_e_o_mesmo()
    }
}

/// Envia `SIGTERM` (ao grupo, quando o alvo é líder) e registra a identidade.
#[cfg(unix)]
fn pedir_termino(pid: u32) -> AlvoDaParada {
    let target = pid as libc::pid_t;
    // SAFETY: getpgid/kill on a pid we were handed; failures are reported via
    // the return value and handled by the caller.
    let group = unsafe { libc::getpgid(target) };
    let own_group = unsafe { libc::getpgid(0) };
    let grupo = (group > 0 && group == target && group != own_group).then_some(group);
    let identidade = identidade_do_processo(pid);
    unsafe {
        match grupo {
            Some(grupo) => {
                libc::kill(-grupo, libc::SIGTERM);
            }
            None => {
                libc::kill(target, libc::SIGTERM);
            }
        }
    }
    AlvoDaParada {
        pid,
        grupo,
        identidade,
    }
}

/// Grace única da parada do gateway: HTTP/TLS drenando, MCP e canais cabem
/// nela com margem. Ver [`kill_and_wait`].
#[cfg(unix)]
const STOP_GRACE: std::time::Duration = std::time::Duration::from_secs(30);

/// Terminate the gateway and everything it spawned.
///
/// Signal the gateway's group when it leads one (never our own group).
/// MCP servers now own separate groups: their descendants are cleaned up by
/// the gateway, NOT by this group signal. Allow that cleanup to finish before
/// escalating: HTTP or TLS draining can take 10 s, MCP shutdown another 10 s
/// and the channel disconnect 5 s. The 30 s grace includes scheduling margin.
/// Forced termination can still leave descendants behind; containment is
/// tracked separately in #1913.
#[cfg(unix)]
fn kill_and_wait(pid: u32) -> bool {
    kill_and_wait_with_grace(pid, STOP_GRACE)
}

#[cfg(unix)]
fn kill_and_wait_with_grace(pid: u32, grace: std::time::Duration) -> bool {
    kill_and_wait_many(&[pid], grace)
        .first()
        .is_some_and(|(_, saiu)| *saiu)
}

/// Encerra vários alvos com UM orçamento, não um por alvo.
///
/// A parada por porta devolve o que o `lsof` listar, e cada `kill_and_wait`
/// separado gastava o grace inteiro por PID: N alvos custavam N × 30 s, cada
/// um esperando o anterior terminar. Aqui todos recebem `SIGTERM` primeiro e a
/// espera é coletiva; a escalada para `SIGKILL` também é coletiva, e nenhum
/// PID reciclado é atingido (ver [`pode_escalar`]).
///
/// Devolve `(pid, encerrado)` na ordem de `pids`. "Encerrado" inclui quem saiu
/// pelo `SIGKILL` e quem teve o número reciclado — nos dois casos não há mais
/// processo nosso naquele PID.
#[cfg(unix)]
fn kill_and_wait_many(pids: &[u32], grace: std::time::Duration) -> Vec<(u32, bool)> {
    let alvos: Vec<AlvoDaParada> = pids.iter().copied().map(pedir_termino).collect();

    let deadline = std::time::Instant::now() + grace;
    while alvos.iter().any(AlvoDaParada::pendente) {
        let restante = deadline.saturating_duration_since(std::time::Instant::now());
        if restante.is_zero() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(250).min(restante));
    }

    // Grace period spent: stop asking — for whoever is still the same process.
    for alvo in alvos.iter().filter(|alvo| alvo.pendente()) {
        println!(
            "Process {} did not exit after SIGTERM; sending SIGKILL...",
            alvo.pid
        );
        unsafe {
            match alvo.grupo {
                Some(grupo) => {
                    libc::kill(-grupo, libc::SIGKILL);
                }
                None => {
                    libc::kill(alvo.pid as libc::pid_t, libc::SIGKILL);
                }
            }
        }
    }

    let prazo_do_kill = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while alvos.iter().any(AlvoDaParada::pendente) && std::time::Instant::now() < prazo_do_kill {
        std::thread::sleep(std::time::Duration::from_millis(250));
    }

    alvos
        .iter()
        .map(|alvo| (alvo.pid, !alvo.pendente()))
        .collect()
}

/// Terminate a process by PID (Windows: uses taskkill).
#[cfg(windows)]
fn kill_and_wait(pid: u32) -> bool {
    let _ = std::process::Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/F"])
        .output();
    for _ in 0..20 {
        std::thread::sleep(std::time::Duration::from_millis(250));
        if !is_process_running(pid) {
            return true;
        }
    }
    false
}

/// Tokens that consume the next argv entry, for
/// [`cli_args::inject_default_subcommand`].
///
/// Derived from the clap tree rather than hand-written so it cannot drift:
/// the union of value-taking *global* args and the value-taking args of the
/// injected subcommand — exactly the flags that may legally precede it.
/// Subcomandos cujo stderr é canal de log, não console interativo (#933):
/// `start`/`restart` rodam o gateway em foreground com o journal do systemd
/// preso ao stderr, e o host MCP loga o stderr do `mcp-server`
/// (`docs/cli-mcp-server.md` §Stdio invariants). Eles seguem espelhando o
/// arquivo; só os comandos interativos/one-shot ganham o console limpo.
fn stderr_is_log_channel(command: &Commands) -> bool {
    matches!(
        command,
        Commands::Start { .. } | Commands::Restart { .. } | Commands::McpServer
    )
}

/// Subcomandos em que SIGPIPE volta ao padrao do Unix (L2 do smoke da
/// v0.4.4): os que so leem estado e imprimem, onde morrer no primeiro `write`
/// sem leitor nao deixa nada pela metade — `garra status | head -1` sai em
/// silencio, como `ls | head`, em vez do panico "failed printing to stdout".
///
/// O `match` e exaustivo de proposito, ate a folha: cada enum de subcomando
/// aninhado tem o proprio `match` sem curinga (nada de `matches!`, `_ =>` ou
/// `{ .. }` no lugar de um `action`), entao um subcomando novo, de primeiro
/// nivel ou aninhado, nao compila ate alguem decidir de que lado ele fica — e
/// o teste `sigpipe_decide_cada_subcomando_aninhado_pelo_nome` varre este
/// corpo para que ninguem troque isso por um curinga. Ficam de fora, com o
/// sinal ignorado do runtime do Rust:
/// - o que roda por tempo indeterminado e nao pode morrer porque um leitor
///   sumiu: `start`/`restart` (foreground e daemon), `mcp-server`, `chat`;
/// - o que muda estado (config, memoria, credenciais, instalacao) ou lanca e
///   conversa com outro processo: morrer no meio dele e deixar trabalho pela
///   metade, e ai o `EPIPE` como erro tratado e o comportamento certo.
///
/// Excecao documentada: `skills mine` muda estado, mas termina TODAS as
/// escritas antes da primeira linha de relatorio; a morte no `write` sem
/// leitor acontece com os candidatos ja gravados e inteiros (#1903).
///
/// So e chamada no Unix (Windows nao tem SIGPIPE); o teste roda em todos.
#[cfg_attr(not(unix), allow(dead_code))]
fn sigpipe_padrao_para(command: &Commands) -> bool {
    match command {
        Commands::About | Commands::Status | Commands::Logs { .. } | Commands::Doctor { .. } => {
            true
        }
        // `ask` e one-shot: uma pergunta, uma resposta em stdout, sem estado.
        Commands::Ask { .. } => true,
        // So as formas que imprimem; sem flag, `desktop` lanca o aplicativo.
        Commands::Desktop { status, no_launch } => *status || *no_launch,
        Commands::Runs { action } => match action {
            RunsCommands::List { .. } => true,
        },
        Commands::Tasks { action } => match action {
            TasksCommands::List { .. } => true,
            // Mudam estado: um `EPIPE` no meio tem de ser erro tratado.
            TasksCommands::Authorize { .. } | TasksCommands::Revoke { .. } => false,
        },
        Commands::Skills { action } => match action {
            // `mine` grava candidatos ANTES de imprimir qualquer coisa (o
            // minerador termina as escritas e so depois o relatorio sai), entao
            // morrer no primeiro write sem leitor nao deixa arquivo pela
            // metade — e `garra skills mine | head -1` deixa de ser panico
            // (#1903). A idempotencia e o conteudo dos candidatos ficam
            // cobertos pelo teste de pipe fechado em `tests/stdout_fechado.rs`.
            SkillsCommands::Mine { .. }
            | SkillsCommands::Candidates { .. }
            | SkillsCommands::List { .. } => true,
        },
        Commands::Config { action } => match action {
            ConfigCommands::Check { .. } => true,
            ConfigCommands::SetModel { .. } | ConfigCommands::SetRouting { .. } => false,
        },
        Commands::Memory { action } => match action {
            MemoryCommands::Stats { .. }
            | MemoryCommands::List { .. }
            | MemoryCommands::Search { .. } => true,
            MemoryCommands::Add { .. }
            | MemoryCommands::Reindex { .. }
            | MemoryCommands::Backup { .. }
            | MemoryCommands::Pin { .. }
            | MemoryCommands::Ttl { .. }
            | MemoryCommands::Delete { .. }
            | MemoryCommands::Compact { .. } => false,
        },
        Commands::Mcp { action } => match action {
            McpCommands::List => true,
            // Lancam o servidor MCP e conversam com ele.
            McpCommands::Inspect { .. }
            | McpCommands::Resources { .. }
            | McpCommands::Prompts { .. } => false,
        },
        Commands::Channel { action } => match action {
            ChannelCommands::List | ChannelCommands::Status { .. } => true,
        },
        Commands::Skill { action } => match action {
            SkillCommands::List => true,
            SkillCommands::Install { .. } | SkillCommands::Remove { .. } => false,
        },
        Commands::Glob { action } => match action {
            GlobCommands::Test { .. } => true,
        },
        Commands::WhatsApp { action } => match action {
            // `users` so le a config e imprime, como o `status`.
            Some(WhatsAppCommands::Status | WhatsAppCommands::Users { .. }) => true,
            // `access` e `access audit` so leem e imprimem; o resto grava.
            Some(WhatsAppCommands::Access { cmd, .. }) => match cmd {
                // `export` so le a politica e imprime, como `audit`.
                None | Some(AccessCommands::Audit { .. }) | Some(AccessCommands::Export { .. }) => {
                    true
                }
                Some(
                    AccessCommands::Open { .. }
                    | AccessCommands::Restricted { .. }
                    | AccessCommands::Default { .. }
                    | AccessCommands::Group { .. }
                    | AccessCommands::Reset { .. }
                    | AccessCommands::Import { .. },
                ) => false,
                Some(AccessCommands::Groups { cmd }) => match cmd {
                    GroupsCommands::On { .. }
                    | GroupsCommands::Off { .. }
                    | GroupsCommands::Default { .. } => false,
                },
                // `self-chat on|off` grava a politica.
                Some(AccessCommands::SelfChat { cmd }) => match cmd {
                    SelfChatCommands::On { .. } | SelfChatCommands::Off { .. } => false,
                },
            },
            // Sem subcomando e o menu interativo.
            None
            | Some(
                WhatsAppCommands::Link { .. }
                | WhatsAppCommands::Cloud
                | WhatsAppCommands::Logout
                | WhatsAppCommands::Restore
                // `self-test` lanca o `node` e conversa com ele (le o stdout do
                // `--self-test`): morrer no meio por SIGPIPE deixaria o filho e
                // a materializacao/semeadura pela metade.
                | WhatsAppCommands::SelfTest { .. }
                | WhatsAppCommands::Allow { .. }
                | WhatsAppCommands::Remove { .. }
                | WhatsAppCommands::Owner { .. }
                | WhatsAppCommands::Unowner { .. }
                | WhatsAppCommands::Level { .. }
                | WhatsAppCommands::Preset { .. }
                | WhatsAppCommands::Write { .. }
                | WhatsAppCommands::Block { .. }
                | WhatsAppCommands::Unblock { .. },
            ) => false,
        },
        Commands::ChatGpt { action } => match action {
            // So leem e imprimem.
            ChatGptCommands::Status { .. } | ChatGptCommands::Modelos => true,
            ChatGptCommands::Login { .. }
            | ChatGptCommands::Logout
            | ChatGptCommands::Usar { .. }
            | ChatGptCommands::Configurar { .. }
            | ChatGptCommands::Testar { .. } => false,
        },
        Commands::Admin { action } => match action {
            AdminCommands::Recovery { action } => match action {
                RecoveryCommands::Start { .. } | RecoveryCommands::Complete { .. } => false,
            },
        },
        Commands::Migrate { action } => match action {
            MigrateCommands::Openclaw { .. } | MigrateCommands::Workspace { .. } => false,
        },
        Commands::Agents { action } => match action {
            AgentsCommands::Setup { .. }
            | AgentsCommands::Status
            | AgentsCommands::Link { .. }
            | AgentsCommands::Rollback { .. }
            | AgentsCommands::Web { .. } => false,
        },
        #[cfg(feature = "plugins")]
        Commands::Plugin { action } => match action {
            PluginCommands::List
            | PluginCommands::Install { .. }
            | PluginCommands::Remove { .. }
            | PluginCommands::Watch => false,
        },
        Commands::Start { .. }
        | Commands::Restart { .. }
        | Commands::Stop
        | Commands::McpServer
        | Commands::Chat { .. }
        | Commands::Init
        | Commands::Update { .. }
        | Commands::Rollback
        | Commands::Uninstall { .. }
        | Commands::MaxPower { .. }
        | Commands::Verify { .. } => false,
    }
}

/// Modo de console por subcomando. Os canais de log (#933) espelham o
/// arquivo; o REPL interativo fica em Quiet (#1301) — nem WARN cru compete
/// com o renderer, porque a falha de turno já vira `ErrorCard`, e quem
/// depura pede `--verbose`/`--debug`/`RUST_LOG`; os demais one-shot seguem
/// em Normal (WARN+ no stderr, stdout limpo).
fn console_mode_for_command(
    command: &Commands,
    debug: bool,
    verbose: bool,
) -> tracing_setup::ConsoleMode {
    if stderr_is_log_channel(command) {
        tracing_setup::ConsoleMode::Debug
    } else if matches!(command, Commands::Chat { .. }) {
        tracing_setup::repl_console_mode(debug, verbose)
    } else {
        tracing_setup::console_mode(debug, verbose)
    }
}

fn value_taking_flags() -> Vec<String> {
    fn push(out: &mut Vec<String>, arg: &clap::Arg) {
        if !matches!(arg.get_action(), ArgAction::Set | ArgAction::Append) {
            return;
        }
        if let Some(long) = arg.get_long() {
            out.push(format!("--{long}"));
        }
        if let Some(short) = arg.get_short() {
            out.push(format!("-{short}"));
        }
    }

    let cmd = Cli::command();
    let mut out = Vec::new();
    for arg in cmd.get_arguments().filter(|a| a.is_global_set()) {
        push(&mut out, arg);
    }
    if let Some(sub) = cmd.find_subcommand(cli_args::DEFAULT_SUBCOMMAND) {
        for arg in sub.get_arguments() {
            push(&mut out, arg);
        }
    }
    out
}

fn main() -> Result<()> {
    // #1084 item 1: fecha o canal procfs ANTES de qualquer coisa — antes do
    // `.env`, antes do clap, antes de qualquer filho poder existir. A partir
    // daqui `/proc/<pid>/environ` deste processo e root-only, e um filho de
    // tool de mesmo UID nao alcanca mais os segredos que este processo carrega
    // no ambiente. Nao e fail-closed de proposito: num kernel que nao suporta
    // o knob a alternativa seria nao subir o gateway, o que troca um vazamento
    // estreito por uma indisponibilidade total. O resultado e logado assim que
    // houver tracing (o `warn!` abaixo roda depois do init).
    let hardening = garraia_common::process_hardening::harden_current_process();
    if hardening == garraia_common::process_hardening::Hardening::Failed {
        // Só na falha: o caminho feliz é silencioso, e um aviso por execução
        // de `garra chat` seria ruído que ninguém lê.
        eprintln!("Aviso de seguranca: {}", hardening.describe());
    }

    // Carrega `.env` APENAS do diretorio atual. Tanto `dotenvy::dotenv()` quanto
    // `dotenvy::from_filename(".env")` fazem walk-up pelos pais ate achar um
    // `.env` (o `Finder` de find.rs:33 recursa em `directory.parent()`), e um
    // arquivo na raiz do repo ou num diretorio pai injeta variaveis
    // (`GARRAIA_CONFIG_DIR`, `GARRAIA_EXECUTION_PROFILE`, credenciais...) em
    // todo comando rodado de dentro de uma subpasta — envenenamento silencioso
    // de ambiente por ascendencia. `from_path` e `File::open` puro, sem busca:
    // o unico do crate restrito de fato ao CWD.
    dotenvy::from_path(".env").ok();

    // `garra` and `garra --model qwen3.8` both open the chat REPL: argv that
    // carries only flags gets `chat` spliced in before clap sees it. See
    // `cli_args` for why this is not a global clap arg.
    let flags = value_taking_flags();
    let flag_refs: Vec<&str> = flags.iter().map(String::as_str).collect();
    let args = cli_args::inject_default_subcommand(std::env::args_os().collect(), &flag_refs);
    let cli = Cli::parse_from(args);

    // L2 (smoke da v0.4.4): `garra status | head` entrava em panico com
    // "failed printing to stdout: Broken pipe". Nos comandos que so leem e
    // imprimem, SIGPIPE volta ao padrao do Unix ANTES da primeira escrita em
    // stdout; o gateway, o `mcp-server` e o REPL ficam como estao. Ver
    // `sigpipe_padrao_para` e o modulo `sigpipe`.
    #[cfg(unix)]
    if sigpipe_padrao_para(&cli.command) {
        sigpipe::restaurar_padrao();
    }

    // Show update notice (non-blocking, from cache)
    if !matches!(cli.command, Commands::Update { .. })
        && let Some(notice) = update::check_for_update_notice()
    {
        eprintln!("{notice}");
        eprintln!();
    }

    // Init tracing for non-daemon mode (daemon reconfigures after fork)
    let console = console_mode_for_command(&cli.command, cli.debug, cli.verbose);
    let init_tracing = move |level: &str| {
        let log_dir = garraia_dir();
        std::fs::create_dir_all(&log_dir).unwrap_or_else(|e| {
            eprintln!("Warning: failed to create log directory: {}", e);
        });

        // O appender vai embrulhado: até 2026-08-29 só a metade do stderr era
        // redigida, e `garraia.log` recebia os segredos em claro — o inverso do
        // útil, já que é o arquivo que se lê depurando incidente.
        let file_appender = RedactingMakeWriter::new(rolling::never(&log_dir, "garraia.log"));

        // Support granular log levels via RUST_LOG env var (GAR-138)
        // Examples:
        //   RUST_LOG=garraia_gateway=debug,garraia_voice=trace
        //   RUST_LOG=garraia_agents::tools=debug
        // GAR-214: GARRAIA_LOG_FORMAT=json emits structured JSON lines (stdout/file)
        // #933: arquivo e stderr são layers com filtros independentes — o
        // arquivo fica com tudo no nível pedido, o console com WARN+ por
        // default (--verbose = INFO operacional, --debug = espelha o arquivo).
        let rust_log = std::env::var("RUST_LOG").ok();
        let (file_dirs, stderr_dirs) =
            tracing_setup::filter_directives(rust_log.as_deref(), level, console);
        let json = std::env::var("GARRAIA_LOG_FORMAT").as_deref() == Ok("json");
        tracing_setup::build_subscriber(
            file_appender,
            RedactingWriter::stderr(),
            &file_dirs,
            &stderr_dirs,
            json,
        )
        .init();
    };

    // GAR-379 / plan 0035 — `config check` must survive an unparseable config
    // file and report EX_DATAERR (65) instead of bubbling up. Intercept the
    // subcommand before we attempt the global `load()`.
    if let Commands::Config {
        action: ConfigCommands::Check { json, strict },
    } = cli.command
    {
        let code = config_cmd::run_config_check(json, strict)?;
        if code != 0 {
            std::process::exit(code);
        }
        return Ok(());
    }

    // Fase 0 Garra Mobile (ADR 0016) — `doctor` é o passo de onboarding
    // (install.sh → doctor → chat), então como o `config check` precisa
    // sobreviver a config ausente/não-parseável e reportar sysexits em vez
    // de estourar no `load()` global.
    if let Commands::Doctor { json, strict, area } = cli.command {
        let code = match area {
            Some(DoctorArea::Whatsapp) => doctor_whatsapp::run(json, strict)?,
            Some(DoctorArea::Mcp) => doctor_mcp::run(json, strict)?,
            None => doctor::run_doctor(json, strict)?,
        };
        if code != 0 {
            std::process::exit(code);
        }
        return Ok(());
    }

    // `config set-model` writes the config, so like `check` it must run
    // before the global `load()` — an unparseable file is its own EX_DATAERR,
    // not a panic on the way in.
    if let Commands::Config {
        action:
            ConfigCommands::SetModel {
                ref model,
                ref provider_key,
                ref provider,
                ref base_url,
            },
    } = cli.command
    {
        let code = config_cmd::run_set_model(model, provider_key, provider, base_url)?;
        if code != 0 {
            std::process::exit(code);
        }
        return Ok(());
    }

    // `config set-routing` runs before the config is loaded for the same reason
    // `set-model` does: it must be able to repair a config that does not yet
    // exist, and it needs no gateway state.
    if let Commands::Config {
        action:
            ConfigCommands::SetRouting {
                ref primary_provider,
                ref primary_model,
                ref primary_base_url,
                ref backup_provider,
                ref backup_model,
                ref backup_base_url,
                api_key_stdin,
                dry_run,
            },
    } = cli.command
    {
        let code = config_cmd::run_set_routing(
            primary_provider,
            primary_model,
            primary_base_url.as_deref(),
            backup_provider.as_deref(),
            backup_model.as_deref(),
            backup_base_url.as_deref(),
            api_key_stdin,
            dry_run,
        )?;
        if code != 0 {
            std::process::exit(code);
        }
        return Ok(());
    }

    // `garra agents` delegates to AgentDeck and touches no gateway state, so it
    // is intercepted before the config is loaded — it must work on a machine
    // that has never run `garra init`.
    if let Commands::Agents { ref action } = cli.command {
        let (agents_action, args, yes) = match action {
            AgentsCommands::Setup { args, yes } => (agents::AgentsAction::Setup, args, *yes),
            AgentsCommands::Status => (agents::AgentsAction::Status, &Vec::new(), false),
            AgentsCommands::Link { args, yes } => (agents::AgentsAction::Link, args, *yes),
            AgentsCommands::Rollback { args, yes } => (agents::AgentsAction::Rollback, args, *yes),
            AgentsCommands::Web { args, yes } => (agents::AgentsAction::Web, args, *yes),
        };
        let code = agents::run(agents_action, args, yes, &agents::RealProbe)?;
        if code != 0 {
            std::process::exit(code);
        }
        return Ok(());
    }

    // `garra desktop` resolves a path and spawns a GUI app; it touches no
    // gateway state and must work on a machine that has never run `garra
    // init` — the desktop installer is often the first thing a user runs.
    if let Commands::Desktop { status, no_launch } = cli.command {
        let code = desktop::run(status, no_launch, desktop::locate(), &desktop::RealLauncher);
        if code != 0 {
            std::process::exit(code);
        }
        return Ok(());
    }

    // `garra uninstall` must run on a machine whose config.yml is broken or
    // absent — uninstalling because the config broke is a real scenario. Same
    // early-intercept contract as `desktop`/`verify`: no `load()` above.
    if let Commands::Uninstall {
        yes,
        purge,
        all_binaries,
    } = cli.command
    {
        let code = uninstall::run(uninstall::Pedido {
            yes,
            purge,
            all_binaries,
        })?;
        if code != 0 {
            std::process::exit(code);
        }
        return Ok(());
    }

    // GAR-501 / plan 0155 — `garra verify` does not need the gateway config;
    // intercept early so the pipeline can run even without a `.garraia/` dir.
    if let Commands::Verify {
        json,
        skip,
        workspace,
        ..
    } = cli.command
    {
        let root = workspace.unwrap_or_else(|| {
            std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."))
        });
        let code = verify::run(json, &skip, &root);
        if code != 0 {
            std::process::exit(code);
        }
        return Ok(());
    }

    // `garra whatsapp` resolve a propria config (e funciona sem ela): `status`
    // e `logout` so precisam do diretorio de dados, e devem responder numa
    // maquina que nunca rodou `garra init`. Mesmo padrao de `garra desktop`.
    if let Commands::WhatsApp { ref action } = cli.command {
        let whatsapp_action = match action {
            None => whatsapp::Action::Menu,
            Some(WhatsAppCommands::Link {
                allow,
                owner,
                machine,
            }) => {
                let pedido = whatsapp::Pedido {
                    numero: allow.clone(),
                    owner: *owner,
                    yes: false,
                };
                if *machine {
                    // #1636: modo-maquina (NDJSON, sem TTY). O `--allow`/`--owner`
                    // so e validado; a politica e aplicada depois.
                    whatsapp::Action::LinkMachine(pedido)
                } else if allow.is_none() && !owner {
                    whatsapp::Action::Link
                } else {
                    whatsapp::Action::LinkCom(pedido)
                }
            }
            Some(WhatsAppCommands::Cloud) => whatsapp::Action::Cloud,
            Some(WhatsAppCommands::Status) => whatsapp::Action::Status,
            Some(WhatsAppCommands::Logout) => whatsapp::Action::Logout,
            Some(WhatsAppCommands::Restore) => whatsapp::Action::Restore,
            Some(WhatsAppCommands::SelfTest { json }) => whatsapp::Action::SelfTest { json: *json },
            Some(WhatsAppCommands::Allow { numero, owner, yes }) => {
                whatsapp::Action::Allow(whatsapp::Pedido {
                    numero: Some(numero.clone()),
                    owner: *owner,
                    yes: *yes,
                })
            }
            Some(WhatsAppCommands::Users { json }) => whatsapp::Action::Users { json: *json },
            Some(WhatsAppCommands::Remove { numero, yes }) => {
                whatsapp::Action::Remove(whatsapp::PedidoRemocao {
                    numero: numero.clone(),
                    yes: *yes,
                })
            }
            Some(WhatsAppCommands::Owner { numero, yes }) => {
                whatsapp::Action::Owner(whatsapp::PedidoDePapel {
                    numero: numero.clone(),
                    yes: *yes,
                })
            }
            Some(WhatsAppCommands::Unowner { numero, yes }) => {
                whatsapp::Action::Unowner(whatsapp::PedidoDePapel {
                    numero: numero.clone(),
                    yes: *yes,
                })
            }
            Some(WhatsAppCommands::Access { cmd, json, reveal }) => {
                use whatsapp::ComandoDeAcesso as C;
                whatsapp::Action::Access(match cmd {
                    None => C::Mostrar {
                        json: *json,
                        revelar: *reveal,
                    },
                    Some(AccessCommands::Open { yes, dry_run }) => C::Abrir {
                        yes: *yes,
                        dry_run: *dry_run,
                    },
                    Some(AccessCommands::Restricted { dry_run }) => {
                        C::Restringir { dry_run: *dry_run }
                    }
                    Some(AccessCommands::Default {
                        nivel,
                        write,
                        preset,
                        dry_run,
                    }) => C::Default {
                        nivel: nivel.as_deref().map(nivel_de),
                        write: *write,
                        preset: preset.as_deref().map(preset_de),
                        dry_run: *dry_run,
                    },
                    Some(AccessCommands::Groups { cmd }) => match cmd {
                        GroupsCommands::On { dry_run } => C::Grupos {
                            ligados: true,
                            dry_run: *dry_run,
                        },
                        GroupsCommands::Off { dry_run } => C::Grupos {
                            ligados: false,
                            dry_run: *dry_run,
                        },
                        GroupsCommands::Default {
                            nivel,
                            write,
                            preset,
                            dry_run,
                        } => C::GrupoDefault {
                            nivel: nivel.as_deref().map(nivel_de),
                            write: *write,
                            preset: preset.as_deref().map(preset_de),
                            dry_run: *dry_run,
                        },
                    },
                    Some(AccessCommands::SelfChat { cmd }) => match cmd {
                        SelfChatCommands::On { dry_run } => C::SelfChat {
                            ligado: true,
                            dry_run: *dry_run,
                        },
                        SelfChatCommands::Off { dry_run } => C::SelfChat {
                            ligado: false,
                            dry_run: *dry_run,
                        },
                    },
                    Some(AccessCommands::Group {
                        jid,
                        nivel,
                        write,
                        preset,
                        dry_run,
                    }) => C::Grupo {
                        jid: jid.clone(),
                        nivel: nivel.as_deref().map(nivel_de),
                        write: *write,
                        preset: preset.as_deref().map(preset_de),
                        dry_run: *dry_run,
                    },
                    Some(AccessCommands::Reset { yes, dry_run }) => C::Reset {
                        yes: *yes,
                        dry_run: *dry_run,
                    },
                    Some(AccessCommands::Audit { json, limit }) => C::Audit {
                        json: *json,
                        limit: *limit,
                    },
                    Some(AccessCommands::Export { out, redact_pii }) => C::Export {
                        out: out.clone(),
                        redact_pii: *redact_pii,
                    },
                    Some(AccessCommands::Import {
                        arquivo,
                        confirm_widening,
                        dry_run,
                    }) => C::Import {
                        arquivo: arquivo.clone(),
                        confirm_widening: *confirm_widening,
                        dry_run: *dry_run,
                    },
                })
            }
            Some(WhatsAppCommands::Level {
                numero,
                nivel,
                dry_run,
            }) => whatsapp::Action::Access(whatsapp::ComandoDeAcesso::Nivel {
                numero: numero.clone(),
                nivel: nivel_de(nivel),
                dry_run: *dry_run,
            }),
            Some(WhatsAppCommands::Preset {
                numero,
                preset,
                dry_run,
            }) => whatsapp::Action::Access(whatsapp::ComandoDeAcesso::Preset {
                numero: numero.clone(),
                preset: preset_de(preset),
                dry_run: *dry_run,
            }),
            Some(WhatsAppCommands::Write {
                numero,
                estado,
                dry_run,
            }) => whatsapp::Action::Access(whatsapp::ComandoDeAcesso::Write {
                numero: numero.clone(),
                on: estado == "on",
                dry_run: *dry_run,
            }),
            Some(WhatsAppCommands::Block { numero, dry_run }) => {
                whatsapp::Action::Access(whatsapp::ComandoDeAcesso::Bloquear {
                    numero: numero.clone(),
                    dry_run: *dry_run,
                })
            }
            Some(WhatsAppCommands::Unblock { numero, dry_run }) => {
                whatsapp::Action::Access(whatsapp::ComandoDeAcesso::Desbloquear {
                    numero: numero.clone(),
                    dry_run: *dry_run,
                })
            }
        };
        let ctx = whatsapp::Context::from_env();
        let code = whatsapp::run(whatsapp_action, &ctx, &wizard::prompts::DialoguerPrompter);
        if code != 0 {
            std::process::exit(code);
        }
        return Ok(());
    }

    // `garra skills` e manutencao do pipeline de skills: nao sobe gateway e nao
    // depende da config carregada — roda antes do `ConfigLoader` para que uma
    // config quebrada nao impeca inspecionar candidatos/skills (#1901).
    if let Commands::Skills { action } = &cli.command {
        let code = run_skills(action)?;
        if code != 0 {
            std::process::exit(code);
        }
        return Ok(());
    }

    let config_loader = garraia_config::ConfigLoader::new()?;
    config_loader.ensure_dirs()?;
    let config = config_loader.load()?;

    // #1247: o MESMO `run_check` do `garraia config check`, uma vez, em todo
    // `start`/`restart`/`start -d` — sobre a config do arquivo, antes dos
    // overrides de host/porta e antes de qualquer efeito do boot. Recusa (exit
    // 78) so pela allowlist fechada; o resto e dito. No daemon os achados vao
    // para stderr agora, porque depois do fork o log e invisivel ao terminal.
    if let Commands::Start { daemon, .. } | Commands::Restart { daemon, .. } = &cli.command {
        boot_gate_cli::rodar(&config_loader, &config, *daemon);
    }

    // Handle daemon mode BEFORE creating the tokio runtime. The fork must
    // happen before any async runtime is initialised, otherwise the child
    // inherits stale kqueue/epoll FDs and spawned child processes fail
    // with "Bad file descriptor".
    let is_daemon = matches!(
        &cli.command,
        Commands::Start { daemon: true, .. } | Commands::Restart { daemon: true, .. }
    );
    if is_daemon {
        let is_restart = matches!(&cli.command, Commands::Restart { .. });
        let (host, port) = match &cli.command {
            Commands::Start { host, port, .. } | Commands::Restart { host, port, .. } => {
                (host.clone(), *port)
            }
            _ => unreachable!(),
        };
        let mut config = config;
        config.gateway.host = host;
        config.gateway.port = port;
        // #1261 (decisao A): bind exposto sem credencial e RECUSADO. Depois
        // do fork o tracing aponta para `~/.garraia/garraia.log`, e `start -d`
        // e o modo que o `install.sh` recomenda e que uma unit systemd usa —
        // entao a recusa (e o aviso do opt-out) sai aqui, em stderr, ANTES do
        // fork e ANTES de derrubar o daemon atual num `restart -d`, sobre o
        // host ja resolvido acima (flag > env > default, nunca o arquivo).
        preflight_do_bind(&config.gateway, true);
        if !is_restart {
            // #1816: porta ocupada e recusa ANTES do fork, em stderr.
            recusar_porta_ocupada(&config.gateway);
        }
        if is_restart {
            // #1542: a recusa vem antes do stop — depois de matar o daemon da
            // unit nao ha como desfazer o orfao.
            recusar_restart_sob_systemd(config.gateway.port);
            // Don't init tracing here — try_stop_daemon uses println!,
            // and the daemon child will init its own subscriber after fork.
            try_stop_daemon(config.gateway.port);
            recusar_porta_ocupada(&config.gateway);
        }
        return start_daemon(config);
    }

    // All other commands run inside a tokio runtime.
    let rt = tokio::runtime::Runtime::new().context("failed to create tokio runtime")?;
    rt.block_on(async_main(cli, config, config_loader, init_tracing))
}

/// sysexits `EX_CONFIG`: a config (aqui, o bind com a credencial) nao
/// permite subir.
const EX_CONFIG: i32 = 78;

/// sysexits `EX_SOFTWARE`: `garra update` e `garra rollback` nao completaram
/// (rede indisponivel, checksum divergente, backup ausente...). Antes deste
/// conserto os dois comandos imprimiam a mensagem e saiam com exit 0, o que
/// escondia a falha de scripts, CI e qualquer automacao chamadora. A mensagem
/// tambem foi movida do stdout para stderr, para nao misturar com a saida
/// util dos caminhos de sucesso.
const EX_UPDATE_FAILED: i32 = 70;

/// Roda a recusa do #1261 antes de qualquer efeito colateral do boot.
///
/// Recusado: a mensagem (que diz como corrigir usando o binario instalado)
/// vai para stderr e o processo sai com [`EX_CONFIG`] — antes do fork, do PID
/// file e do `try_stop_daemon`. Com o opt-out, `imprimir_aviso` decide se o
/// aviso sai em stderr aqui (daemon: o log do filho e invisivel ao terminal)
/// ou fica so com o `warn!` do gateway (foreground).
/// `EX_UNAVAILABLE` (sysexits): o servico que se pediu nao pode subir agora.
const EX_UNAVAILABLE: i32 = 69;

/// #1816 (revisao M1): a trava exclusiva do diretorio de config, segura ate o
/// processo acabar. Sem ela, dois `start` simultaneos passavam pela checagem
/// de porta e subiam duas pontes com a mesma sessao.
#[must_use = "a trava vale enquanto o arquivo estiver aberto"]
fn travar_diretorio_do_gateway(dir: &std::path::Path) -> Option<std::fs::File> {
    match bind_gate::travar_diretorio(dir, std::time::Duration::from_secs(5)) {
        Ok(bind_gate::Trava::Obtida(arquivo)) => Some(arquivo),
        Ok(bind_gate::Trava::SemSuporte) => None,
        Err(()) => {
            eprintln!("{}", bind_gate::mensagem_diretorio_ocupado(dir));
            std::process::exit(EX_UNAVAILABLE);
        }
    }
}

/// #1816: com a porta ja ocupada, sai em menos de um segundo, sem subir canal
/// nenhum e sem tocar no pidfile de outro gateway.
fn recusar_porta_ocupada(gateway: &garraia_config::GatewayConfig) {
    if let Some(quem) = bind_gate::porta_ocupada(&gateway.host, gateway.port) {
        eprintln!(
            "{}",
            bind_gate::mensagem_porta_ocupada(&gateway.host, gateway.port, &quem)
        );
        std::process::exit(EX_UNAVAILABLE);
    }
}

fn preflight_do_bind(gateway: &garraia_config::GatewayConfig, imprimir_aviso: bool) {
    match bind_gate::preflight(gateway) {
        Ok(bind_gate::Preflight::Sobe) => {}
        Ok(bind_gate::Preflight::SobeComAviso(aviso)) => {
            if imprimir_aviso {
                eprintln!("warning: {aviso}");
            }
        }
        Err(recusa) => {
            eprintln!("{recusa}");
            std::process::exit(EX_CONFIG);
        }
    }
}

/// #1542: roda ANTES do `try_stop_daemon` dos dois caminhos de `restart`.
///
/// Se o daemon que seria derrubado pertence a uma unit systemd, parar por
/// fora e subir um processo novo deixa um orfao na porta e a unit em
/// crash-loop. A CLI recusa e diz o comando certo — nao chama `systemctl`
/// por ninguem, porque a unit sobe pelo `ExecStart` dela e as flags desta
/// invocacao (`--host`/`--port`/`--with-voice`) sumiriam em silencio.
///
/// Olha o pidfile e quem esta na porta: numa instalacao com unit ativa o
/// pidfile costuma existir, mas um `restart` depois de um orfao ja ter
/// tomado a porta nao tem pidfile confiavel.
///
/// So existe no Linux: systemd nao roda em outro lugar.
#[cfg(target_os = "linux")]
fn recusar_restart_sob_systemd(port: u16) {
    if systemd_guard::escotilha_ligada() {
        return;
    }
    let mut candidatos: Vec<u32> = read_pid()
        .into_iter()
        .filter(|p| is_process_running(*p))
        .collect();
    candidatos.extend(find_pids_on_port(port));
    candidatos.dedup();

    for pid in candidatos {
        if let Some(unidade) = systemd_guard::unidade_do_processo(pid) {
            let bin = garraia_common::executavel::nome();
            eprintln!("{}", systemd_guard::recusa(&unidade, pid, port, &bin));
            // Mesmo EX_CONFIG da recusa do bind (#1261): a CLI parou antes de
            // qualquer efeito colateral, e o que precisa mudar e o setup.
            std::process::exit(EX_CONFIG);
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn recusar_restart_sob_systemd(_port: u16) {}

/// Executa o grupo `garra skills` (#1901).
///
/// Um so ponto de decisao, chamado antes do boot (para o comando nao depender
/// da config carregada) e de novo no `async_main`, onde o `match` sobre
/// `Commands` e exaustivo.
fn run_skills(action: &SkillsCommands) -> Result<i32> {
    match action {
        SkillsCommands::Mine {
            sessions_dir,
            threshold,
            json,
        } => skills_cmd::run_mine(sessions_dir.as_deref(), *threshold, *json),
        SkillsCommands::Candidates { json } => skills_cmd::run_candidates(*json),
        SkillsCommands::List { json } => skills_cmd::run_list(*json),
    }
}

async fn async_main(
    cli: Cli,
    config: garraia_config::AppConfig,
    config_loader: garraia_config::ConfigLoader,
    init_tracing: impl Fn(&str),
) -> Result<()> {
    // GAR-137: --debug flag overrides log level to "debug"
    let effective_level = if cli.debug {
        "debug".to_string()
    } else {
        cli.log_level.clone()
    };

    match cli.command {
        Commands::Start {
            host,
            port,
            with_voice,
            exit_with_parent,
            ..
        } => {
            let mut config = config;
            config.gateway.host = host;
            config.gateway.port = port;
            // #1261: recusa antes do banner, do PID file e do bind.
            preflight_do_bind(&config.gateway, false);
            // #1816: porta ocupada tambem — antes do boot e do PID file. E a
            // trava do diretorio, que fecha a janela entre a checagem e o bind.
            recusar_porta_ocupada(&config.gateway);
            let _trava_do_diretorio = travar_diretorio_do_gateway(config_loader.config_dir());
            if with_voice {
                config.voice.enabled = true;
            }
            init_tracing(&effective_level);
            // #1247: os achados do boot gate, uma linha por achado.
            boot_gate_cli::logar();
            // GAR-384: Initialize OpenTelemetry tracing + Prometheus metrics.
            // Guard is bound to `_telemetry_guard` so its Drop (which flushes
            // and shuts down the exporter) runs at the end of this scope.
            // Telemetry init failures must NOT prevent the gateway from starting.
            #[cfg(feature = "telemetry")]
            let (_telemetry_guard, telemetry_config) = init_telemetry_guard();
            banner::print_banner(
                &config.gateway.host,
                config.gateway.port,
                &config,
                config_loader.config_dir(),
            );
            update::spawn_background_check();
            // Foreground start also registers a PID file (install.sh runs
            // `garraia start` without -d): without it, `status` reported
            // "No daemon PID file found." while the gateway answered HTTP.
            let _pid_guard = PidFileGuard::write();
            // #1636: liga a vigia do pai (foreground so). Quando o processo que
            // lancou este gateway some — o app desktop morto de forma abrupta
            // no Linux/macOS —, a vigia pede o encerramento gracioso (SIGTERM),
            // e a ponte Node cai pelo caminho normal. No Windows e no-op (o Job
            // Object da casca cobre o caso).
            if let Some(parent_pid) = exit_with_parent {
                parent_watch::spawn(parent_pid);
            }
            let server = garraia_gateway::GatewayServer::new(config);
            // Plan 0024 (GAR-412): pipe the PrometheusHandle and
            // TelemetryConfig into the server. One consistent snapshot
            // flows through: no second `from_env()` read in the gateway.
            #[cfg(feature = "telemetry")]
            let server = server
                .with_metrics_handle(_telemetry_guard.as_ref().and_then(|g| g.metrics_handle()))
                .with_telemetry_config(Some(telemetry_config));
            server.run().await?;
        }
        Commands::About => {
            banner::print_about();
        }

        Commands::Stop => {
            init_tracing(&effective_level);
            // #1261: a porta que o `start` usou (env > default), nunca a
            // `gateway.port` deprecada do arquivo.
            stop_daemon(garraia_config::bind::endereco_do_cliente().1)?;
        }
        Commands::Restart {
            host,
            port,
            with_voice,
            ..
        } => {
            let mut config = config;
            config.gateway.host = host;
            config.gateway.port = port;
            // #1261: um `restart` recusado nao pode derrubar o daemon atual.
            preflight_do_bind(&config.gateway, false);
            // #1542: idem para o daemon que pertence a uma unit systemd.
            recusar_restart_sob_systemd(port);
            init_tracing(&effective_level);
            // #1247: os achados do boot gate, uma linha por achado.
            boot_gate_cli::logar();
            #[cfg(feature = "telemetry")]
            let (_telemetry_guard, telemetry_config) = init_telemetry_guard();
            try_stop_daemon(port);
            // #1816 (revisao): mesma recusa do `start`, agora que o antigo saiu.
            recusar_porta_ocupada(&config.gateway);
            let _trava_do_diretorio = travar_diretorio_do_gateway(config_loader.config_dir());
            if with_voice {
                config.voice.enabled = true;
            }
            banner::print_banner(
                &config.gateway.host,
                config.gateway.port,
                &config,
                config_loader.config_dir(),
            );
            update::spawn_background_check();
            // Same PID-file registration as the foreground Start arm.
            let _pid_guard = PidFileGuard::write();
            let server = garraia_gateway::GatewayServer::new(config);
            // Plan 0024 (GAR-412): pipe the PrometheusHandle + TelemetryConfig
            // into the server for the dedicated /metrics listener (restart path).
            #[cfg(feature = "telemetry")]
            let server = server
                .with_metrics_handle(_telemetry_guard.as_ref().and_then(|g| g.metrics_handle()))
                .with_telemetry_config(Some(telemetry_config));
            server.run().await?;
        }
        Commands::Logs {
            follow,
            lines,
            path,
        } => {
            // **Sem** `init_tracing` de proposito: subir o subscriber aqui
            // abriria o proprio `garraia.log` para escrita so para le-lo, e
            // um `garra logs --follow` ficaria se vendo no espelho.
            let caminho = logs_cmd::caminho_do_log(&garraia_dir());
            let mut out = std::io::stdout();
            if path {
                use std::io::Write as _;
                writeln!(out, "{}", caminho.display())?;
                return Ok(());
            }
            if follow {
                // O Ctrl+C fecha o laco em vez de matar o processo: o
                // criterio de aceite pede saida limpa. A flag e lida a cada
                // volta pelo `parar`.
                let parada = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                let sinal = std::sync::Arc::clone(&parada);
                tokio::spawn(async move {
                    if tokio::signal::ctrl_c().await.is_ok() {
                        sinal.store(true, std::sync::atomic::Ordering::SeqCst);
                    }
                });
                let visto = std::sync::Arc::clone(&parada);
                // Bloqueante num executor async: vai para uma thread propria,
                // senao o laco de poll prenderia a thread do runtime e o
                // proprio handler do Ctrl+C nao rodaria.
                tokio::task::spawn_blocking(move || {
                    let mut out = std::io::stdout();
                    logs_cmd::follow(&caminho, lines, &mut out, &|| {
                        visto.load(std::sync::atomic::Ordering::SeqCst)
                    })
                })
                .await??;
                // 130 = terminado por SIGINT, a convencao do shell — e a mesma
                // escolha que o `garra chat` ocioso ja faz. `tail -f` e
                // `journalctl -f` tambem saem assim: seguir um arquivo termina
                // por interrupcao, e quem chama por script conta com isso.
                if parada.load(std::sync::atomic::Ordering::SeqCst) {
                    use std::io::Write as _;
                    let _ = std::io::stdout().flush();
                    std::process::exit(130);
                }
            } else {
                logs_cmd::tail(&caminho, lines, &mut out)?;
            }
            return Ok(());
        }

        Commands::Status => {
            init_tracing(&effective_level);

            // Check PID file first
            let mut managed_pid: Option<u32> = None;
            if let Some(pid) = read_pid() {
                if is_process_running(pid) {
                    println!("GarraIA is running (PID {})", pid);
                    managed_pid = Some(pid);
                } else {
                    println!("GarraIA is not running (stale PID file for PID {})", pid);
                    // Clean up stale PID file
                    let _ = std::fs::remove_file(pid_file_path());
                }
            }

            // Also try the HTTP status endpoint, and reconcile it with the
            // PID probe: both used to be printed independently, yielding the
            // contradictory "No daemon PID file found." + "status": "running".
            println!();
            println!("Gateway status:");
            let client = reqwest::Client::new();
            // #1045: com `gateway.api_key` configurada, `/api/status` passou
            // a exigir `Authorization: Bearer`. Sem isto o `garra status`
            // responderia 401 contra o proprio gateway do usuario.
            // #1261: o endereco que o `start` usou (env > default, com
            // `0.0.0.0` trocado por loopback), nunca `gateway.host`/`port`
            // do arquivo, que estao deprecados e podem apontar para uma
            // porta que o gateway nunca abriu.
            let (status_host, status_port) = garraia_config::bind::endereco_do_cliente();
            let mut pedido = client.get(format!(
                "{}/api/status",
                garraia_config::bind::url_http(&status_host, status_port)
            ));
            // `api_key_normalizada` inclui GARRAIA_GATEWAY_API_KEY (#1261).
            if let Some(chave) = config.gateway.api_key_normalizada() {
                pedido = pedido.bearer_auth(chave);
            }
            match pedido.send().await {
                Ok(resp) => {
                    if managed_pid.is_none() {
                        match find_pid_on_port(status_port) {
                            Some(pid) => println!(
                                "Gateway is responding on port {} (PID {pid}, not started by \
                                 'garraia start' from this config dir — 'garraia stop' will \
                                 use the port lookup)",
                                status_port
                            ),
                            None => println!(
                                "Gateway is responding on port {} but no local process was \
                                 found (remote host, container, or 'lsof' unavailable)",
                                status_port
                            ),
                        }
                    }
                    let body = resp.json::<serde_json::Value>().await?;
                    println!("{}", serde_json::to_string_pretty(&body)?);
                }
                Err(_) => {
                    if let Some(pid) = managed_pid {
                        println!(
                            "PID {pid} is alive but the gateway is not responding on \
                             {} — it may still be starting, or is bound to a \
                             different host/port (it binds --host/--port, else HOST/PORT, \
                             else 127.0.0.1:3888).",
                            garraia_config::bind::url_http(&status_host, status_port)
                        );
                    } else {
                        println!("Gateway is not responding.");
                    }
                }
            }
        }
        Commands::Init => {
            init_tracing(&effective_level);
            wizard::run_wizard(config_loader.config_dir())?;
        }
        Commands::Channel { action } => {
            init_tracing(&effective_level);
            match action {
                ChannelCommands::List => {
                    println!("Configured channels:");
                    if config.channels.is_empty() {
                        println!("  (none - add channels to config.yml)");
                    }
                    for (name, ch) in &config.channels {
                        let enabled = ch.enabled.unwrap_or(true);
                        let status = if enabled { "enabled" } else { "disabled" };
                        println!("  {} [{}] - {}", name, ch.channel_type, status);
                    }
                }
                ChannelCommands::Status { name } => match config.channels.get(&name) {
                    Some(ch) => println!(
                        "{}: type={}, enabled={}",
                        name,
                        ch.channel_type,
                        ch.enabled.unwrap_or(true)
                    ),
                    None => println!("channel '{}' not found in config", name),
                },
            }
        }
        #[cfg(feature = "plugins")]
        Commands::Plugin { action } => {
            init_tracing(&effective_level);
            match action {
                PluginCommands::List => {
                    let loader = garraia_plugins::PluginLoader::new(
                        config_loader.config_dir().join("plugins"),
                    );
                    match loader.discover() {
                        Ok(plugins) => {
                            println!("Installed plugins:");
                            if plugins.is_empty() {
                                println!("  (none)");
                            }
                            for p in plugins {
                                let caps = p
                                    .capabilities()
                                    .iter()
                                    .map(|c| format!("{:?}", c))
                                    .collect::<Vec<_>>()
                                    .join(", ");
                                println!("  {} - {} [caps: {}]", p.name(), p.description(), caps);
                            }
                        }
                        Err(e) => println!("error scanning plugins: {}", e),
                    }
                }
                PluginCommands::Install { path } => {
                    let source_path = match validate_plugin_path(&path) {
                        Ok(p) => p,
                        Err(e) => {
                            println!("Invalid path: {}", e);
                            return Ok(());
                        }
                    };

                    if !source_path.exists() {
                        println!("Source path not found: {}", source_path.display());
                        return Ok(());
                    }

                    let manifest_path = if source_path.is_dir() {
                        source_path.join("plugin.toml")
                    } else if source_path.file_name().unwrap_or_default() == "plugin.toml" {
                        source_path.clone()
                    } else {
                        println!(
                            "Install expects a directory with plugin.toml or path to plugin.toml"
                        );
                        return Ok(());
                    };

                    if !manifest_path.exists() {
                        println!("plugin.toml not found at {}", manifest_path.display());
                        return Ok(());
                    }

                    let manifest = match garraia_plugins::PluginManifest::from_file(&manifest_path)
                    {
                        Ok(m) => m,
                        Err(e) => {
                            println!("Invalid manifest: {}", e);
                            return Ok(());
                        }
                    };

                    let plugins_dir = config_loader.config_dir().join("plugins");
                    let target_dir = plugins_dir.join(&manifest.plugin.name);

                    if target_dir.exists() {
                        println!(
                            "Plugin '{}' already installed. Use remove first.",
                            manifest.plugin.name
                        );
                        return Ok(());
                    }

                    std::fs::create_dir_all(&target_dir)?;

                    std::fs::copy(&manifest_path, target_dir.join("plugin.toml"))?;

                    let source_dir = manifest_path.parent().unwrap();
                    let wasm_name = format!("{}.wasm", manifest.plugin.name);
                    let wasm_source = source_dir.join(&wasm_name);
                    let wasm_generic = source_dir.join("plugin.wasm");

                    if wasm_source.exists() {
                        std::fs::copy(&wasm_source, target_dir.join(&wasm_name))?;
                    } else if wasm_generic.exists() {
                        std::fs::copy(&wasm_generic, target_dir.join("plugin.wasm"))?;
                    } else {
                        println!(
                            "Warning: WASM file not found in source directory. Copied only manifest."
                        );
                    }

                    println!("Installed plugin: {}", manifest.plugin.name);
                }
                PluginCommands::Remove { name } => {
                    let plugins_dir = config_loader.config_dir().join("plugins");
                    let target_dir = plugins_dir.join(&name);

                    if !target_dir.exists() {
                        println!("Plugin '{}' not found.", name);
                        return Ok(());
                    }

                    std::fs::remove_dir_all(&target_dir)?;
                    println!("Removed plugin: {}", name);
                }
                PluginCommands::Watch => {
                    let plugins_dir = config_loader.config_dir().join("plugins");
                    std::fs::create_dir_all(&plugins_dir)?;

                    let mut registry = garraia_plugins::PluginRegistry::from_dir(&plugins_dir);
                    let count = registry.reload()?;
                    println!(
                        "Watching plugins directory: {}",
                        plugins_dir.as_path().display()
                    );
                    println!("Loaded {} plugin(s). Press Ctrl+C to stop.", count);

                    registry.start_hot_reload()?;
                    tokio::signal::ctrl_c().await?;
                    println!("Stopped plugin watcher.");
                }
            }
        }
        Commands::Skill { action } => {
            init_tracing(&effective_level);
            let skills_dir = config_loader.config_dir().join("skills");
            match action {
                SkillCommands::List => {
                    let scanner = garraia_skills::SkillScanner::new(&skills_dir);
                    match scanner.discover() {
                        Ok(skills) => {
                            println!("Installed skills:");
                            if skills.is_empty() {
                                println!("  (none)");
                            }
                            for s in skills {
                                let triggers = if s.frontmatter.triggers.is_empty() {
                                    String::new()
                                } else {
                                    format!(" [triggers: {}]", s.frontmatter.triggers.join(", "))
                                };
                                // A categoria de hardware (#1131) e o que o
                                // operador precisa ver para saber por que um
                                // skill nao virou dispositivo: o transporte
                                // declarado aparece junto do kind.
                                let categoria = if s.frontmatter.kind.e_hardware() {
                                    let transporte = s
                                        .frontmatter
                                        .provides
                                        .as_ref()
                                        .map(|p| p.transport.as_str())
                                        .unwrap_or("?");
                                    format!(" [{}: {transporte}]", s.frontmatter.kind)
                                } else {
                                    String::new()
                                };
                                println!(
                                    "  {} - {}{}{}",
                                    s.frontmatter.name,
                                    s.frontmatter.description,
                                    categoria,
                                    triggers
                                );
                            }
                        }
                        Err(e) => println!("error scanning skills: {}", e),
                    }
                }
                SkillCommands::Install { url } => {
                    let installer = garraia_skills::SkillInstaller::new(&skills_dir);
                    match installer.install_from_url(&url).await {
                        Ok(skill) => println!("installed skill: {}", skill.frontmatter.name),
                        Err(e) => println!("error installing skill: {}", e),
                    }
                }
                SkillCommands::Remove { name } => {
                    let installer = garraia_skills::SkillInstaller::new(&skills_dir);
                    match installer.remove(&name) {
                        Ok(true) => println!("removed skill: {}", name),
                        Ok(false) => println!("skill '{}' not found", name),
                        Err(e) => println!("error removing skill: {}", e),
                    }
                }
            }
        }
        Commands::Mcp { action } => {
            init_tracing(&effective_level);
            let loader = garraia_config::ConfigLoader::new()?;
            let mcp_configs = loader.merged_mcp_config(&config);
            match action {
                McpCommands::List => {
                    println!("Configured MCP servers:");
                    if mcp_configs.is_empty() {
                        // Name the ACTIVE dir: pointing at ~/.garraia here sent
                        // users editing files the loader never reads.
                        println!(
                            "  (none — add servers to {dir}/config.yml [mcp:] or {dir}/mcp.json)",
                            dir = loader.config_dir().display()
                        );
                    }
                    for (name, server) in &mcp_configs {
                        let enabled = server.enabled.unwrap_or(true);
                        let status = if enabled { "enabled" } else { "disabled" };
                        // #1274: an HTTP entry has no `command` (it used to be
                        // dropped by the loader entirely) — name the `url`
                        // instead of printing an empty command.
                        let target = match server.command.as_str() {
                            "" => server.url.as_deref().unwrap_or("(no command or url)"),
                            c => c,
                        };
                        println!(
                            "  {} [{}] {} {:?} (timeout: {}s)",
                            name,
                            status,
                            target,
                            server.args,
                            // #1793: a janela que o servidor tem de fato.
                            server.timeout_efetivo(&config.timeouts),
                        );
                    }
                }
                McpCommands::Inspect { name } => {
                    let Some(server_config) = mcp_configs.get(&name) else {
                        println!("MCP server '{}' not found in config", name);
                        return Ok(());
                    };

                    // #1274: HTTP entries are visible in the merged config now
                    // (they used to be dropped by the loader), and `inspect`
                    // always connects over stdio. Refuse an entry without a
                    // `command` instead of spawning an empty command.
                    if server_config.command.trim().is_empty() {
                        println!(
                            "MCP server '{name}' has no 'command' — `garra mcp inspect` only supports stdio servers"
                        );
                        return Ok(());
                    }

                    println!("Connecting to MCP server '{name}'...");
                    let manager = garraia_agents::McpManager::new();
                    // #1793: a mesma janela do boot do gateway, nao 30s fixos.
                    let timeout_secs = server_config.timeout_efetivo(&config.timeouts);

                    match manager
                        .connect(
                            &name,
                            &server_config.command,
                            &server_config.args,
                            &server_config.env,
                            timeout_secs,
                            vec![], // CLI: no allowlist — show all tools
                            server_config.memory_limit_mb,
                            server_config.max_restarts.unwrap_or(5),
                            server_config.restart_delay_secs.unwrap_or(5),
                            server_config.inherit_env,
                        )
                        .await
                    {
                        Ok(()) => {
                            let tools = manager.tool_info(&name).await;
                            println!("Tools from '{name}' ({} total):", tools.len());
                            for tool in &tools {
                                let desc =
                                    tool.description.as_deref().unwrap_or("(no description)");
                                println!("  {name}.{}", tool.name);
                                println!("    {desc}");
                            }
                            manager.disconnect(&name).await;
                        }
                        Err(e) => {
                            println!("Failed to connect: {e}");
                        }
                    }
                }
                McpCommands::Resources { name } => {
                    let Some(server_config) = mcp_configs.get(&name) else {
                        println!("MCP server '{}' not found in config", name);
                        return Ok(());
                    };

                    println!("Connecting to MCP server '{name}'...");
                    let manager = garraia_agents::McpManager::new();
                    // #1793: a mesma janela do boot do gateway, nao 30s fixos.
                    let timeout_secs = server_config.timeout_efetivo(&config.timeouts);

                    match manager
                        .connect(
                            &name,
                            &server_config.command,
                            &server_config.args,
                            &server_config.env,
                            timeout_secs,
                            vec![], // CLI: no allowlist
                            server_config.memory_limit_mb,
                            server_config.max_restarts.unwrap_or(5),
                            server_config.restart_delay_secs.unwrap_or(5),
                            server_config.inherit_env,
                        )
                        .await
                    {
                        Ok(()) => match manager.list_resources(&name).await {
                            Ok(resources) => {
                                println!("Resources from '{name}' ({} total):", resources.len());
                                for r in &resources {
                                    let desc =
                                        r.description.as_deref().unwrap_or("(no description)");
                                    let mime = r
                                        .mime_type
                                        .as_deref()
                                        .map(|m| format!(" [{m}]"))
                                        .unwrap_or_default();
                                    println!("  {}{}", r.uri, mime);
                                    println!("    {} — {desc}", r.name);
                                }
                            }
                            Err(e) => println!("Failed to list resources: {e}"),
                        },
                        Err(e) => println!("Failed to connect: {e}"),
                    }
                    manager.disconnect(&name).await;
                }
                McpCommands::Prompts { name } => {
                    let Some(server_config) = mcp_configs.get(&name) else {
                        println!("MCP server '{}' not found in config", name);
                        return Ok(());
                    };

                    println!("Connecting to MCP server '{name}'...");
                    let manager = garraia_agents::McpManager::new();
                    // #1793: a mesma janela do boot do gateway, nao 30s fixos.
                    let timeout_secs = server_config.timeout_efetivo(&config.timeouts);

                    match manager
                        .connect(
                            &name,
                            &server_config.command,
                            &server_config.args,
                            &server_config.env,
                            timeout_secs,
                            vec![], // CLI: no allowlist
                            server_config.memory_limit_mb,
                            server_config.max_restarts.unwrap_or(5),
                            server_config.restart_delay_secs.unwrap_or(5),
                            server_config.inherit_env,
                        )
                        .await
                    {
                        Ok(()) => match manager.list_prompts(&name).await {
                            Ok(prompts) => {
                                println!("Prompts from '{name}' ({} total):", prompts.len());
                                for p in &prompts {
                                    let desc =
                                        p.description.as_deref().unwrap_or("(no description)");
                                    println!("  {}", p.name);
                                    println!("    {desc}");
                                    for arg in &p.arguments {
                                        let req = if arg.required { " (required)" } else { "" };
                                        let arg_desc = arg
                                            .description
                                            .as_deref()
                                            .unwrap_or("(no description)");
                                        println!("    - {}{}: {}", arg.name, req, arg_desc);
                                    }
                                }
                            }
                            Err(e) => println!("Failed to list prompts: {e}"),
                        },
                        Err(e) => println!("Failed to connect: {e}"),
                    }
                    manager.disconnect(&name).await;
                }
            }
        }
        Commands::Migrate { action } => {
            init_tracing(&effective_level);
            match action {
                MigrateCommands::Openclaw { dry_run, source } => {
                    let garraia_dir = config_loader.config_dir().to_path_buf();
                    match migrate::migrate_openclaw(source.as_deref(), dry_run, &garraia_dir) {
                        Ok(report) => report.print_summary(),
                        Err(e) => println!("migration failed: {}", e),
                    }
                }
                MigrateCommands::Workspace {
                    from_sqlite,
                    to_postgres,
                    dry_run,
                    confirm_backup,
                    target_group_name,
                    target_group_type,
                } => {
                    let opts = migrate_workspace::RunOptions {
                        dry_run,
                        confirm_backup,
                        target_group_name,
                        target_group_type,
                    };
                    match migrate_workspace::run(&from_sqlite, &to_postgres, opts).await {
                        Ok((report, exit_code)) => {
                            report.print_summary();
                            if exit_code != 0 {
                                std::process::exit(exit_code);
                            }
                        }
                        Err(e) => {
                            eprintln!("workspace migration failed: {e:#}");
                            std::process::exit(migrate_workspace::exit_codes::IO_ERR);
                        }
                    }
                }
            }
        }
        Commands::Update {
            yes,
            check_binaries,
        } => {
            init_tracing(&effective_level);
            let result = if check_binaries {
                update::run_check_binaries().await
            } else {
                update::run_update(yes).await.map(|_| ())
            };
            if let Err(e) = result {
                eprintln!("update failed: {e:#}");
                std::process::exit(EX_UPDATE_FAILED);
            }
        }
        Commands::Rollback => {
            init_tracing(&effective_level);
            if let Err(e) = update::run_rollback() {
                eprintln!("rollback failed: {e:#}");
                std::process::exit(EX_UPDATE_FAILED);
            }
        }
        // #1901: o grupo roda ANTES do boot (sync, sem config). Este braco
        // existe para o `match` sobre `Commands` ser exaustivo — e se alguem
        // mover a chamada para ca, o comando segue funcionando.
        Commands::Skills { action } => {
            let code = run_skills(&action)?;
            if code != 0 {
                std::process::exit(code);
            }
        }
        Commands::Glob { action } => {
            // Glob commands are synchronous — no async runtime needed.
            match action {
                GlobCommands::Test {
                    pattern,
                    paths,
                    dir,
                    mode,
                    dot,
                    greedy,
                    ignore_case,
                    no_gitignore,
                    no_garraignore,
                    only_matched,
                    debug_regex,
                    json,
                } => {
                    glob_cmd::run_glob_test(
                        &pattern,
                        &paths,
                        dir.as_ref(),
                        &mode,
                        dot,
                        greedy,
                        ignore_case,
                        no_gitignore,
                        no_garraignore,
                        only_matched,
                        debug_regex,
                        json,
                    )?;
                }
            }
        }
        Commands::Chat {
            provider,
            model,
            url,
            timeout_secs,
            yes,
            persist,
            resume,
            mode,
            yolo,
        } => {
            // Without a tracing subscriber, --debug/RUST_LOG silently produce
            // nothing in chat mode. Since #933 the file gets everything while
            // stderr stays WARN+ unless --verbose/--debug asks for more — the
            // interactive console no longer competes with INFO records.
            // Since #1301 the REPL goes further: default is Quiet, so raw
            // WARN/ERROR lines from provider internals (retry, fallback,
            // circuit breaker) no longer interleave with the renderer — the
            // turn failure itself still surfaces as an ErrorCard, and the
            // full detail stays in garraia.log / --debug / RUST_LOG.
            init_tracing(&effective_level);
            // #1297: Ctrl+C no prompt do editor de linha chega como leitura
            // interrompida, nao como SIGINT, e o REPL devolve o 130 que o
            // vigia sempre deu — pelo mesmo caminho que o `ask` ja usa.
            let code = chat::run_chat(
                config,
                provider,
                model,
                url,
                timeout_secs,
                yes,
                persist,
                resume,
                mode,
                yolo,
            )
            .await?;
            if code != 0 {
                std::process::exit(code);
            }
        }
        Commands::Ask {
            message,
            provider,
            model,
            url,
            json,
            timeout_secs,
            system_prompt,
            yes,
        } => {
            // GAR-579: ask is non-interactive; tracing init kept off the
            // stdout path. Since #933 stderr only carries WARN+ by default,
            // so machine-readable --json output on stdout stays clean while
            // real warnings from other crates remain visible.
            init_tracing(&effective_level);
            let code = ask::run_ask(
                config,
                message,
                provider,
                model,
                url,
                json,
                timeout_secs,
                system_prompt,
                yes,
            )
            .await?;
            if code != 0 {
                std::process::exit(code);
            }
        }
        Commands::Runs { action } => {
            // Mesmo console limpo do `memory` (#933): a saida do subcomando e
            // o relatorio, e o tracing so entra quando o operador pede.
            if cli.verbose || cli.debug {
                init_tracing(&effective_level);
            }
            let code = match action {
                RunsCommands::List {
                    status,
                    limit,
                    json,
                } => runs_cmd::run_list(&config, status, limit, json)?,
            };
            if code != 0 {
                std::process::exit(code);
            }
        }
        Commands::Tasks { action } => {
            // Mesmo console limpo do `runs`: a saida do subcomando e o
            // relatorio, e o tracing so entra quando o operador pede.
            if cli.verbose || cli.debug {
                init_tracing(&effective_level);
            }
            let code = match action {
                TasksCommands::List { all, json } => tasks_cmd::run_list(&config, all, json)?,
                TasksCommands::Authorize { id, yes } => {
                    tasks_cmd::run_authorize(&config, &id, yes)?
                }
                TasksCommands::Revoke { id } => tasks_cmd::run_revoke(&config, &id)?,
            };
            if code != 0 {
                std::process::exit(code);
            }
        }
        Commands::Memory { action } => {
            // O console limpo do #933 vale aqui: a saida do subcomando e o
            // relatorio, e o tracing so entra quando o operador pede.
            if cli.verbose || cli.debug {
                init_tracing(&effective_level);
            }
            let code = match action {
                MemoryCommands::Stats { json } => memory_cmd::run_stats(&config, json).await?,
                MemoryCommands::List {
                    limit,
                    no_embedding,
                    json,
                } => memory_cmd::run_list(&config, limit, no_embedding, json).await?,
                MemoryCommands::Add {
                    content,
                    session,
                    user,
                    no_embed,
                    json,
                } => memory_cmd::run_add(&config, content, session, user, no_embed, json).await?,
                MemoryCommands::Search { query, limit, json } => {
                    memory_cmd::run_search(&config, query, limit, json).await?
                }
                MemoryCommands::Reindex {
                    limit,
                    batch_size,
                    dry_run,
                    json,
                } => memory_cmd::run_reindex(&config, limit, batch_size, dry_run, json).await?,
                MemoryCommands::Backup {
                    dir,
                    keep_days,
                    json,
                } => memory_cmd::run_backup(&config, dir, keep_days, json).await?,
                MemoryCommands::Pin { id, unpin } => {
                    memory_cmd::run_pin(&config, id, unpin).await?
                }
                MemoryCommands::Ttl { id, days, clear } => {
                    memory_cmd::run_ttl(&config, id, days, clear).await?
                }
                MemoryCommands::Delete { id, yes } => {
                    memory_cmd::run_delete(&config, id, yes).await?
                }
                MemoryCommands::Compact {
                    older_than_days,
                    yes,
                } => memory_cmd::run_compact(&config, older_than_days, yes).await?,
            };
            if code != 0 {
                std::process::exit(code);
            }
        }
        Commands::ChatGpt { action } => {
            if cli.verbose || cli.debug {
                init_tracing(&effective_level);
            }
            let code = match action {
                ChatGptCommands::Login {
                    nova_conta,
                    porta,
                    sem_navegador,
                    padrao,
                } => chatgpt_cmd::run_login(nova_conta, porta, sem_navegador, padrao).await?,
                ChatGptCommands::Logout => chatgpt_cmd::run_logout().await?,
                ChatGptCommands::Status { json } => chatgpt_cmd::run_status(json)?,
                ChatGptCommands::Modelos => chatgpt_cmd::run_modelos().await?,
                ChatGptCommands::Usar { conta } => chatgpt_cmd::run_usar(&conta)?,
                ChatGptCommands::Configurar {
                    modelo,
                    esforco,
                    velocidade,
                    padrao,
                } => chatgpt_cmd::run_configurar(
                    modelo.as_deref(),
                    esforco.as_deref(),
                    velocidade.as_deref(),
                    padrao,
                )?,
                ChatGptCommands::Testar {
                    modelo,
                    esforco,
                    velocidade,
                } => chatgpt_cmd::run_testar(modelo, esforco, velocidade).await?,
            };
            if code != 0 {
                std::process::exit(code);
            }
        }
        Commands::Admin { action } => {
            if cli.verbose || cli.debug {
                init_tracing(&effective_level);
            }
            let code = match action {
                AdminCommands::Recovery { action } => match action {
                    RecoveryCommands::Start { username } => {
                        admin_cmd::run_recovery_start(&config, &username).await?
                    }
                    RecoveryCommands::Complete {
                        username,
                        code,
                        new_password,
                    } => {
                        admin_cmd::run_recovery_complete(&config, &username, &code, new_password)
                            .await?
                    }
                },
            };
            if code != 0 {
                std::process::exit(code);
            }
        }
        Commands::Config { .. } => {
            // Handled earlier in `main()` — the `config check` path must run
            // before the global config is loaded so that EX_DATAERR (65) is
            // reported correctly when the file is present but unparseable.
            unreachable!("Commands::Config is intercepted in main() before async_main");
        }

        Commands::Agents { .. } => {
            unreachable!("Commands::Agents is intercepted in main() before async_main");
        }
        Commands::McpServer => {
            // GAR-583: MCP server over stdio exposing `garra_ask` tool.
            // Tracing init writes to stderr (RedactingWriter), keeping
            // stdout reserved for the JSON-RPC channel (rmcp's job). O
            // stderr daqui é canal de log do host MCP, então fica fora do
            // console limpo do #933 — ver `stderr_is_log_channel`.
            init_tracing(&effective_level);
            mcp_server::run_mcp_server(config).await?;
        }
        Commands::MaxPower { goal, mode } => {
            // #1228: sem isto o pipeline provider-backed nao deixava rastro no
            // `garraia.log`, e uma etapa que caia (corpo truncado do provider)
            // so sobrava como uma linha na tela, sem como investigar depois.
            init_tracing(&effective_level);
            max_power::run(goal, mode, &config).await;
        }
        Commands::Verify { .. } => {
            // Handled in main() before the async runtime starts.
            unreachable!("Commands::Verify is intercepted in main() before async_main");
        }
        Commands::Doctor { .. } => {
            // Handled in main() before the async runtime starts.
            unreachable!("Commands::Doctor is intercepted in main() before async_main");
        }
        Commands::WhatsApp { .. } => {
            // Interceptado em `main()` antes do ConfigLoader.
            unreachable!("Commands::WhatsApp is intercepted in main() before async_main");
        }

        Commands::Desktop { .. } => {
            // #1181 (M1): handled in main() before the async runtime starts.
            // `garra desktop` only resolves a path and spawns the app, so it
            // must not require a loadable gateway config — the desktop
            // installer is often the first thing a user runs.
            unreachable!("Commands::Desktop is intercepted in main() before async_main");
        }
        Commands::Uninstall { .. } => {
            // Handled in main() before the async runtime starts: uninstalling
            // because config.yml is broken is a real scenario, so the command
            // must not pass through the global `load()`.
            unreachable!("Commands::Uninstall is intercepted in main() before async_main");
        }
    }

    Ok(())
}

#[cfg(unix)]
fn start_daemon(config: garraia_config::AppConfig) -> Result<()> {
    use nix::unistd::{ForkResult, fork, setsid};
    use std::fs::File;
    use std::os::unix::io::AsRawFd;

    let pid_path = pid_file_path();
    let log_path = log_file_path();

    // Append, nao truncate: ver `abrir_log_do_daemon`.
    let log_file = abrir_log_do_daemon(&log_path)
        .context(format!("failed to open log file: {}", log_path.display()))?;
    let log_fd = log_file.as_raw_fd();

    // First fork: parent exits, child becomes a background process.
    // SAFETY: single-threaded at this point; no tokio runtime started yet,
    // so there are no stale epoll/kqueue fds to inherit.
    match unsafe { fork() }.context("fork(2) failed")? {
        ForkResult::Parent { .. } => std::process::exit(0),
        ForkResult::Child => {}
    }

    // Become session leader, severing the controlling terminal association.
    setsid().context("setsid(2) failed")?;

    // Second fork: ensures the daemon cannot accidentally reacquire a
    // controlling terminal (SysV/POSIX double-fork idiom).
    match unsafe { fork() }.context("second fork(2) failed")? {
        ForkResult::Parent { .. } => std::process::exit(0),
        ForkResult::Child => {}
    }

    // #1816 (revisao M1): a trava do diretorio vale tambem para o daemon; ela
    // fica aberta ate o fim desta funcao (a vida do daemon).
    let _trava_do_diretorio = garraia_config::ConfigLoader::new()
        .ok()
        .and_then(|l| travar_diretorio_do_gateway(l.config_dir()));

    // Daemon grandchild: write PID file, redirect fds, then start the server.
    std::fs::write(&pid_path, format!("{}\n", nix::unistd::getpid()))
        .context("failed to write PID file")?;

    // Redirect stdin → /dev/null; stdout + stderr → log file.
    // SAFETY: all fds are valid; dup2 return values are checked.
    let devnull = File::open("/dev/null").context("open /dev/null")?;
    let r0 = unsafe { libc::dup2(devnull.as_raw_fd(), libc::STDIN_FILENO) };
    let r1 = unsafe { libc::dup2(log_fd, libc::STDOUT_FILENO) };
    let r2 = unsafe { libc::dup2(log_fd, libc::STDERR_FILENO) };
    drop(log_file);
    drop(devnull);
    if r0 < 0 || r1 < 0 || r2 < 0 {
        anyhow::bail!("dup2(2) failed redirecting daemon file descriptors");
    }

    // We are now in the daemon process. Re-init tracing to write to the log file.
    //
    // O appender vai embrulhado no `RedactingMakeWriter`, igual ao caminho
    // foreground. Este site ficou de fora quando a redaction do arquivo foi
    // introduzida, e era o pior lugar para esquecer: aqui o `dup2` acima ja
    // mandou stdout E stderr para este mesmo arquivo, entao nao sobrava nem a
    // metade redigida que o foreground tinha. E `start -d` e o modo que o
    // install.sh usa.
    //
    // Cobre o que passa pelo `tracing`. O `println!`/`eprintln!` que cai no
    // arquivo via `dup2` nao passa por `MakeWriter` e continua cru.
    let log_dir = garraia_dir();
    let file_appender = RedactingMakeWriter::new(rolling::never(&log_dir, "garraia.log"));

    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::new(
            config.log_level.as_deref().unwrap_or("info"),
        ))
        .with_writer(file_appender)
        .with_ansi(false)
        .init();

    tracing::info!("daemon started (PID file: {})", pid_path.display());
    // #1247: o relatorio do boot gate (calculado antes do fork) tambem no log
    // do daemon — o stderr do pai ja o mostrou ao terminal.
    boot_gate_cli::logar();

    // GAR-384: telemetry guard must outlive the server run.
    #[cfg(feature = "telemetry")]
    let (_telemetry_guard, telemetry_config_for_daemon) = init_telemetry_guard();
    // Plan 0024 (GAR-412): pass the Prometheus handle (if any) into
    // the server so it can spawn the auth'd dedicated listener.
    #[cfg(feature = "telemetry")]
    let metrics_handle_for_daemon = _telemetry_guard.as_ref().and_then(|g| g.metrics_handle());

    // Build a fresh tokio runtime in the daemon child process.
    // This is safe because daemonization happened before any runtime
    // was created, so there are no stale kqueue/epoll FDs.
    let rt = tokio::runtime::Runtime::new().context("failed to create tokio runtime in daemon")?;
    rt.block_on(async {
        let server = garraia_gateway::GatewayServer::new(config);
        #[cfg(feature = "telemetry")]
        let server = server
            .with_metrics_handle(metrics_handle_for_daemon)
            .with_telemetry_config(Some(telemetry_config_for_daemon));
        if let Err(e) = server.run().await {
            tracing::error!("gateway error: {e}");
        }
    });

    // Clean up PID file on exit
    let _ = std::fs::remove_file(&pid_path);
    Ok(())
}

#[cfg(windows)]
fn start_daemon(_config: garraia_config::AppConfig) -> Result<()> {
    anyhow::bail!(
        "Background daemon mode (-d/--daemon) is not supported on Windows.\nPlease run 'garraia start' in a separate terminal window."
    );
}

#[cfg(not(any(unix, windows)))]
fn start_daemon(_config: garraia_config::AppConfig) -> Result<()> {
    anyhow::bail!("daemonization is only supported on Unix systems. Run without --daemon.");
}

/// Best-effort stop: kill the daemon if running, silently do nothing otherwise.
/// Falls back to finding the process by port if no PID file exists.
#[cfg(unix)]
fn try_stop_daemon(port: u16) {
    if let Some(pid) = read_pid() {
        if is_process_running(pid) {
            println!("Stopping daemon (PID {pid})...");
            kill_and_wait(pid);
        }
        let _ = std::fs::remove_file(pid_file_path());
        return;
    }

    // No PID file - kill everything on the port (except ourselves).
    //
    // Um orçamento só para todos os PIDs: `lsof` pode listar mais de um
    // processo no socket, e esperar cada um com o grace inteiro custava
    // N × 30 s. O `SIGTERM` sai para todos antes da espera.
    let pids = find_pids_on_port(port);
    if pids.is_empty() {
        return;
    }
    for pid in &pids {
        println!("Stopping process on port {port} (PID {pid})...");
    }
    for (pid, saiu) in kill_and_wait_many(&pids, STOP_GRACE) {
        if !saiu {
            println!("Process {pid} did not exit after SIGKILL; leaving it in place.");
        }
    }
}

#[cfg(windows)]
fn try_stop_daemon(port: u16) {
    if let Some(pid) = read_pid() {
        if is_process_running(pid) {
            println!("Stopping daemon (PID {pid})...");
            kill_and_wait(pid);
        }
        let _ = std::fs::remove_file(pid_file_path());
        return;
    }

    for pid in find_pids_on_port(port) {
        println!("Stopping process on port {port} (PID {pid})...");
        kill_and_wait(pid);
    }
}

#[cfg(not(any(unix, windows)))]
fn try_stop_daemon(_port: u16) {}

#[cfg(unix)]
fn stop_daemon(port: u16) -> Result<()> {
    let pid_path = pid_file_path();

    // Try PID file first
    let pid = if let Some(pid) = read_pid() {
        if !is_process_running(pid) {
            println!("Process {} is not running (removing stale PID file)", pid);
            std::fs::remove_file(&pid_path).ok();
            // Fall through to port-based lookup
            None
        } else {
            Some(pid)
        }
    } else {
        None
    };

    // If no running PID from file, check port
    let pid = match pid {
        Some(p) => p,
        None => find_pid_on_port(port).context(format!(
            "no running GarraIA process found (no PID file at {}, nothing listening on \
             port {port} — note: the port lookup requires 'lsof' to be installed)",
            pid_path.display()
        ))?,
    };

    println!("Sending SIGTERM to PID {pid}...");
    if kill_and_wait(pid) {
        println!("GarraIA stopped.");
        std::fs::remove_file(&pid_path).ok();
    } else {
        println!(
            "Process {pid} survived SIGTERM and SIGKILL — check for a stuck mount or a zombie parent."
        );
    }

    Ok(())
}

#[cfg(windows)]
fn stop_daemon(port: u16) -> Result<()> {
    let pid_path = pid_file_path();

    let pid = if let Some(pid) = read_pid() {
        if !is_process_running(pid) {
            println!("Process {} is not running (removing stale PID file)", pid);
            std::fs::remove_file(&pid_path).ok();
            None
        } else {
            Some(pid)
        }
    } else {
        None
    };

    let pid = match pid {
        Some(p) => p,
        None => find_pid_on_port(port).context(format!(
            "no running GarraIA process found (no PID file at {}, nothing on port {port})",
            pid_path.display()
        ))?,
    };

    println!("Terminating PID {pid}...");
    if kill_and_wait(pid) {
        println!("GarraIA stopped.");
        std::fs::remove_file(&pid_path).ok();
    } else {
        println!(
            "Process {pid} survived SIGTERM and SIGKILL — check for a stuck mount or a zombie parent."
        );
    }

    Ok(())
}

#[cfg(not(any(unix, windows)))]
fn stop_daemon(_port: u16) -> Result<()> {
    anyhow::bail!("daemon stop is not supported on this platform");
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;
    use serial_test::serial;

    /// O clap publica o doc comment inteiro de cada comando no `--help`, entao
    /// nota de implementacao escrita com `///` vaza para o usuario (#1228:
    /// o `whatsapp --help` explicava o `#[command(name)]` e citava o teste que
    /// o prende). Varre a ajuda longa de todos os comandos e subcomandos.
    #[test]
    fn ajuda_nao_vaza_nota_de_implementacao() {
        fn varrer(cmd: &mut clap::Command, caminho: &str, achados: &mut Vec<String>) {
            let ajuda = cmd.render_long_help().to_string();
            for marca in ["clap", "#[", "kebab-case", "teste `", "sabia inspecionar"] {
                if ajuda.contains(marca) {
                    achados.push(format!("`{caminho} --help` contem `{marca}`"));
                }
            }
            for sub in cmd.get_subcommands_mut() {
                let nome = format!("{caminho} {}", sub.get_name());
                varrer(sub, &nome, achados);
            }
        }
        let mut raiz = Cli::command();
        raiz.build();
        let mut achados = Vec::new();
        varrer(&mut raiz, "garraia", &mut achados);
        assert!(
            achados.is_empty(),
            "nota de implementacao na ajuda: {achados:#?}"
        );
    }

    /// `cli_args::inject_default_subcommand` needs to know which tokens eat
    /// the next argv entry; `value_taking_flags` derives that from the clap
    /// tree. Pin the derivation so adding a value-taking flag to `chat` (or a
    /// value-taking global) fails here instead of silently changing how
    /// `garra --model …` is parsed.
    ///
    /// The failure mode if this ever drifts unnoticed is benign — no
    /// injection, so clap reports `unexpected argument`, which is exactly the
    /// pre-feature behaviour — but it is still a regression worth catching.
    #[test]
    fn value_taking_flags_matches_the_clap_tree() {
        let mut actual = value_taking_flags();
        actual.sort();
        assert_eq!(
            actual,
            vec![
                "--log-level",
                // #1858: `--mode <MODE>` come o proximo argv.
                "--mode",
                "--model",
                "--provider",
                // #1088: `--resume <SESSION_ID>` tambem come o proximo argv.
                "--resume",
                "--timeout-secs",
                "--url",
                "-m",
                "-p",
                "-u",
            ],
            "value-taking flag set drifted; update cli_args::tests::FLAGS too"
        );
    }

    /// #1434: `whatsapp preset <numero> <preset>` aceita exatamente os quatro
    /// nomes e recusa o resto no proprio parser — nome desconhecido nunca
    /// chega ao motor de mutacao.
    #[test]
    fn whatsapp_preset_so_aceita_os_quatro_nomes() {
        use garraia_gateway::bootstrap::whatsapp_linked_politica::presets::Preset;
        for preset in Preset::ALL {
            let cli = Cli::try_parse_from([
                "garra",
                "whatsapp",
                "preset",
                "+5511999998888",
                preset.nome(),
            ])
            .unwrap_or_else(|e| panic!("`{}` deveria parsear: {e}", preset.nome()));
            match cli.command {
                Commands::WhatsApp {
                    action:
                        Some(WhatsAppCommands::Preset {
                            numero,
                            preset: p,
                            dry_run,
                        }),
                } => {
                    assert_eq!(numero, "+5511999998888");
                    assert_eq!(preset_de(&p), preset);
                    assert!(!dry_run);
                }
                _ => panic!("`whatsapp preset {}` virou outro comando", preset.nome()),
            }
        }
        for nao in ["full", "chat", "chat-only", "owner", ""] {
            assert!(
                Cli::try_parse_from(["garra", "whatsapp", "preset", "+5511999998888", nao])
                    .is_err(),
                "`{nao}` nao devia parsear"
            );
        }
        // `--dry-run` existe, como em `level`/`write`.
        assert!(
            Cli::try_parse_from([
                "garra",
                "whatsapp",
                "preset",
                "+5511999998888",
                "read",
                "--dry-run",
            ])
            .is_ok()
        );
    }

    /// #1434: `access default`, `access groups default` e `access group`
    /// aceitam `<NIVEL>` OU `--preset <NOME>` — exatamente um dos dois, pelo
    /// `ArgGroup`. A forma posicional de sempre continua igual.
    #[test]
    fn preset_e_alternativa_ao_nivel_no_default_e_nos_grupos() {
        use garraia_gateway::bootstrap::whatsapp_linked_politica::presets::Preset;

        const JID: &str = "120363000000000000@g.us";
        let posicional: [&[&str]; 3] = [
            &["garra", "whatsapp", "access", "default", "read"],
            &["garra", "whatsapp", "access", "groups", "default", "full"],
            &["garra", "whatsapp", "access", "group", JID, "read"],
        ];
        for args in posicional {
            assert!(
                Cli::try_parse_from(args).is_ok(),
                "a forma posicional nao pode ter mudado: {args:?}"
            );
        }
        let por_preset: [&[&str]; 3] = [
            &["garra", "whatsapp", "access", "default", "--preset", "read"],
            &[
                "garra", "whatsapp", "access", "groups", "default", "--preset", "full_pod",
            ],
            &[
                "garra",
                "whatsapp",
                "access",
                "group",
                JID,
                "--preset",
                "developer",
            ],
        ];
        for args in por_preset {
            assert!(Cli::try_parse_from(args).is_ok(), "{args:?}");
        }
        let cli =
            Cli::try_parse_from(["garra", "whatsapp", "access", "default", "--preset", "read"])
                .expect("`--preset read` parseia");
        match cli.command {
            Commands::WhatsApp {
                action:
                    Some(WhatsAppCommands::Access {
                        cmd:
                            Some(AccessCommands::Default {
                                nivel,
                                write,
                                preset,
                                ..
                            }),
                        ..
                    }),
            } => {
                assert_eq!(nivel, None);
                assert!(!write);
                assert_eq!(preset.as_deref().map(preset_de), Some(Preset::Read));
            }
            _ => panic!("`access default --preset read` virou outro comando"),
        }
        // Os dois juntos, nenhum dos dois, `--write` com preset e nome
        // desconhecido: recusados pelo proprio parser (exit 2), antes do motor.
        let recusados: [&[&str]; 5] = [
            &[
                "garra", "whatsapp", "access", "default", "read", "--preset", "read",
            ],
            &["garra", "whatsapp", "access", "default"],
            &[
                "garra", "whatsapp", "access", "default", "--preset", "read", "--write",
            ],
            &[
                "garra",
                "whatsapp",
                "access",
                "default",
                "--preset",
                "chat-only",
            ],
            &["garra", "whatsapp", "access", "group", JID],
        ];
        for args in recusados {
            let Err(erro) = Cli::try_parse_from(args) else {
                panic!("{args:?} devia falhar");
            };
            assert_eq!(erro.exit_code(), 2, "{args:?}");
        }
    }

    /// #1301: o REPL interativo (`garra chat`, inclusive via `garra` nu) é a
    /// única superfície cujo stderr não é canal de log e mesmo assim fica
    /// silencioso — nem WARN cru compete com o renderer, porque a falha de
    /// turno já vira `ErrorCard`. `--verbose`/`--debug` continuam valendo.
    #[test]
    fn console_mode_for_command_puts_the_repl_on_quiet() {
        let chat = |args: &[&str]| Cli::try_parse_from(args).expect("chat parses").command;
        // `garra` nu abre o REPL via a injecao do cli_args — o mesmo caminho
        // de `bare_model_flag_parses_as_chat`.
        let argv = cli_args::inject_default_subcommand(
            ["garra"].iter().map(std::ffi::OsString::from).collect(),
            &value_taking_flags()
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
        );
        let bare = Cli::try_parse_from(argv)
            .expect("bare garra parses")
            .command;
        assert_eq!(
            console_mode_for_command(&chat(&["garra", "chat"]), false, false),
            tracing_setup::ConsoleMode::Quiet,
            "REPL default deve silenciar o stderr de tracing (#1301)"
        );
        assert_eq!(
            console_mode_for_command(&bare, false, false),
            tracing_setup::ConsoleMode::Quiet,
            "`garra` nu abre o mesmo REPL"
        );
        assert_eq!(
            console_mode_for_command(&chat(&["garra", "chat"]), false, true),
            tracing_setup::ConsoleMode::Verbose,
        );
        assert_eq!(
            console_mode_for_command(&chat(&["garra", "chat"]), true, false),
            tracing_setup::ConsoleMode::Debug,
        );
    }

    /// Os canais de log do #933 seguem espelhando o arquivo e os one-shot
    /// seguem em Normal (WARN+ no stderr, stdout limpo) — o Quiet é só do
    /// REPL.
    #[test]
    fn log_channels_and_one_shot_commands_keep_their_modes() {
        let start = Cli::try_parse_from(["garra", "start"])
            .expect("start parses")
            .command;
        assert_eq!(
            console_mode_for_command(&start, false, false),
            tracing_setup::ConsoleMode::Debug,
        );
        let ask = Cli::try_parse_from(["garra", "ask", "oi"])
            .expect("ask parses")
            .command;
        assert_eq!(
            console_mode_for_command(&ask, false, false),
            tracing_setup::ConsoleMode::Normal,
        );
    }

    /// End-to-end through clap: the argv rewrite plus the derives must yield
    /// a `Chat` command carrying the model. Guards the whole feature, not
    /// just the scanner in isolation.
    #[test]
    fn bare_model_flag_parses_as_chat() {
        let argv = cli_args::inject_default_subcommand(
            ["garra", "--model", "qwen3.8"]
                .iter()
                .map(std::ffi::OsString::from)
                .collect(),
            &value_taking_flags()
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
        );
        let cli = Cli::try_parse_from(argv).expect("`garra --model qwen3.8` should parse");
        match cli.command {
            Commands::Chat { model, yes, .. } => {
                assert_eq!(model.as_deref(), Some("qwen3.8"));
                assert!(!yes);
            }
            _ => panic!("expected the Chat subcommand"),
        }
    }

    /// #1300: `--resume` sem valor (e `--resume latest`) vira o alvo da
    /// ultima atividade, e o id explicito continua sendo adotado como veio.
    #[test]
    fn resume_sem_valor_vira_latest_e_com_valor_mantem_o_id() {
        let cli = Cli::try_parse_from(["garra", "chat", "--resume"]).expect("bare --resume");
        match cli.command {
            Commands::Chat { resume, .. } => {
                assert_eq!(resume.as_deref(), Some("latest"), "bare --resume");
            }
            _ => panic!("expected the Chat subcommand"),
        }
        let cli =
            Cli::try_parse_from(["garra", "chat", "--resume", "latest"]).expect("latest valor");
        match cli.command {
            Commands::Chat { resume, .. } => {
                assert_eq!(resume.as_deref(), Some("latest"));
            }
            _ => panic!("expected the Chat subcommand"),
        }
        let cli = Cli::try_parse_from(["garra", "chat", "--resume", "cli-abc"]).expect("id");
        match cli.command {
            Commands::Chat { resume, .. } => {
                assert_eq!(resume.as_deref(), Some("cli-abc"));
            }
            _ => panic!("expected the Chat subcommand"),
        }
    }

    /// #1751: sem a flag, `--timeout-secs` nao tem default — o turno roda sem
    /// teto de parede. Antes o clap injetava 120 aqui, cortando turnos longos.
    #[test]
    fn chat_sem_timeout_secs_parseia_como_none() {
        let cli = Cli::try_parse_from(["garra", "chat"]).expect("`garra chat` parses");
        match cli.command {
            Commands::Chat { timeout_secs, .. } => {
                assert_eq!(timeout_secs, None, "sem a flag nao ha teto de parede");
            }
            _ => panic!("expected the Chat subcommand"),
        }
        let cli =
            Cli::try_parse_from(["garra", "chat", "--timeout-secs", "300"]).expect("com a flag");
        match cli.command {
            Commands::Chat { timeout_secs, .. } => {
                assert_eq!(timeout_secs, Some(300), "a flag ainda e aceita");
            }
            _ => panic!("expected the Chat subcommand"),
        }
    }

    /// #1751: a faixa [1, 600] continua valendo quando a flag e dada — `0` e
    /// recusado no parser, nunca vira "sem teto" por engano.
    #[test]
    fn chat_timeout_secs_zero_e_recusado() {
        assert!(
            Cli::try_parse_from(["garra", "chat", "--timeout-secs", "0"]).is_err(),
            "0 esta fora da faixa [1, 600]"
        );
    }

    /// #1858 fatia 2: `--yolo` e o alias longo `--dangerously-skip-permissions`
    /// ligam o nivel `never-confirm` da sessao — opt-in explicito, nunca o
    /// default (`garra chat` nu segue com `yolo: false`).
    #[test]
    fn chat_yolo_e_dangerously_skip_permissions_ativam_a_flag() {
        let sem_flag = Cli::try_parse_from(["garra", "chat"]).expect("chat nu parses");
        match sem_flag.command {
            Commands::Chat { yolo, .. } => {
                assert!(!yolo, "sem a flag o modo de aprovacao nao muda");
            }
            _ => panic!("expected the Chat subcommand"),
        }
        for flag in ["--yolo", "--dangerously-skip-permissions"] {
            let cli = Cli::try_parse_from(["garra", "chat", flag]).expect("a flag tem de parsear");
            match cli.command {
                Commands::Chat { yolo, .. } => {
                    assert!(yolo, "{flag} deve ativar o never-confirm");
                }
                _ => panic!("expected the Chat subcommand"),
            }
        }
    }

    /// The `garra desktop` surface is a script contract (#1181, M1), so pin
    /// it through clap and not only through `desktop::run`. Both flags are
    /// booleans on purpose: a value-taking flag here would also have to be
    /// added to `value_taking_flags`, changing how bare `garra --model …` is
    /// rewritten — see the drift test above.
    #[test]
    fn desktop_subcommand_parses_its_flags() {
        let bare = Cli::try_parse_from(["garra", "desktop"]).expect("`garra desktop` parses");
        assert!(matches!(
            bare.command,
            Commands::Desktop {
                status: false,
                no_launch: false
            }
        ));

        let status =
            Cli::try_parse_from(["garra", "desktop", "--status"]).expect("`--status` parses");
        assert!(matches!(
            status.command,
            Commands::Desktop { status: true, .. }
        ));

        let no_launch =
            Cli::try_parse_from(["garra", "desktop", "--no-launch"]).expect("`--no-launch` parses");
        assert!(matches!(
            no_launch.command,
            Commands::Desktop {
                no_launch: true,
                ..
            }
        ));
    }

    #[test]
    fn test_validate_plugin_path() {
        // Valid paths
        assert!(validate_plugin_path("foo").is_ok());
        assert!(validate_plugin_path("foo/bar").is_ok());
        assert!(validate_plugin_path("foo\\bar").is_ok());
        assert!(validate_plugin_path("/absolute/path").is_ok());
        assert!(validate_plugin_path("C:\\Windows\\System32").is_ok());

        // Invalid paths
        assert!(validate_plugin_path("").is_err());
        assert!(validate_plugin_path("   ").is_err());
    }

    /// GAR-603 — Runpod LB Serverless sets `PORT` and `HOST` env vars at
    /// container start. `garra start` must honor them when no explicit
    /// `--port` / `--host` flag is passed, with the CLI flag winning if
    /// both are present, and falling back to clap defaults otherwise.
    ///
    /// Serialized because the test mutates process env vars; any future
    /// env-mutating test in this binary should also carry `#[serial]`.
    #[test]
    #[serial]
    fn start_subcommand_honors_port_and_host_env_with_cli_flag_precedence() {
        // Helper — extract host+port from a Start subcommand parse result.
        fn parsed(args: &[&str]) -> (String, u16) {
            let cli = Cli::try_parse_from(args).expect("parse should succeed");
            match cli.command {
                Commands::Start { host, port, .. } => (host, port),
                _ => panic!("expected Start subcommand"),
            }
        }

        // Case A: env vars set, no CLI flags → env wins over clap defaults.
        // SAFETY: env mutation is racy across threads; #[serial] above plus
        // the unique var names mitigate. Cleanup at end of test.
        unsafe {
            std::env::set_var("PORT", "4000");
            std::env::set_var("HOST", "0.0.0.0");
        }
        let (host, port) = parsed(&["garra", "start"]);
        assert_eq!(port, 4000, "PORT env must override default 3888");
        assert_eq!(host, "0.0.0.0", "HOST env must override default 127.0.0.1");

        // Case B: env vars set AND CLI flags passed → CLI flags win.
        let (host, port) = parsed(&["garra", "start", "--port", "5000", "--host", "1.2.3.4"]);
        assert_eq!(port, 5000, "explicit --port must beat PORT env");
        assert_eq!(host, "1.2.3.4", "explicit --host must beat HOST env");

        // Case C: no env, no flags → clap defaults restored (host=127.0.0.1,
        // port=3888). Confirms env unset is honored, not cached.
        unsafe {
            std::env::remove_var("PORT");
            std::env::remove_var("HOST");
        }
        let (host, port) = parsed(&["garra", "start"]);
        assert_eq!(port, 3888, "fallback default port must be 3888");
        assert_eq!(host, "127.0.0.1", "fallback default host must be 127.0.0.1");
    }

    /// #1636: `--exit-with-parent <pid>` parseia para `Some(pid)`, e e `None`
    /// quando ausente. E a flag que a casca do desktop passa ao sidecar.
    #[test]
    fn start_parseia_exit_with_parent() {
        fn parsed(args: &[&str]) -> Option<u32> {
            match Cli::try_parse_from(args).expect("parse").command {
                Commands::Start {
                    exit_with_parent, ..
                } => exit_with_parent,
                _ => panic!("expected Start subcommand"),
            }
        }
        assert_eq!(parsed(&["garra", "start"]), None, "ausente = None");
        assert_eq!(
            parsed(&["garra", "start", "--exit-with-parent", "4242"]),
            Some(4242)
        );

        // `conflicts_with = "daemon"`: `-d` + a flag e erro de uso, nao um
        // no-op silencioso (vigiar um daemon destacado nao faz sentido).
        assert!(
            Cli::try_parse_from(["garra", "start", "-d", "--exit-with-parent", "4242"]).is_err(),
            "--exit-with-parent com -d deve falhar no parse"
        );
    }

    /// L1 (smoke da v0.4.4): o descritor que o daemon herda como
    /// stdout/stderr nao pode truncar o log nem escrever no proprio offset.
    /// O `tracing` escreve pelo SEU descritor (append, `rolling::never`); uma
    /// escrita crua pelo herdado (panic, `eprintln!`, filho com stderr
    /// herdado) tem de ir para o fim, depois dele, sem apagar a execucao
    /// anterior. Com `File::create` a execucao anterior sumia e a escrita
    /// crua caia no offset 0, por cima da linha do tracing.
    #[cfg(unix)]
    #[test]
    fn log_do_daemon_abre_em_append_sem_truncar_nem_sobrescrever() {
        use std::io::Write as _;
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("garraia.log");
        std::fs::write(&path, "execucao anterior\n").expect("semeia o log");

        let mut herdado = abrir_log_do_daemon(&path).expect("abre o log do daemon");
        let mut do_tracing = std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .expect("descritor do tracing");
        do_tracing
            .write_all(b"linha do tracing\n")
            .expect("tracing escreve");
        herdado
            .write_all(b"escrita crua\n")
            .expect("herdado escreve");

        assert_eq!(
            std::fs::read_to_string(&path).expect("le o log"),
            "execucao anterior\nlinha do tracing\nescrita crua\n"
        );
    }

    /// L2 (smoke da v0.4.4): so os comandos que leem e imprimem ganham
    /// SIGPIPE padrao. O gateway, o `mcp-server` e o REPL nunca — la um leitor
    /// que some nao pode matar o processo —, nem o que muda estado.
    #[test]
    #[serial]
    fn sigpipe_padrao_so_nos_comandos_que_leem_e_imprimem() {
        let cmd = |args: &[&str]| {
            Cli::try_parse_from(args)
                .unwrap_or_else(|e| panic!("{args:?} deveria parsear: {e}"))
                .command
        };
        for args in [
            &["garra", "status"][..],
            &["garra", "about"],
            &["garra", "logs"],
            &["garra", "logs", "-f"],
            &["garra", "logs", "--path"],
            &["garra", "doctor", "--json"],
            &["garra", "runs", "list"],
            &["garra", "config", "check"],
            &["garra", "memory", "stats"],
            &["garra", "memory", "list"],
            &["garra", "memory", "search", "x"],
            &["garra", "mcp", "list"],
            &["garra", "channel", "list"],
            &["garra", "channel", "status", "telegram"],
            &["garra", "skill", "list"],
            &["garra", "skills", "mine", "--sessions-dir", "x"],
            &["garra", "skills", "candidates"],
            &["garra", "skills", "list"],
            &["garra", "glob", "test", "*.rs", "a.rs"],
            &["garra", "whatsapp", "status"],
            &["garra", "whatsapp", "users"],
            &["garra", "whatsapp", "users", "--json"],
            &["garra", "ask", "oi"],
            &["garra", "desktop", "--status"],
            &["garra", "desktop", "--no-launch"],
        ] {
            assert!(
                sigpipe_padrao_para(&cmd(args)),
                "{args:?} so le e imprime: deveria sair em silencio com stdout fechado"
            );
        }
        for args in [
            &["garra", "start"][..],
            &["garra", "start", "-d"],
            &["garra", "restart"],
            &["garra", "restart", "-d"],
            &["garra", "stop"],
            &["garra", "mcp-server"],
            &["garra", "chat"],
            &["garra", "init"],
            &["garra", "update"],
            &["garra", "verify"],
            &["garra", "desktop"],
            &["garra", "whatsapp"],
            &["garra", "whatsapp", "link"],
            &["garra", "mcp", "inspect", "x"],
            &["garra", "memory", "reindex"],
            &["garra", "memory", "compact"],
            &["garra", "memory", "add", "x"],
            &["garra", "config", "set-model", "--model", "m"],
            &["garra", "skill", "install", "u"],
            &["garra", "skill", "remove", "n"],
            &["garra", "whatsapp", "logout"],
            &["garra", "whatsapp", "remove", "+5511999998888"],
            &["garra", "whatsapp", "owner", "+5511999998888"],
            &["garra", "whatsapp", "unowner", "+5511999998888"],
            &["garra", "agents", "status"],
        ] {
            assert!(
                !sigpipe_padrao_para(&cmd(args)),
                "{args:?} roda por tempo indeterminado ou muda estado: SIGPIPE segue ignorado"
            );
        }
    }

    /// A decisao de SIGPIPE e exaustiva ate a folha: o compilador so recusa
    /// um subcomando aninhado novo se o `match` do enum dele nao tiver
    /// curinga. Este teste prende isso: o corpo de `sigpipe_padrao_para` nao
    /// usa `matches!` nem `_ =>`, e cada variante de cada enum de subcomando
    /// (`enum XxxCommands` deste arquivo) aparece la pelo nome — um
    /// `Commands::Channel { .. } => true` deixaria `ChannelCommands::List`
    /// sem nome e falharia aqui.
    #[test]
    fn sigpipe_decide_cada_subcomando_aninhado_pelo_nome() {
        // Fins de linha normalizados: o checkout do Windows e CRLF e o scan
        // procura `"\n}\n"` (#1762).
        let fonte = include_str!("main.rs").replace("\r\n", "\n");
        let inicio = fonte
            .find("fn sigpipe_padrao_para(")
            .expect("sigpipe_padrao_para existe");
        let corpo = &fonte[inicio..];
        let corpo = &corpo[..corpo.find("\n}\n").expect("fim da funcao")];
        assert!(!corpo.contains("matches!"), "matches! esconde variantes");
        assert!(!corpo.contains("_ =>"), "curinga esconde variantes");

        let mut enums = Vec::new();
        let mut variantes = 0;
        for (pos, _) in fonte.match_indices("\nenum ") {
            let resto = &fonte[pos + "\nenum ".len()..];
            let nome: String = resto
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric())
                .collect();
            if nome == "Commands" || !nome.ends_with("Commands") {
                continue;
            }
            let bloco = &resto[..resto.find("\n}\n").expect("fim do enum")];
            for linha in bloco.lines() {
                let Some(v) = linha.strip_prefix("    ") else {
                    continue;
                };
                if !v.starts_with(|c: char| c.is_ascii_uppercase()) {
                    continue;
                }
                let variante: String = v
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric())
                    .collect();
                assert!(
                    corpo.contains(&format!("{nome}::{variante}")),
                    "{nome}::{variante} nao tem decisao de SIGPIPE explicita"
                );
                variantes += 1;
            }
            enums.push(nome);
        }
        for esperado in ["MemoryCommands", "WhatsAppCommands", "RecoveryCommands"] {
            assert!(
                enums.iter().any(|e| e == esperado),
                "varredura nao achou {esperado}: {enums:?}"
            );
        }
        assert!(variantes >= 40, "varredura achou so {variantes} variantes");
    }

    /// #1426 (dogfood em container limpo): o pai do daemon nem sempre colhe
    /// filhos — um container cujo PID 1 e `sleep`, um `docker exec` sem
    /// `--init`. Ai o gateway encerra limpo no SIGTERM, vira zumbi, e
    /// `kill(pid, 0)` continua devolvendo 0: o `stop` esperava 5 s, mandava
    /// SIGKILL e dizia "survived SIGTERM and SIGKILL" de um processo que ja
    /// tinha morrido. Um zumbi nao esta rodando.
    #[cfg(target_os = "linux")]
    #[test]
    fn zumbi_nao_conta_como_processo_rodando() {
        // SAFETY: o filho so chama `_exit`, que e async-signal-safe; o pai
        // nao compartilha nada com ele e o colhe com `waitpid` antes de
        // qualquer assert, para nao deixar zumbi no harness.
        let pid = unsafe { libc::fork() };
        assert!(pid >= 0, "fork falhou");
        if pid == 0 {
            unsafe { libc::_exit(0) };
        }
        // Espera o filho virar zumbi DE FATO (estado `Z` no /proc), sem colher.
        let stat = format!("/proc/{pid}/stat");
        let virou_zumbi = (0..200).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(10));
            std::fs::read_to_string(&stat)
                .ok()
                .and_then(|s| {
                    s.rsplit(')')
                        .next()
                        .map(|depois| depois.trim_start().starts_with('Z'))
                })
                .unwrap_or(false)
        });
        let resultado = is_process_running(pid as u32);
        let mut status = 0;
        unsafe { libc::waitpid(pid, &mut status, 0) };
        assert!(virou_zumbi, "o filho nao virou zumbi em 2 s");
        assert!(!resultado, "zumbi tratado como processo vivo");
    }
}
