use std::sync::Arc;

use axum::http::StatusCode;
use axum::middleware as axum_mw;
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{any, delete, get, post, put};
use axum::{Json, Router};
use tokio::sync::Mutex;

use super::handlers::{self, AdminState};
use super::middleware::{require_admin_auth, require_csrf, security_headers};
use super::recovery::recovery_router;
use super::store::AdminStore;
use crate::rate_limiter::{IpRateLimitState, RateLimiter, rate_limit_layer_by_ip};
use crate::state::SharedState;

/// Build the admin sub-router mounted at `/admin`.
///
/// `encryption_key` is resolved once by the caller via
/// [`handlers::resolve_admin_encryption_key`] and threaded in, rather than
/// derived here: with `kdf.json` absent, each derivation mints a fresh random
/// salt, so a second independent one would produce a different key.
pub fn build_admin_router(
    app_state: SharedState,
    admin_store: Arc<Mutex<AdminStore>>,
    encryption_key: Arc<Vec<u8>>,
) -> Router {
    let admin_state = AdminState {
        store: Arc::clone(&admin_store),
        app_state,
        encryption_key,
    };

    // The password check runs before any credential is known, so login carries
    // the same per-IP limit as recovery, in a bucket of its own: spending one
    // must not lock the operator out of the other.
    let login = post(handlers::login).layer(axum_mw::from_fn_with_state(
        IpRateLimitState::from_env(RateLimiter::auth_limiter()),
        rate_limit_layer_by_ip,
    ));

    let public_routes = Router::new()
        .route("/api/login", login)
        .route("/api/setup", post(handlers::setup))
        .route("/api/setup/status", get(handlers::setup_status))
        .route("/api/about", get(handlers::about))
        .route("/api/themes", get(handlers::list_themes))
        .route("/api/layout", get(handlers::get_layout_preferences))
        .with_state(admin_state.clone());

    // #1122: "esqueci minha senha". Unauthenticated, rate limited, and the
    // code never leaves the host through HTTP — see admin/recovery.rs.
    let recovery_routes = recovery_router(admin_state.clone());

    let auth_routes = Router::new()
        .route("/api/logout", post(handlers::logout))
        .route("/api/me", get(handlers::me))
        // ── Phase 1: User management ──
        .route(
            "/api/users",
            get(handlers::list_users).post(handlers::create_user),
        )
        .route("/api/users/{id}/role", put(handlers::update_user_role))
        .route("/api/users/{id}", delete(handlers::delete_user))
        .route("/api/danger-zone", post(handlers::danger_zone))
        // ── #1120: self-service password rotation ──
        .route("/api/change-password", post(handlers::change_password))
        .route("/api/audit-log", get(handlers::get_audit_log))
        // Phase 7.1: additional audit endpoint alias (canonical path)
        .route("/api/audit", get(handlers::get_audit_log))
        .route("/api/permissions", get(handlers::get_permissions_matrix))
        // ── 2FA do painel (#1121) ──
        .route("/api/2fa/status", get(handlers::totp_status))
        .route("/api/2fa/setup", post(handlers::totp_setup))
        .route("/api/2fa/verify", post(handlers::totp_verify))
        .route("/api/2fa/disable", post(handlers::totp_disable))
        // ── Phase 2: Secrets ──
        .route(
            "/api/secrets",
            get(handlers::list_secrets).post(handlers::set_secret),
        )
        .route("/api/secrets/rotate", post(handlers::rotate_secret))
        .route("/api/secrets/migrate", post(handlers::migrate_secrets))
        .route(
            "/api/secrets/{provider}/{key_name}",
            delete(handlers::delete_secret),
        )
        .route(
            "/api/secrets/{provider}/{key_name}/test",
            get(handlers::test_secret),
        )
        .route(
            "/api/secrets/{id}/versions",
            get(handlers::list_secret_versions),
        )
        // ── Phase 3: Providers ──
        .route("/api/providers", get(handlers::admin_list_providers))
        .route(
            "/api/providers/overrides",
            get(handlers::list_provider_overrides).post(handlers::set_provider_override),
        )
        .route(
            "/api/providers/{id}/settings",
            put(handlers::update_provider_settings),
        )
        .route("/api/providers/{id}/health", get(handlers::provider_health))
        .route(
            "/api/providers/{id}/enable",
            post(handlers::enable_provider),
        )
        .route(
            "/api/providers/{id}/disable",
            post(handlers::disable_provider),
        )
        .route(
            "/api/providers/{id}/failover",
            get(handlers::provider_failover),
        )
        // ── Phase 4: Config ──
        .route(
            "/api/config",
            get(handlers::get_config).post(handlers::save_config),
        )
        .route("/api/config/apply", post(handlers::apply_config))
        .route("/api/config/versions", get(handlers::list_config_versions))
        .route(
            "/api/config/versions/{version}",
            get(handlers::get_config_version),
        )
        .route(
            "/api/config/rollback/{version}",
            post(handlers::rollback_config),
        )
        .route(
            "/api/config/flags",
            get(handlers::get_flags).put(handlers::update_flags),
        )
        .route("/api/config/ports", get(handlers::get_ports))
        .route("/api/config/export", get(handlers::export_config))
        .route("/api/config/import", post(handlers::import_config))
        // ── GAR-264: Glob settings ──
        .route("/api/config/glob", get(handlers::admin_glob_config))
        .route("/api/config/glob/test", post(handlers::admin_glob_test))
        // ── Phase 5: Memory ──
        .route("/api/memory", get(handlers::admin_memory_browse))
        .route("/api/memory/clear", post(handlers::admin_memory_clear))
        .route("/api/memory/export", post(handlers::admin_memory_export))
        .route("/api/memory/health", get(handlers::admin_memory_health))
        .route("/api/memory/{id}", delete(handlers::admin_memory_delete))
        // ── Phase 5: Tools ──
        .route("/api/tools", get(handlers::admin_list_tools))
        // ── Phase 5: Channels & Sessions ──
        .route("/api/channels", get(handlers::admin_list_channels))
        // #1381: o registro de capacidades (Tools/Read).
        .route(
            "/api/capabilities",
            get(super::capabilities::admin_capabilities),
        )
        // #1433: a visao global de agentes e permissoes — principais e suas
        // capacidades efetivas por canal, pelo mesmo motor da politica
        // (Channels/Read, a mesma guarda da pagina WhatsApp Access). NAO e o
        // `/api/permissions` (matriz RBAC do painel).
        .route(
            "/api/permissions/overview",
            get(super::permissions_overview::admin_permissions_overview),
        )
        // #1420: o "Test WhatsApp" do console — o MESMO motor do `garraia
        // doctor whatsapp`, colhido em processo (Channels/Read; viewer le).
        .route(
            "/api/whatsapp/doctor",
            get(super::whatsapp_doctor::admin_whatsapp_doctor),
        )
        // ADR 0025 (#1402): a politica de acesso do WhatsApp pessoal, pelo
        // mesmo motor da CLI; leitura com Channels/Read, mutacao com
        // Channels/Write (o layer de CSRF cobre o POST).
        .route(
            "/api/whatsapp/access",
            get(super::whatsapp_access::admin_whatsapp_access)
                .post(super::whatsapp_access::admin_whatsapp_access_mutate),
        )
        .route(
            "/api/whatsapp/access/audit",
            get(super::whatsapp_access::admin_whatsapp_access_audit),
        )
        // #1435: exportar/importar a politica sem segredo. Export com
        // Channels/Read; import com Channels/Update (o layer de CSRF cobre o
        // POST).
        .route(
            "/api/whatsapp/access/export",
            get(super::whatsapp_access::admin_whatsapp_access_export),
        )
        .route(
            "/api/whatsapp/access/import",
            post(super::whatsapp_access::admin_whatsapp_access_import),
        )
        // #1422: o reset das mensagens recusadas (contadores em memoria).
        .route(
            "/api/whatsapp/access/rejections/reset",
            post(super::whatsapp_access::admin_whatsapp_access_rejections_reset),
        )
        .route("/api/sessions", get(handlers::admin_list_sessions))
        .route(
            "/api/sessions/{id}",
            delete(handlers::admin_disconnect_session),
        )
        // #1462: a leitura de qualquer sessao e do operador, com cookie e
        // `manage_sessions`; a rota de cliente so alcanca as locais.
        .route(
            "/api/sessions/{id}/history",
            get(handlers::admin_session_history),
        )
        // ── Phase 6: Observability ──
        .route("/api/logs", get(handlers::admin_logs))
        .route("/api/metrics", get(handlers::admin_metrics))
        .route("/api/metrics/prometheus", get(handlers::admin_prometheus))
        .route("/api/alerts", get(handlers::admin_alerts))
        // ── MCP server management ──
        .route(
            "/api/mcp",
            get(handlers::admin_list_mcp).post(handlers::admin_create_mcp),
        )
        .route("/api/mcp/{id}", delete(handlers::admin_delete_mcp))
        .route("/api/mcp/{id}/restart", post(handlers::admin_restart_mcp))
        // ── Agent templates (system prompts / named agents from config) ──
        .route("/api/templates", get(handlers::list_templates))
        // ── Phase 6: MCP Templates (GAR-296/297) ──
        .route(
            "/api/mcp/templates",
            get(handlers::list_mcp_templates).post(handlers::save_mcp_template),
        )
        .route(
            "/api/mcp/templates/{id}",
            delete(handlers::delete_mcp_template),
        )
        .layer(axum_mw::from_fn(require_csrf))
        .layer(axum_mw::from_fn(require_admin_auth))
        .layer(axum::Extension(admin_store))
        .with_state(admin_state);

    Router::new()
        .merge(public_routes)
        .merge(recovery_routes)
        .merge(auth_routes)
        .layer(axum_mw::from_fn(security_headers))
}

