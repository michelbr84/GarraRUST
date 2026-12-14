pub mod a2a;
pub mod account_purge_worker;
pub mod admin;
pub mod agent_router;
/// #1615 — o núcleo do `garra_agent` (agente completo, one-shot), compartilhado
/// pelo stdio da CLI e pela ponte MCP HTTP. Sem feature: o stdio não tem.
pub mod agente_mcp;
pub mod anthropic_api;
pub mod api;
pub mod approval_scope;
pub(crate) mod auth_common;
pub mod auth_metrics;
pub mod auth_routes;
pub mod billing;
pub mod bootstrap;
pub mod capabilities;
/// ADR 0025 / #1381: o registro de capacidades do runtime — uma visao so para
/// `garra_status`, `/api/diagnostics` e o console.
pub mod capacidades_registro;
pub mod channel_send;
pub(crate) mod channels_view;
pub mod chatgpt_handler;
pub mod cluster;
pub mod commands;
pub mod context_summarizer;
pub mod diagnostics_handler;
pub(crate) mod entrega_agendada;
pub mod erro_http;
pub mod externalization;
pub mod gateway_auth;
pub mod health;
/// HSTS (`Strict-Transport-Security`) nas respostas do router (#1895).
pub mod hsts;
pub mod learning_auth;
pub mod learning_handler;
pub mod logs_handler;
pub mod mcp;
/// #1513 — o gateway como servidor MCP em `POST /mcp` (Streamable HTTP).
///
/// Nao confundir com [`mcp`], que e a direcao oposta: aquele e o registry dos
/// servidores MCP que este gateway **consome**.
#[cfg(feature = "mcp-http-server")]
pub mod mcp_http;
pub mod mcp_marketplace;
pub mod memory_gauge_worker;
pub mod memory_handler;
pub mod memory_retention_worker;
pub mod metrics_auth;
pub mod metrics_exporter;
pub mod mobile_auth;
pub mod mobile_chat;
pub mod oauth;
pub mod observability;
pub mod openai_api;
pub mod openai_models;
pub mod openclaw_handler;
pub mod origin_guard;
pub mod parrot_ws;
pub mod path_validation;
pub mod plugins_handler;
pub mod project_root;
pub mod projects_handler;
/// #1379: o projeto ativo por sessao (persistido) e os comandos de barra por principal.
pub mod projetos_da_sessao;
/// #1910: a prova do dono do canal e do TURNO (escopo imutavel), nunca da sessao.
pub(crate) mod prova_do_dono;
pub mod push_channels;
pub mod rate_limiter;
pub mod resposta_turno;
pub mod rest_v1;
pub mod router;
pub mod runs_handler;
pub mod runs_retention_worker;
pub mod server;
pub mod session_auth;
pub mod settings_handler;
/// #2092: grava a evidencia do teste de conversa que o canal observou.
pub mod setup_observa;
pub mod skills_handler;
pub mod skins_handler;
pub mod slash_commands;
pub mod state;
pub mod stats_handler;
pub(crate) mod tarefa_agendada;
pub mod tasks_recurrence_worker;
pub mod tools;
pub mod totp;
pub mod uploads_worker;
pub mod uploads_worker_util;
pub mod voice_chat;
pub mod voice_handler;
pub mod ws;

pub use server::GatewayServer;

#[cfg(feature = "telemetry")]
pub use garraia_telemetry;
