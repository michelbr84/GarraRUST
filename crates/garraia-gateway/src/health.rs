//! Centralized health check module for all GarraIA providers and services.
//!
//! Provides:
//! - `HealthStatus` — result of a single health check
//! - `HealthCheckable` — trait for any service that can be health-checked
//! - `run_all_checks()` — execute all registered checks
//! - `format_boot_table()` — pretty terminal output at startup
//! - `spawn_periodic_checks()` — background task for continuous monitoring
//! - `health_handler()` — axum GET /api/health endpoint

use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::Json;
use axum::extract::State;
use garraia_agents::RecusaDeCredencial;
use serde::Serialize;
use tokio::sync::RwLock;
use tracing::{info, warn};

use crate::state::SharedState;

// ─── Types ─────────────────────────────────────────────────────────────────

/// Result of a single health check.
#[derive(Debug, Clone, Serialize)]
pub struct HealthStatus {
    pub name: String,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latency_ms: Option<u128>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Aggregate health response for the `/api/health` endpoint.
///
/// Plan 0118 / PR-5 extends the original `{status, checks}` shape with the
/// fields the web-console Dashboard consumes (`version`, `gateway_url`,
/// `uptime_secs`, `active_sessions`, `provider`, `model`, `channels`,
/// `warnings`). `checks` is retained for back-compat with any operator
/// scripts that already parsed it.
///
/// Secret-free by construction: nothing in the response derives from
/// `state.config.gateway.api_key` or any provider API key.
#[derive(Debug, Clone, Serialize)]
pub struct HealthResponse {
    /// Overall status: "healthy", "degraded", or "unhealthy"
    pub status: String,
    /// Gateway binary version (`CARGO_PKG_VERSION` at build time).
    pub version: &'static str,
    /// Effective listener URL (`http(s)://host:port`).
    pub gateway_url: String,
    /// Seconds since process boot.
    pub uptime_secs: u64,
    /// Number of in-memory sessions (DashMap entry count).
    pub active_sessions: usize,
    /// Default LLM provider id, if one is configured.
    pub provider: Option<String>,
    /// Configured model on the default provider, if any.
    pub model: Option<String>,
    /// Live channel registry list.
    pub channels: Vec<String>,
    /// Human-readable warnings derived from failed `checks`.
    pub warnings: Vec<String>,
    /// Identidade da instalacao carregada no boot (`<config_dir>/instalacao.id`).
    ///
    /// #2085 S02: e o fato que so o processo vivo pode dar para a conferencia
    /// pos-restart ([`garraia_desktop_core::instalacao::conferencia_execucao`]).
    /// Ausente quando a instalacao nao tinha identidade legivel quando este
    /// processo subiu — ausente nunca e "igual ao esperado". Nao e segredo:
    /// o id vem do arquivo de identidade, nao de credencial nenhuma.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instalacao_id: Option<String>,
    /// Per-check results (preserved for back-compat).
    pub checks: Vec<HealthStatus>,
}

/// Cached health check results, updated periodically by the background task.
pub type HealthCache = Arc<RwLock<Vec<HealthStatus>>>;

/// Create a new empty health cache.
pub fn new_health_cache() -> HealthCache {
    Arc::new(RwLock::new(Vec::new()))
}

// ─── Health Check Implementations ──────────────────────────────────────────

/// Política SSRF dos health checks.
///
/// `AllowPrivate` porque os alvos legítimos daqui são majoritariamente locais —
/// Ollama em `localhost:11434`, whisper, TTS self-hosted. O que continua
/// bloqueado é o que nunca é alvo legítimo: link-local (`169.254.169.254`, o
/// metadata de instância em nuvem e o prêmio de maior valor num SSRF),
/// CGNAT, multicast e o endereço unspecified. Ver `IpScope::AllowPrivate`.
///
/// `http` além de `https` porque um Ollama de LAN em texto claro é escolha
/// legítima do operador.
fn health_url_policy(timeout_secs: u64) -> garraia_common::ssrf::UrlPolicy {
    garraia_common::ssrf::UrlPolicy::http_public(
        Duration::from_secs(timeout_secs),
        "garraia-health/1.0",
    )
    .with_ip_scope(garraia_common::ssrf::IpScope::AllowPrivate)
}

/// Check an HTTP endpoint's health by hitting a URL and measuring latency.
///
/// ## Por que passa pelo guard de SSRF
///
/// Hoje as URLs daqui vêm da config do operador (`llm.*.base_url`,
/// `voice.*_endpoint`), carregada no boot — **não** há caminho de request que
/// as altere: `PATCH /api/settings` é dry-run (`settings_handler.rs`, plan
/// 0121a é que vai persistir) e `PUT /admin/api/providers/{id}/settings` exige
/// `AuthenticatedAdmin` + `Permission::Providers/Update` e nem persiste o
/// `base_url`. Ou seja: **não é SSRF vivo em 2026-08-29**.
///
/// O guard entra porque a forma de oráculo já está montada e é o pior tipo:
/// `/api/health` é auth-free e devolve **latência e o texto do erro**, que é
/// leitura completa do resultado da requisição. No dia em que o plan 0121a
/// persistir o `PATCH /api/settings`, este call site vira SSRF explorável sem
/// que ninguém precise tocar neste arquivo — e sem o guard ninguém repararia.
/// Guardar agora custa uma função; guardar depois custa um incidente.
async fn check_http(name: &str, url: &str, timeout_secs: u64) -> HealthStatus {
    let policy = health_url_policy(timeout_secs);

    let vetted = match garraia_common::ssrf::vet_url(url, &policy) {
        Ok(v) => v,
        Err(e) => {
            // Sem latência: nada foi para a rede, e reportar um tempo aqui
            // daria ao chamador um sinal que não existe.
            warn!(check = %name, "health check recusado pelo guard de SSRF: {e}");
            return HealthStatus {
                name: name.to_string(),
                ok: false,
                latency_ms: None,
                error: Some(format!("blocked by SSRF guard: {e}")),
            };
        }
    };

    let client = match garraia_common::ssrf::pinned_client(&vetted, &policy) {
        Ok(c) => c,
        Err(e) => {
            warn!(check = %name, "falha ao construir client pinado: {e}");
            return HealthStatus {
                name: name.to_string(),
                ok: false,
                latency_ms: None,
                error: Some(format!("client build failed: {e}")),
            };
        }
    };

    let start = Instant::now();
    match client.get(vetted.url.clone()).send().await {
        Ok(resp) => {
            let latency = start.elapsed().as_millis();
            if resp.status().is_success()
                || resp.status().as_u16() == 405
                || resp.status().as_u16() == 406
            {
                // 405/406 = endpoint exists but wrong method — still reachable
                HealthStatus {
                    name: name.to_string(),
                    ok: true,
                    latency_ms: Some(latency),
                    error: None,
                }
            } else {
                HealthStatus {
                    name: name.to_string(),
                    ok: false,
                    latency_ms: Some(latency),
                    error: Some(format!("HTTP {}", resp.status())),
                }
            }
        }
        Err(e) => {
            let latency = start.elapsed().as_millis();
            HealthStatus {
                name: name.to_string(),
                ok: false,
                latency_ms: Some(latency),
                error: Some(format!("{e}")),
            }
        }
    }
}

/// A mesma checagem do [`check_http`], mas sobre uma lista de URLs: para na
/// primeira que responder OK e só reporta falha depois de todas falharem.
///
/// Existe por causa do #1538: o `tts-chatterbox` sondava só a raiz, e num app
/// Gradio em que a raiz não serve 2xx o operador via `❌` com o servidor de pé.
/// O erro reportado acumula o que cada rota respondeu, para que "nada
/// escutando" e "de pé na rota errada" deixem de ser a mesma linha. A ordem
/// espelha a de `ChatterboxClient::ROTAS_DE_SAUDE` de propósito: as duas
/// sondas do mesmo serviço não podem discordar.
async fn check_http_qualquer(name: &str, urls: &[String], timeout_secs: u64) -> HealthStatus {
    let mut ultima = None;
    let mut motivos = Vec::with_capacity(urls.len());

    for url in urls {
        let status = check_http(name, url, timeout_secs).await;
        if status.ok {
            return status;
        }
        motivos.push(format!(
            "{url} -> {}",
            status.error.as_deref().unwrap_or("failed")
        ));
        ultima = Some(status);
    }

    match ultima {
        Some(status) => HealthStatus {
            error: Some(motivos.join("; ")),
            ..status
        },
        // Lista vazia: não é estado alcançável pelos call sites, e inventar
        // um `ok: true` aqui reportaria saúde que ninguém mediu.
        None => HealthStatus {
            name: name.to_string(),
            ok: false,
            latency_ms: None,
            error: Some("no health URL to probe".to_string()),
        },
    }
}

/// Run health checks for all known providers and services.
///
/// Checks are run concurrently for speed.
pub async fn run_all_checks(state: &SharedState) -> Vec<HealthStatus> {
    let timeout = state.config.timeouts.health.default_secs;
    let mut handles = Vec::new();

    // Check each LLM provider
    for (name, llm_config) in &state.config.llm {
        let name = name.clone();
        let provider = llm_config.provider.clone();
        let base_url = llm_config.base_url.clone();

        // One key-presence check for every provider, using the same
        // vault -> config -> env chain the boot path uses. Previously this was
        // duplicated per provider as `api_key.is_some() || env::var(..).is_ok()`,
        // which ignored the credential vault entirely — so a provider the
        // gateway had successfully loaded out of the vault was reported here as
        // "no API key configured". Keyless providers (`ollama`) always resolve.
        if !garraia_config::resolve_provider_key_source(&provider, llm_config.api_key.as_deref())
            .is_resolved()
        {
            handles.push(tokio::spawn(async move {
                HealthStatus {
                    name,
                    ok: false,
                    latency_ms: None,
                    error: Some("no API key configured".to_string()),
                }
            }));
            continue;
        }

        let check_url = match provider.as_str() {
            "ollama" => {
                let base = base_url.unwrap_or_else(|| "http://localhost:11434".to_string());
                Some(format!("{}/api/tags", base))
            }
            "openrouter" => Some("https://openrouter.ai/api/v1/models".to_string()),
            "openai" => {
                let base = base_url.unwrap_or_else(|| "https://api.openai.com".to_string());
                let base = base.trim_end_matches('/');
                // Avoid /v1/v1/models when base_url already ends with /v1
                let health_url = if base.ends_with("/v1") {
                    format!("{}/models", base)
                } else {
                    format!("{}/v1/models", base)
                };
                Some(health_url)
            }
            "anthropic" => {
                // Anthropic doesn't have a simple health endpoint, skip HTTP check
                handles.push(tokio::spawn(async move {
                    HealthStatus {
                        name,
                        ok: true,
                        latency_ms: None,
                        error: None,
                    }
                }));
                continue;
            }
            _ => None,
        };

        if let Some(url) = check_url {
            let t = timeout;
            handles.push(tokio::spawn(
                async move { check_http(&name, &url, t).await },
            ));
        }
    }

    // Check voice services only if voice is enabled
    if state.config.voice.enabled {
        let provider = state.config.voice.tts_provider.clone();

        // Check the active TTS provider endpoint
        if state.voice_client.is_some() {
            // Sem a barra final: as rotas da cadeia já começam com `/`, e um
            // `http://host//config` não é a mesma rota que `/config`.
            let endpoint = state
                .config
                .voice
                .tts_endpoint
                .trim_end_matches('/')
                .to_string();
            let t = timeout;
            let check_name = format!("tts-{}", provider);
            // LM Studio uses /v1/models; Chatterbox/Gradio precisa da mesma
            // cadeia de rotas do cliente (#1538); o resto responde na raiz.
            let health_urls: Vec<String> = match provider.as_str() {
                "lmstudio" => vec![format!("{}/v1/models", endpoint)],
                "hibiki" => vec![format!("{}/", endpoint)],
                _ => garraia_voice::ChatterboxClient::ROTAS_DE_SAUDE
                    .iter()
                    .map(|rota| format!("{endpoint}{rota}"))
                    .collect(),
            };
            handles.push(tokio::spawn(async move {
                check_http_qualquer(&check_name, &health_urls, t).await
            }));
        }

        // Check STT if stt_endpoint differs from tts_endpoint (separate service)
        let stt_endpoint = state.config.voice.stt_endpoint.clone();
        let tts_endpoint = state.config.voice.tts_endpoint.clone();
        if state.stt_client.is_some() && stt_endpoint != tts_endpoint {
            let t = timeout;
            // whisper.cpp server responds on root /, standalone whisper uses /health
            let health_url = format!("{}/", stt_endpoint);
            handles.push(tokio::spawn(async move {
                check_http("whisper-stt", &health_url, t).await
            }));
        }

        // Check Hibiki only if it's the active TTS provider
        if provider == "hibiki" {
            let hibiki_endpoint = state.config.voice.hibiki_endpoint.clone();
            let t = timeout;
            handles.push(tokio::spawn(async move {
                check_http("hibiki-tts", &format!("{}/", hibiki_endpoint), t).await
            }));
        }
    }

    // Collect all results
    let mut results = Vec::new();
    for handle in handles {
        match handle.await {
            Ok(status) => results.push(status),
            Err(e) => results.push(HealthStatus {
                name: "unknown".to_string(),
                ok: false,
                latency_ms: None,
                error: Some(format!("task panicked: {e}")),
            }),
        }
    }

    results
}

// ─── #1743: credencial recusada nos turnos ─────────────────────────────────

/// Sobrepoe aos checks sondados a ultima recusa de credencial (401/403) que o
/// runtime observou em cada provider (#1743).
///
/// A sonda do `/api/health` nao leva credencial: `GET /models` do OpenRouter
/// e rota publica e responde 200 com a chave morta, e a Anthropic nem e
/// sondada. Quem recebe o 401 e o turno — e ele anota no runtime
/// (`AgentRuntime::recusas_de_credencial`). Aqui o check daquele provider
/// vira `ok: false` com o motivo e a hora (UTC, ISO 8601 com `Z`); se a sonda
/// tambem falhou, o erro dela fica atras, para nao sumir. Um provider
/// recusado que nao tem check (tipo sem sonda) ganha um, porque a recusa foi
/// observada de verdade. Expira sozinho: um turno que passa limpa a anotacao
/// no runtime e o check volta ao que a sonda diz.
pub fn aplicar_recusas_de_credencial(
    mut checks: Vec<HealthStatus>,
    recusas: &[RecusaDeCredencial],
) -> Vec<HealthStatus> {
    for recusa in recusas {
        let motivo = motivo_da_recusa(recusa);
        match checks.iter_mut().find(|c| c.name == recusa.provider) {
            Some(check) => {
                check.ok = false;
                check.error = Some(match check.error.take() {
                    Some(sonda) => format!("{motivo}; sonda: {sonda}"),
                    None => motivo,
                });
            }
            None => checks.push(HealthStatus {
                name: recusa.provider.clone(),
                ok: false,
                latency_ms: None,
                error: Some(motivo),
            }),
        }
    }
    checks
}

/// `credencial recusada (401) em 2026-10-28T19:05:12Z` — e, a partir da
/// segunda recusa seguida, quantas foram. Conta **chamadas** ao provider,
/// nao turnos de conversa: um turno pode fazer mais de uma (extracao de
/// memoria, segunda passada de ferramentas), e cada uma recusada conta. Hora
/// em UTC com `Z`, como todo timestamp de API deste repo. So status e hora:
/// o corpo do 401 nao entra aqui porque `/api/health` e auth-free e ele pode
/// carregar o prefixo da propria chave.
fn motivo_da_recusa(recusa: &RecusaDeCredencial) -> String {
    let quando = chrono::DateTime::<chrono::Utc>::from(recusa.quando)
        .to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let seguidas = if recusa.seguidas > 1 {
        format!(" ({} recusas seguidas)", recusa.seguidas)
    } else {
        String::new()
    };
    format!(
        "credencial recusada ({}) em {quando}{seguidas}",
        recusa.status
    )
}

// ─── Boot Table ────────────────────────────────────────────────────────────

/// Format health check results as a pretty terminal table for boot logs.
pub fn format_boot_table(results: &[HealthStatus]) {
    info!("╔══════════════════════════════════════════╗");
    info!("║       Provider Health Status             ║");
    info!("╠══════════════════════════════════════════╣");

    for r in results {
        let icon = if r.ok { "✅" } else { "❌" };
        let latency = r.latency_ms.map(|ms| format!("{ms}ms")).unwrap_or_default();
        let detail = if let Some(err) = &r.error {
            err.clone()
        } else {
            latency
        };

        info!(
            "║  {icon} {name:<16} {detail:<20} ║",
            name = r.name,
            detail = detail,
        );
    }

    let healthy = results.iter().filter(|r| r.ok).count();
    let total = results.len();
    let overall = if healthy == total {
        "healthy"
    } else if healthy > 0 {
        "degraded"
    } else {
        "unhealthy"
    };

    info!("╠══════════════════════════════════════════╣");
    info!("║  Status: {overall:<10} ({healthy}/{total} online)        ║",);
    info!("╚══════════════════════════════════════════╝");
}

// ─── Background Periodic Checks ────────────────────────────────────────────

/// Spawn a background task that periodically runs health checks and updates
/// the shared cache. Runs every 60 seconds.
pub fn spawn_periodic_checks(state: SharedState, cache: HealthCache) {
    tokio::spawn(async move {
        let interval = Duration::from_secs(60);
        loop {
            tokio::time::sleep(interval).await;
            let results = run_all_checks(&state).await;

            // Log any status changes
            let prev = cache.read().await;
            for r in &results {
                if let Some(old) = prev.iter().find(|o| o.name == r.name)
                    && old.ok != r.ok
                {
                    if r.ok {
                        info!(provider = %r.name, "🟢 provider recovered");
                    } else {
                        warn!(
                            provider = %r.name,
                            error = r.error.as_deref().unwrap_or("unknown"),
                            "🔴 provider went down"
                        );
                    }
                }
            }
            drop(prev);

            // Update cache
            let mut w = cache.write().await;
            *w = results;
        }
    });
}

// ─── HTTP Endpoint ─────────────────────────────────────────────────────────

/// Computes the gateway URL from the live config (`scheme://host:port`).
/// `scheme` is `https` when TLS is configured, otherwise `http`. Used in
/// `/api/health`; `/api/capabilities` lives in `capabilities.rs`.
fn gateway_url_from_config(cfg: &garraia_config::AppConfig) -> String {
    let scheme = if cfg.gateway.tls_cert_path.is_some() {
        "https"
    } else {
        "http"
    };
    format!("{}://{}:{}", scheme, cfg.gateway.host, cfg.gateway.port)
}

/// Builds the Dashboard-friendly fields shared by `/api/health` and the
/// embedded status preview. Extracts a default-provider id + model and
/// the live channel list without touching any secret.
fn extras_from_state(state: &SharedState) -> (Vec<String>, Option<String>, Option<String>) {
    // Channels — `state.channels.read()` is async, but we delegate to the
    // caller; this helper only computes provider/model. Channels handled
    // separately.
    let provider = state.agents.default_provider_id().map(|s| s.to_string());
    let model = provider
        .as_deref()
        .and_then(|p| state.agents.get_provider(p))
        .and_then(|p| p.configured_model().map(|m| m.to_string()));
    (Vec::new(), provider, model)
}

/// #1700: sem provedor de LLM registrado o gateway sobe, os canais conectam e
/// nenhuma mensagem tem resposta. O `status` continua o dos checks (o gateway
/// em si esta de pe), mas o health deixa de dizer "tudo certo" calado: a lista
/// de avisos diz que o Garra nao conversa e o que fazer.
pub const AVISO_SEM_PROVEDOR: &str = "llm: nenhum provedor de LLM registrado — o Garra recebe mensagens e nao consegue responder. Configure um no assistente do Desktop (\"Quem responde\") ou com `garraia init`.";

pub fn aviso_sem_provedor(provider: Option<&str>) -> Option<&'static str> {
    provider.is_none().then_some(AVISO_SEM_PROVEDOR)
}