/// What everything under `/admin/` answers when the boot could not resolve a
/// usable admin master key (#1992). The gateway is up; only the panel is not.
/// `/admin` itself is a top-level route in `router.rs` and answers through
/// [`admin_unavailable`] too.
///
/// Every path and method gets the same body, and it says nothing about *why*:
/// the reason went to the log at boot, and these routes are reachable without
/// a session.
pub fn build_admin_unavailable_router() -> Router {
    Router::new()
        .route("/{*resto}", any(admin_unavailable))
        .layer(axum_mw::from_fn(security_headers))
}

/// 503 for the admin panel while the master key is unavailable (#1992).
pub async fn admin_unavailable() -> Response {
    (
        StatusCode::SERVICE_UNAVAILABLE,
        Json(serde_json::json!({
            "error": "admin_unavailable",
            "message": "The admin console is disabled: the admin master key could not be \
                        resolved without risking the stored secrets. The rest of the \
                        gateway is running. See the gateway log and docs/security.md \
                        (\"Admin console answering 503\").",
        })),
    )
        .into_response()
}

/// Serve the admin SPA. Called both from nested router (/) and top-level (/admin).
pub async fn admin_page_handler() -> Html<String> {
    admin_page().await
}

async fn admin_page() -> Html<String> {
    if let Ok(content) = std::fs::read_to_string("crates/garraia-gateway/src/admin.html") {
        return Html(content);
    }
    Html(include_str!("../admin.html").to_string())
}