/// GET /api/health — Dashboard contract per plan 0116b §6.1 + back-compat
/// `checks` array. Always 200; degraded/unhealthy is conveyed in the
/// `status` field, never the HTTP code (the Web Console renders an amber
/// or red warning-box without losing the rest of the payload).
///
/// ```json
/// {
///   "status": "degraded",
///   "version": "0.2.1",
///   "gateway_url": "http://127.0.0.1:3888",
///   "uptime_secs": 1234,
///   "active_sessions": 2,
///   "provider": "openrouter",
///   "model": "openrouter/auto",
///   "channels": ["web", "telegram"],
///   "warnings": ["ollama: connection refused"],
///   "checks": [ {"name": "openrouter", "ok": true, "latency_ms": 231}, ... ]
/// }
/// ```
pub async fn health_handler(State(state): State<SharedState>) -> Json<HealthResponse> {
    // Provider check results: prefer cache, fall back to a live run.
    let checks = if let Some(cache) = &state.health_cache {
        let cached = cache.read().await;
        if !cached.is_empty() {
            cached.clone()
        } else {
            run_all_checks(&state).await
        }
    } else {
        run_all_checks(&state).await
    };

    // #1743: o que os turnos viram da credencial vence o que a sonda sem
    // credencial achou. Aplicado na leitura, e nao no cache, para que a
    // recusa apareca no turno seguinte e suma assim que um turno passar.
    let checks = aplicar_recusas_de_credencial(checks, &state.agents.recusas_de_credencial());

    let healthy = checks.iter().filter(|r| r.ok).count();
    let total = checks.len();
    let status = if total == 0 {
        // No registered checks — gateway itself is up; report healthy.
        "healthy"
    } else if healthy == total {
        "healthy"
    } else if healthy > 0 {
        "degraded"
    } else {
        "unhealthy"
    };

    let (_unused, provider, model) = extras_from_state(&state);

    let mut warnings: Vec<String> = checks
        .iter()
        .filter(|c| !c.ok)
        .map(|c| match &c.error {
            Some(e) => format!("{}: {}", c.name, e),
            None => format!("{}: unhealthy", c.name),
        })
        .collect();
    if let Some(aviso) = aviso_sem_provedor(provider.as_deref()) {
        warnings.push(aviso.to_string());
    }

    let channels: Vec<String> = state
        .channels
        .read()
        .await
        .list()
        .into_iter()
        .map(|s| s.to_string())
        .collect();

    Json(HealthResponse {
        status: status.to_string(),
        version: env!("CARGO_PKG_VERSION"),
        gateway_url: gateway_url_from_config(&state.config),
        uptime_secs: state.boot_time.elapsed().as_secs(),
        active_sessions: state.sessions.len(),
        provider,
        model,
        channels,
        warnings,
        // #2085 S02: relato do boot, nao leitura do disco de agora.
        instalacao_id: state.instalacao_id.clone(),
        checks,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use garraia_common::ssrf::vet_url;

    /// #1700: o health avisa quando nao ha provedor — e so entao.
    #[test]
    fn health_avisa_sem_provedor_de_llm() {
        assert_eq!(aviso_sem_provedor(None), Some(AVISO_SEM_PROVEDOR));
        assert_eq!(aviso_sem_provedor(Some("openrouter")), None);
        assert!(AVISO_SEM_PROVEDOR.starts_with("llm: "));
    }

    // ── #2085 S02: o health e a fonte do "processo vivo" na conferencia ──
    //
    // A casca preenche `Observado.id` com `instalacao_id` do /api/health. Sem
    // o campo, a conferencia so pode recusar `IdentidadeNaoRelatada`; presente,
    // o valor e o que o processo carregou no boot (ver `state::AppState`).

    fn resposta_de_teste(instalacao_id: Option<&str>) -> HealthResponse {
        HealthResponse {
            status: "healthy".to_string(),
            version: "0.6.0",
            gateway_url: "http://127.0.0.1:0".to_string(),
            uptime_secs: 0,
            active_sessions: 0,
            provider: None,
            model: None,
            channels: Vec::new(),
            warnings: Vec::new(),
            checks: Vec::new(),
            instalacao_id: instalacao_id.map(str::to_string),
        }
    }

    #[test]
    fn health_relata_a_identidade_carregada_no_boot() {
        let json = serde_json::to_value(resposta_de_teste(Some("instalacao-de-teste-2085")))
            .expect("serializa");
        assert_eq!(
            json.get("instalacao_id")
                .and_then(serde_json::Value::as_str),
            Some("instalacao-de-teste-2085"),
            "o relato da identidade precisa chegar ao consumidor pelo JSON"
        );
    }

    #[test]
    fn health_sem_identidade_nao_inventa_o_campo() {
        let json = serde_json::to_value(resposta_de_teste(None)).expect("serializa");
        assert!(
            json.get("instalacao_id").is_none(),
            "sem identidade o campo nao existe: ausente != igual ao esperado"
        );
    }

    /// O `/api/health` tem de devolver o id do BOOT, nao uma leitura nova do
    /// disco: o processo antigo respondendo nao pode reivindicar a identidade
    /// que o atualizador acabou de gravar.
    #[tokio::test]
    async fn health_devolve_o_id_do_boot_e_nao_a_identidade_gravada_depois() {
        use axum::extract::State;
        use std::sync::Arc;

        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(
            dir.path().join("instalacao.id"),
            "instalacao-de-teste-2085\n",
        )
        .expect("grava identidade");
        let config = garraia_config::AppConfig {
            data_dir: Some(dir.path().join("data")),
            ..Default::default()
        };
        let estado = Arc::new(crate::state::AppState::with_config_dir(
            config,
            Arc::new(garraia_agents::AgentRuntime::new()),
            garraia_channels::ChannelRegistry::new(),
            dir.path(),
        ));

        // O atualizador troca a identidade com o processo antigo ainda no ar.
        std::fs::write(dir.path().join("instalacao.id"), "outra-instalacao-2085\n")
            .expect("troca identidade");

        let Json(resposta) = health_handler(State(estado)).await;
        assert_eq!(
            resposta.instalacao_id.as_deref(),
            Some("instalacao-de-teste-2085"),
            "o health responde o id carregado no boot, nao o do disco de agora"
        );
    }

    /// O ponto do `AllowPrivate`: alvo local passa, metadata de nuvem não.
    ///
    /// Guard do endurecimento de 2026-08-29. `/api/health` é auth-free e
    /// devolve latência **e** o texto do erro, então é oráculo de leitura
    /// completa — se um dia a URL virar controlável por request (plan 0121a,
    /// que persiste o `PATCH /api/settings`), é este teste que garante que o
    /// alvo de maior valor continua fechado.
    #[test]
    fn health_policy_allows_local_targets_but_blocks_cloud_metadata() {
        let policy = health_url_policy(5);

        // Ollama local é o caso de uso legítimo — precisa passar.
        assert!(
            vet_url("http://127.0.0.1:11434/api/tags", &policy).is_ok(),
            "loopback deveria passar sob AllowPrivate"
        );

        // O prêmio de maior valor num SSRF em nuvem.
        assert!(
            vet_url("http://169.254.169.254/latest/meta-data/", &policy).is_err(),
            "link-local (metadata de instancia) deve continuar bloqueado"
        );

        // Nem toda faixa interna é liberada por AllowPrivate.
        for blocked in ["http://0.0.0.0/", "http://224.0.0.1/", "http://100.64.0.1/"] {
            assert!(
                vet_url(blocked, &policy).is_err(),
                "{blocked} deveria ser bloqueado mesmo sob AllowPrivate"
            );
        }
    }

    /// Esquema fora da allow-list não vira requisição.
    #[test]
    fn health_policy_rejects_non_http_schemes() {
        let policy = health_url_policy(5);
        for bad in ["file:///etc/passwd", "gopher://localhost/", "ftp://host/"] {
            assert!(
                vet_url(bad, &policy).is_err(),
                "{bad} deveria ser recusado pelo allowlist de esquema"
            );
        }
    }

    // ─── #1743: a recusa de credencial vista nos turnos sobrepoe a sonda ───

    fn check(name: &str, ok: bool, latency_ms: Option<u128>, error: Option<&str>) -> HealthStatus {
        HealthStatus {
            name: name.to_string(),
            ok,
            latency_ms,
            error: error.map(str::to_string),
        }
    }

    fn recusa(provider: &str, status: u16, seguidas: u32) -> RecusaDeCredencial {
        let quando = chrono::DateTime::parse_from_rfc3339("2026-10-28T19:05:12Z")
            .expect("hora fixa do teste");
        RecusaDeCredencial {
            provider: provider.to_string(),
            status,
            quando: quando.into(),
            seguidas,
        }
    }

    /// O caso da issue: a sonda publica do OpenRouter responde 200 com a chave
    /// morta; o turno viu o 401. O check vira vermelho, a latencia da sonda
    /// fica, e o provider ao lado nao e tocado.
    #[test]
    fn recusa_de_credencial_derruba_o_check_que_a_sonda_deu_como_ok() {
        let checks = vec![
            check("openrouter", true, Some(76), None),
            check("ollama", true, Some(4), None),
        ];
        let saida = aplicar_recusas_de_credencial(checks, &[recusa("openrouter", 401, 1)]);

        assert_eq!(saida.len(), 2);
        assert!(!saida[0].ok);
        assert_eq!(saida[0].latency_ms, Some(76));
        assert_eq!(
            saida[0].error.as_deref(),
            Some("credencial recusada (401) em 2026-10-28T19:05:12Z")
        );
        assert!(
            saida[1].ok,
            "o ollama nao tem nada a ver com a chave do openrouter"
        );
        assert!(saida[1].error.is_none());
    }

    /// Sonda e credencial falharam: as duas informacoes ficam, nessa ordem.
    #[test]
    fn recusa_de_credencial_preserva_o_erro_da_sonda_atras_do_motivo() {
        let saida = aplicar_recusas_de_credencial(
            vec![check(
                "openai",
                false,
                Some(120),
                Some("HTTP 503 Service Unavailable"),
            )],
            &[recusa("openai", 403, 3)],
        );

        assert_eq!(
            saida[0].error.as_deref(),
            Some(
                "credencial recusada (403) em 2026-10-28T19:05:12Z (3 recusas seguidas); \
                 sonda: HTTP 503 Service Unavailable"
            )
        );
    }

    /// A Anthropic nao e sondada (check estatico `ok: true` em
    /// `run_all_checks`), e um provider de teste nem aparece na config: a
    /// recusa observada ganha um check proprio em vez de se perder.
    #[test]
    fn recusa_de_provider_sem_check_ganha_um_check_proprio() {
        let saida = aplicar_recusas_de_credencial(Vec::new(), &[recusa("anthropic", 401, 1)]);

        assert_eq!(saida.len(), 1);
        assert_eq!(saida[0].name, "anthropic");
        assert!(!saida[0].ok);
        assert_eq!(saida[0].latency_ms, None);
        assert!(
            saida[0]
                .error
                .as_deref()
                .is_some_and(|e| e.starts_with("credencial recusada (401) em ")),
            "{:?}",
            saida[0].error
        );
    }

    /// Sem recusa em vigor, o health e exatamente o que a sonda disse.
    #[test]
    fn sem_recusas_os_checks_ficam_como_a_sonda_disse() {
        let checks = vec![check("openrouter", true, Some(76), None)];
        let saida = aplicar_recusas_de_credencial(checks, &[]);

        assert_eq!(saida.len(), 1);
        assert!(saida[0].ok);
        assert!(saida[0].error.is_none());
    }
}
