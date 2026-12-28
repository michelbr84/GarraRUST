//! Sliding-window rate limiter for GarraIA gateway endpoints.
//!
//! Provides per-user, per-IP, and per-API-key rate limiting with configurable
//! windows. Headers returned to the client follow the IETF draft standard:
//!   X-RateLimit-Limit, X-RateLimit-Remaining
//! Plus `Retry-After` on 429 responses. **Note:** `X-RateLimit-Reset`
//! (Unix-timestamp form) was removed in plan 0022 (SEC-LOW F-06) because
//! it leaked the absolute reset instant; clients should use `Retry-After`
//! (relative-duration form) instead.
//!
//! The implementation uses an in-memory sliding-window counter backed by a
//! `DashMap<String, WindowState>`. A background task periodically evicts
//! expired keys to prevent unbounded memory growth.

use std::net::IpAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::body::Body;
use axum::extract::{ConnectInfo, Request};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::middleware::Next;
use axum::response::Response;
use dashmap::DashMap;
use garraia_auth::JwtIssuer;
use ipnet::IpNet;
use serde::{Deserialize, Serialize};
use tracing::warn;

// ── Config ────────────────────────────────────────────────────────────────────

/// Rate-limiter configuration per route group.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RateLimitConfig {
    /// Maximum requests allowed in the per-minute window.
    pub requests_per_minute: u32,
    /// Maximum requests allowed in the per-hour window.
    pub requests_per_hour: u32,
    /// Burst allowance (requests that can be made before the per-second
    /// governor kicks in — passed to `tower_governor`).
    pub burst_size: u32,
}

impl Default for RateLimitConfig {
    fn default() -> Self {
        Self {
            requests_per_minute: 60,
            requests_per_hour: 1000,
            burst_size: 10,
        }
    }
}

impl RateLimitConfig {
    /// Strict config for authentication endpoints.
    pub fn auth() -> Self {
        Self {
            requests_per_minute: 10,
            requests_per_hour: 50,
            burst_size: 3,
        }
    }

    /// Relaxed config for read-only API endpoints.
    pub fn read_only() -> Self {
        Self {
            requests_per_minute: 120,
            requests_per_hour: 2000,
            burst_size: 20,
        }
    }

    /// Stricter config for privileged members-management endpoints
    /// (plan 0021 / GAR-425). Covers:
    ///
    /// - `POST /v1/invites/{token}/accept` — defends against
    ///   brute-force / enumeration of invite tokens (SEC-01 from
    ///   plan 0019 security review).
    /// - `POST /v1/groups/{id}/members/{user_id}/setRole` —
    ///   defends against excessive role-change churn (plan 0020
    ///   security review).
    /// - `DELETE /v1/groups/{id}/members/{user_id}` — same.
    ///
    /// Positioned between `auth()` (10/min, very strict) and
    /// `default()` (60/min). The 20/min ceiling is conservative
    /// for legitimate UX (a user managing a group typically
    /// does 1-5 operations in a burst; 20 leaves headroom) while
    /// keeping brute-force attacks expensive (token enumeration
    /// at 20 probes/min on a 256-bit search space is infeasible).
    pub fn members_manage() -> Self {
        Self {
            requests_per_minute: 20,
            requests_per_hour: 200,
            burst_size: 5,
        }
    }
}

// ── Internal window state ─────────────────────────────────────────────────────

#[derive(Debug, Clone)]
struct WindowState {
    /// Ring-buffer of request timestamps (unix seconds) within the hour window.
    timestamps: Vec<u64>,
    /// Last time this key was touched (unix seconds) — used for eviction.
    last_seen: u64,
}

impl WindowState {
    fn new() -> Self {
        Self {
            timestamps: Vec::with_capacity(16),
            last_seen: now_secs(),
        }
    }

    /// Remove timestamps older than `horizon` seconds from now.
    fn prune(&mut self, horizon_secs: u64) {
        let cutoff = now_secs().saturating_sub(horizon_secs);
        self.timestamps.retain(|&t| t >= cutoff);
    }

    /// Count requests in the last `window_secs` seconds.
    ///
    /// Plan 0022 T5: returns `u32` via `try_from` saturated at `u32::MAX`.
    /// The cap is defensive only — `prune(3600)` bounds `timestamps.len()`
    /// to the number of requests observed in the last hour, which even
    /// at 100k req/s would saturate `Vec<u64>` memory long before
    /// overflowing `u32`. Previously cast `as u32`, which would silently
    /// truncate in the unreachable overflow case.
    fn count_in_window(&self, window_secs: u64) -> u32 {
        let cutoff = now_secs().saturating_sub(window_secs);
        let count = self.timestamps.iter().filter(|&&t| t >= cutoff).count();
        u32::try_from(count).unwrap_or(u32::MAX)
    }

    /// Seconds until a window of `window_secs` drops below `limit`, or `None`
    /// when it already has room. Sorts what it reads: `record` appends wall-clock
    /// times, so a clock set back leaves `timestamps` out of order.
    fn secs_until_room(&self, now: u64, window_secs: u64, limit: u32) -> Option<u64> {
        let cutoff = now.saturating_sub(window_secs);
        let mut in_window: Vec<u64> = self
            .timestamps
            .iter()
            .copied()
            .filter(|&t| t >= cutoff)
            .collect();
        in_window.sort_unstable();
        let excess = in_window
            .len()
            .checked_sub(usize::try_from(limit).unwrap_or(usize::MAX))?;
        // The request that has to leave for the count to reach `limit - 1`. A
        // limit of zero never frees: report the whole window.
        let leaving = in_window.get(excess).copied().unwrap_or(now);
        // `+ 1`: a request exactly `window_secs` old still counts.
        Some((leaving + window_secs + 1).saturating_sub(now))
    }

    /// Record a new request timestamp.
    fn record(&mut self) {
        let ts = now_secs();
        self.timestamps.push(ts);
        self.last_seen = ts;
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO)
        .as_secs()
}

// ── Rate limiter ──────────────────────────────────────────────────────────────

/// A sliding-window rate limiter keyed by an arbitrary string identifier.
#[derive(Debug)]
pub struct RateLimiter {
    config: RateLimitConfig,
    windows: Arc<DashMap<String, WindowState>>,
}

/// Result of a rate-limit check.
#[derive(Debug, Clone)]
pub struct RateLimitDecision {
    /// Whether the request is allowed.
    pub allowed: bool,
    /// The effective per-minute limit.
    pub limit: u32,
    /// Requests left before either window blocks; zero when blocked.
    pub remaining: u32,
    /// Unix timestamp when the next request may pass: when every exhausted
    /// window has room again if blocked, the current second if allowed.
    pub reset_at: u64,
}

impl RateLimiter {
    pub fn new(config: RateLimitConfig) -> Self {
        Self {
            config,
            windows: Arc::new(DashMap::new()),
        }
    }

    /// Default limiter with standard config.
    pub fn default_limiter() -> Arc<Self> {
        Arc::new(Self::new(RateLimitConfig::default()))
    }

    /// Auth-specific strict limiter.
    pub fn auth_limiter() -> Arc<Self> {
        Arc::new(Self::new(RateLimitConfig::auth()))
    }

    /// Members-management limiter for the 3 privileged
    /// `/v1/invites/.../accept`, `/v1/groups/.../setRole`,
    /// `/v1/groups/.../members/{user_id}` routes (plan 0021).
    pub fn members_manage_limiter() -> Arc<Self> {
        Arc::new(Self::new(RateLimitConfig::members_manage()))
    }

    /// Check and record a request for `key` (IP, user_id, or API key).
    ///
    /// Returns a `RateLimitDecision` — the caller must check `allowed` and
    /// return 429 if it is `false`.
    ///
    /// ## Lock discipline (plan 0022 T4, addressing code-review HIGH of PR #30)
    ///
    /// The method is split into two phases to avoid holding a write lock on
    /// the DashMap shard for the entire window-count computation:
    ///
    /// 1. **Read phase:** probe via `get()`, clone the `WindowState`, drop
    ///    the read guard immediately. Prune + count happen on the clone —
    ///    the shard lock is not held across those loops.
    /// 2. **Write phase (only when `allowed`):** re-acquire via `entry()`
    ///    or `get_mut()` to record the new timestamp. Brief write lock.
    ///
    /// The split accepts a benign race: two callers can both observe
    /// `allowed = true` in phase 1 and both record in phase 2, producing
    /// one extra request above the nominal ceiling per race window. For
    /// the soft-limit semantics of a sliding-window rate limiter this is
    /// acceptable — the alternative (locking the shard around the full
    /// compute+write path, pre-0022 behavior) serialized all throughput
    /// to the rate of a single `count_in_window` loop even for unrelated
    /// keys sharing a DashMap shard.
    pub fn check(&self, key: &str) -> RateLimitDecision {
        let now = now_secs();

        // Phase 1: read-only snapshot. Cloning the WindowState limits the
        // read guard to a single shard-touch and lets us prune/count on
        // our local copy.
        let snapshot = match self.windows.get(key) {
            Some(entry) => {
                let mut snapshot = entry.clone();
                drop(entry);
                snapshot.prune(3600);
                snapshot
            }
            None => WindowState::new(),
        };
        let per_minute = snapshot.count_in_window(60);
        let per_hour = snapshot.count_in_window(3600);

        let allowed = per_minute < self.config.requests_per_minute
            && per_hour < self.config.requests_per_hour;

        // Phase 2: brief write if allowed.
        if allowed {
            let mut entry = self
                .windows
                .entry(key.to_string())
                .or_insert_with(WindowState::new);
            entry.prune(3600);
            entry.record();
        }

        // What is left after this request. A blocked request has at least one
        // window at its ceiling, so the minimum bottoms out at zero.
        let left = |limit: u32, used: u32| limit.saturating_sub(used.saturating_add(1));
        let remaining = left(self.config.requests_per_minute, per_minute)
            .min(left(self.config.requests_per_hour, per_hour));
        // With both windows exhausted, the later one decides.
        let wait = [
            snapshot.secs_until_room(now, 60, self.config.requests_per_minute),
            snapshot.secs_until_room(now, 3600, self.config.requests_per_hour),
        ]
        .into_iter()
        .flatten()
        .max()
        .unwrap_or(0);
        let reset_at = now + wait;

        RateLimitDecision {
            allowed,
            limit: self.config.requests_per_minute,
            remaining,
            reset_at,
        }
    }

    /// Background eviction: remove keys inactive for more than 2 hours.
    pub fn evict_stale(&self) {
        let cutoff = now_secs().saturating_sub(7200);
        let stale_keys: Vec<String> = self
            .windows
            .iter()
            .filter(|e| e.value().last_seen < cutoff)
            .map(|e| e.key().clone())
            .collect();
        let count = stale_keys.len();
        for key in stale_keys {
            self.windows.remove(&key);
        }
        if count > 0 {
            tracing::debug!("rate_limiter: evicted {count} stale keys");
        }
    }

    /// Spawn a background Tokio task that evicts stale keys every `interval`.
    pub fn spawn_cleanup(self: Arc<Self>, interval: Duration) {
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(interval).await;
                self.evict_stale();
            }
        });
    }

    /// Active key count (for metrics).
    pub fn active_keys(&self) -> usize {
        self.windows.len()
    }
}

// ── Rate-limit headers ────────────────────────────────────────────────────────

/// Append standard X-RateLimit-* headers to a response.
///
/// Plan 0022 T5 (SEC-LOW F-06): `X-RateLimit-Reset` was removed because
/// its absolute-Unix-timestamp form leaked the exact window-reset instant,
/// which an attacker could use to synchronize brute-force bursts right
/// after each reset. `Retry-After` (set on 429 responses) is the IETF-
/// canonical signal for clients and carries the same information in a
/// relative-duration form that does not leak absolute time. The
/// `RateLimitDecision::reset_at` field is kept for internal use
/// (computing `Retry-After`) but is no longer emitted to the wire.
pub fn apply_rate_limit_headers(headers: &mut HeaderMap, decision: &RateLimitDecision) {
    if let Ok(v) = HeaderValue::from_str(&decision.limit.to_string()) {
        headers.insert("x-ratelimit-limit", v);
    }
    if let Ok(v) = HeaderValue::from_str(&decision.remaining.to_string()) {
        headers.insert("x-ratelimit-remaining", v);
    }
    // `x-ratelimit-reset` intentionally NOT emitted (plan 0022 T5).
}

/// Build a 429 Too Many Requests response with rate-limit headers.
///
/// Plan 0022 T5 (code-review NIT): headers are now applied **once** via
/// `apply_rate_limit_headers` after the body is built, instead of the
/// pre-0022 pattern that inserted `x-ratelimit-*` inline in the builder
/// AND then re-applied via the helper (resulting in inocuous but confusing
/// duplicate insertions). `Retry-After` remains in the builder because it
/// is 429-specific and not part of the generic allowed-path header set.
pub fn rate_limit_response(decision: &RateLimitDecision) -> Response {
    let retry_after = decision.reset_at.saturating_sub(now_secs());

    let mut resp = Response::builder()
        .status(StatusCode::TOO_MANY_REQUESTS)
        .header("content-type", "application/json")
        .header("retry-after", retry_after.to_string())
        .body(Body::from(r#"{"error":"rate limit exceeded","code":429}"#))
        .unwrap_or_else(|_| {
            Response::builder()
                .status(StatusCode::TOO_MANY_REQUESTS)
                .body(Body::empty())
                .expect("empty body is always valid")
        });

    apply_rate_limit_headers(resp.headers_mut(), decision);
    resp
}

// ── Axum middleware factory ───────────────────────────────────────────────────

// ── Trusted-proxy handling (plan 0022 T2 / GAR-426) ───────────────────────────

/// Environment variable that configures which upstream proxies are allowed to
/// set `X-Forwarded-For` on our behalf. Comma-separated list of IPs or CIDRs.
///
/// Examples:
///   `GARRAIA_TRUSTED_PROXIES=127.0.0.1,10.0.0.0/8`
///   `GARRAIA_TRUSTED_PROXIES=::1,fc00::/7`
///
/// **Fail-closed default:** when the variable is unset OR empty, no proxy is
/// trusted and `X-Forwarded-For` is ignored entirely. The `peer_addr` (from the
/// TCP socket) becomes the sole client identifier. This is safer than the
/// pre-0022 behavior (header accepted unconditionally), at the cost of
/// requiring deployments behind real proxies to set the var explicitly.
pub const TRUSTED_PROXIES_ENV: &str = "GARRAIA_TRUSTED_PROXIES";

/// Parse `GARRAIA_TRUSTED_PROXIES` into a `Vec<IpNet>`. Bare IPs are promoted
/// to `/32` (IPv4) or `/128` (IPv6) CIDRs automatically.
///
/// Malformed entries are skipped with a tracing warning — the goal is best-
/// effort (a typo in one entry should not disable trust for the others) while
/// preserving the fail-closed semantics (empty / all-invalid ⇒ empty Vec ⇒
/// XFF ignored).
pub fn parse_trusted_proxies(value: &str) -> Vec<IpNet> {
    value
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .filter_map(|s| match s.parse::<IpNet>() {
            Ok(net) => Some(net),
            Err(_) => match s.parse::<IpAddr>() {
                Ok(ip) => Some(IpNet::from(ip)),
                Err(e) => {
                    warn!(
                        entry = s,
                        error = %e,
                        "ignoring malformed entry in {TRUSTED_PROXIES_ENV}"
                    );
                    None
                }
            },
        })
        .collect()
}

/// The allowlist in [`TRUSTED_PROXIES_ENV`]; unset or empty trusts nobody.
pub fn trusted_proxies_from_env() -> Vec<IpNet> {
    std::env::var(TRUSTED_PROXIES_ENV)
        .map(|v| parse_trusted_proxies(&v))
        .unwrap_or_default()
}

/// Set once the undeclared-proxy warning has been logged.
static UNDECLARED_PROXY_WARNED: AtomicBool = AtomicBool::new(false);

/// Whether `peer_addr`, already known not to be a trusted proxy, looks like one
/// the operator forgot to list: it sent `X-Forwarded-For` from the same host or
/// a private network.
///
/// A public peer never counts. Any client can write the header, so a gateway
/// exposed directly would blame a proxy that does not exist.
fn looks_like_undeclared_proxy(headers: &HeaderMap, peer_addr: IpAddr) -> bool {
    let nearby = match peer_addr.to_canonical() {
        // 100.64.0.0/10: a proxy on another node of a Tailscale-like network.
        IpAddr::V4(ip) => {
            let [a, b, ..] = ip.octets();
            ip.is_loopback() || ip.is_private() || (a == 100 && b & 0xc0 == 64)
        }
        IpAddr::V6(ip) => ip.is_loopback() || ip.is_unique_local(),
    };
    nearby && headers.contains_key("x-forwarded-for")
}

/// Logs, at most once per `warned` flag, that a likely proxy is not listed in
/// [`TRUSTED_PROXIES_ENV`]. Returns whether it logged. The header value stays
/// out of the log: the client may have written it.
fn warn_undeclared_proxy(headers: &HeaderMap, peer_addr: IpAddr, warned: &AtomicBool) -> bool {
    if !looks_like_undeclared_proxy(headers, peer_addr) || warned.swap(true, Ordering::Relaxed) {
        return false;
    }
    warn!(
        peer = %peer_addr,
        "ignoring X-Forwarded-For from an address not listed in {TRUSTED_PROXIES_ENV}. If it is \
         your reverse proxy or tunnel, everyone behind it shares one login rate limit and is \
         recorded under this address: list it there and restart. Do not list a client: a listed \
         address can choose the IP it is seen as (logged once)"
    );
    true
}

/// Derive the real client IP, honoring `X-Forwarded-For` **only** when the
/// immediate peer is in the `trusted_proxies` allowlist.
///
/// Rules (plan 0022 T2 / GAR-426):
/// 1. If `trusted_proxies` is empty (env unset or all-invalid) ⇒ return
///    `peer_addr` unconditionally. XFF is ignored (fail-closed).
/// 2. If `peer_addr` is NOT in any entry of `trusted_proxies` ⇒ return
///    `peer_addr`. The peer is not an authorized proxy, so its XFF header is
///    untrusted.
/// 3. If `peer_addr` IS in `trusted_proxies` ⇒ read `X-Forwarded-For` from
///    right to left and return the first hop that is not itself a trusted
///    proxy. Proxies usually *append* the address they saw, so everything to
///    the left of that hop was written by the client. When there is no such
///    hop (absent or malformed entry, or a client inside the trusted range)
///    ⇒ the rightmost hop, or `peer_addr` if that one is missing or invalid.
///
/// **Consolidation status** (as of plan 0023 / GAR-427):
/// * rate-limiter fallback key-extractor — ✅ migrated (plan 0022 T2)
/// * `api.rs::create_session` session-token IP stamp — ✅ migrated (plan 0023)
/// * `auth_routes.rs::build_request_ctx` (login audit row) — ✅ migrated
/// * `admin/middleware.rs::ClientIp` (admin audit log and sessions) — ✅ migrated
pub fn real_client_ip(headers: &HeaderMap, peer_addr: IpAddr, trusted_proxies: &[IpNet]) -> IpAddr {
    // An empty list trusts nobody, so it takes this branch too.
    if !trusted_proxies.iter().any(|net| net.contains(&peer_addr)) {
        warn_undeclared_proxy(headers, peer_addr, &UNDECLARED_PROXY_WARNED);
        return peer_addr;
    }
    // Peer is a trusted proxy: walk the chain from the nearest hop outwards.
    // `nearest` is the only hop the peer itself vouches for, so it is the answer
    // whenever the walk finds no untrusted hop.
    let mut nearest = None;
    for value in headers.get_all("x-forwarded-for").iter().rev() {
        let Ok(value) = value.to_str() else {
            return nearest.unwrap_or(peer_addr);
        };
        for hop in value.rsplit(',') {
            let Ok(ip) = hop.trim().parse::<IpAddr>() else {
                return nearest.unwrap_or(peer_addr);
            };
            if !trusted_proxies.iter().any(|net| net.contains(&ip)) {
                return ip;
            }
            nearest.get_or_insert(ip);
        }
    }
    nearest.unwrap_or(peer_addr)
}

/// How often the limiters built by [`IpRateLimitState::from_env`] and
/// [`RateLimitLayerState::from_env`] drop idle keys.
const CLEANUP_INTERVAL: Duration = Duration::from_secs(600);

/// State for [`rate_limit_layer_by_ip`]: the shared limiter and the
/// proxies allowed to speak for a client.
#[derive(Clone)]
pub struct IpRateLimitState {
    limiter: Arc<RateLimiter>,
    trusted_proxies: Arc<[IpNet]>,
}

impl IpRateLimitState {
    pub fn new(limiter: Arc<RateLimiter>, trusted_proxies: Vec<IpNet>) -> Self {
        Self {
            limiter,
            trusted_proxies: trusted_proxies.into(),
        }
    }

    /// Reads the allowlist from [`TRUSTED_PROXIES_ENV`]; unset trusts nobody.
    ///
    /// Also starts the limiter's cleanup: the key is the address of a caller
    /// nobody verified, so without it the map would grow with every new IP.
    /// Must run inside a Tokio runtime.
    pub fn from_env(limiter: Arc<RateLimiter>) -> Self {
        Arc::clone(&limiter).spawn_cleanup(CLEANUP_INTERVAL);
        Self::new(limiter, trusted_proxies_from_env())
    }
}

/// Axum middleware for routes that run **before** any credential is verified
/// (login, register, password recovery): one bucket per client IP.
///
/// Only the IP counts. `X-Api-Key` and `Authorization` are not verified at this
/// point, so keying on them would hand out a fresh bucket for every made-up
/// value, and `X-Forwarded-For` is honored only through [`real_client_ip`].
/// Without `ConnectInfo` every caller shares `ip:unknown`: limited, never
/// exempt.
pub async fn rate_limit_layer_by_ip(
    axum::extract::State(state): axum::extract::State<IpRateLimitState>,
    req: Request,
    next: Next,
) -> Response {
    let key = req
        .extensions()
        .get::<ConnectInfo<std::net::SocketAddr>>()
        .map(|ConnectInfo(sa)| real_client_ip(req.headers(), sa.ip(), &state.trusted_proxies))
        .map_or_else(|| "ip:unknown".to_string(), |ip| format!("ip:{ip}"));
    let decision = state.limiter.check(&key);

    if !decision.allowed {
        warn!("rate limit exceeded for key={key}");
        return rate_limit_response(&decision);
    }

    let mut response = next.run(req).await;
    apply_rate_limit_headers(response.headers_mut(), &decision);
    response
}

// ── Plan 0022 T3 (GAR-426): per-user authenticated rate-limit ────────────────

/// State for [`rate_limit_layer_authenticated`] — combines a shared
/// `RateLimiter` with a `JwtIssuer` for per-user keying and a
/// pre-parsed `trusted_proxies` list for the unauthenticated fallback.
///
/// The trio is cloned into middleware scope via axum's
/// `from_fn_with_state`. All fields are `Arc<T>` / `Vec<IpNet>` (cheap
/// clone) so per-request copy cost is ~pointer-sized.
#[derive(Clone)]
pub struct RateLimitLayerState {
    pub limiter: Arc<RateLimiter>,
    pub jwt_issuer: Arc<JwtIssuer>,
    pub trusted_proxies: Vec<IpNet>,
}

impl RateLimitLayerState {
    pub fn new(
        limiter: Arc<RateLimiter>,
        jwt_issuer: Arc<JwtIssuer>,
        trusted_proxies: Vec<IpNet>,
    ) -> Self {
        Self {
            limiter,
            jwt_issuer,
            trusted_proxies,
        }
    }

    /// Reads the allowlist from [`TRUSTED_PROXIES_ENV`] and starts the
    /// limiter's cleanup, like [`IpRateLimitState::from_env`]: callers without
    /// a valid JWT are keyed by address, so the map would otherwise grow with
    /// every new IP. Must run inside a Tokio runtime.
    pub fn from_env(limiter: Arc<RateLimiter>, jwt_issuer: Arc<JwtIssuer>) -> Self {
        Arc::clone(&limiter).spawn_cleanup(CLEANUP_INTERVAL);
        Self::new(limiter, jwt_issuer, trusted_proxies_from_env())
    }
}

/// Derive a per-user rate-limit key from a verified JWT's `sub` claim.
///
/// Plan 0022 T3: fixes the shared-bucket problem documented as SEC-HIGH
/// F-03 in the PR #30 security audit. The pre-0022 `extract_rate_limit_key`
/// used the first 8 chars of the Bearer token as the bucket key; all
/// HS256 JWTs issued by the same `JwtIssuer` share the same header
/// segment (`eyJhbGci...`), so every authenticated caller collided on
/// one bucket. This function decodes + verifies the HMAC and returns
/// `jwt-sub:{uuid}` — a real per-user key.
///
/// Returns `None` when the `Authorization` header is absent, malformed,
/// or the signature / expiration check fails. Callers decide the fallback
/// (typically IP-keyed via `real_client_ip`).
///
/// **Double-verify trade-off (v1 accepted):** this function calls
/// `JwtIssuer::verify_access` in the rate-limit middleware, and the
/// `Principal` extractor downstream calls it again to materialize the
/// handler's `Principal`. HMAC-SHA256 on a compact JWT is ~µs, negligible
/// vs the handler itself (~ms for a DB tx + audit INSERT), so the
/// duplicate cost is acceptable in v1. Optimization path — stash the
/// decoded claims in `Request::extensions()` so the extractor can reuse
/// them — is deferred to plan 0023+ if p95 monitoring shows >5% regression.
pub fn extract_authenticated_key(headers: &HeaderMap, jwt: &JwtIssuer) -> Option<String> {
    let auth = headers.get("authorization")?.to_str().ok()?;
    let token = auth.strip_prefix("Bearer ")?;
    let claims = jwt.verify_access(token).ok()?;
    Some(format!("jwt-sub:{}", claims.sub))
}

/// Extract the best client identifier for an **authenticated** rate-limit
/// bucket, with a trusted-proxy-aware IP fallback.
///
/// Priority:
/// 1. Verified JWT `sub` claim ⇒ `jwt-sub:{uuid}` (real per-user bucket).
/// 2. Real client IP via [`real_client_ip`] ⇒ `ip:{addr}`.
/// 3. Sentinel `ip:unknown`.
///
/// `X-Api-Key` is ignored on purpose. No route behind this layer accepts it,
/// so its value is unverified: keying on it handed out a fresh bucket (and a
/// map entry) for every made-up value, and wrote the start of a real key to
/// the log on a 429.
fn extract_authenticated_rate_limit_key(
    headers: &HeaderMap,
    jwt: &JwtIssuer,
    peer_addr: Option<std::net::IpAddr>,
    trusted_proxies: &[IpNet],
) -> String {
    if let Some(key) = extract_authenticated_key(headers, jwt) {
        return key;
    }
    if let Some(peer) = peer_addr {
        let real = real_client_ip(headers, peer, trusted_proxies);
        return format!("ip:{real}");
    }
    "ip:unknown".to_string()
}

/// Axum middleware layer for **authenticated** rate limiting.
///
/// Uses [`extract_authenticated_rate_limit_key`] so each JWT-authenticated
/// caller gets an isolated bucket keyed by the verified `sub` claim.
/// Callers without a valid JWT fall through to IP keying (see function
/// docstring for the priority order).
///
/// Wire with `axum::middleware::from_fn_with_state`:
///
/// ```ignore
/// let state = RateLimitLayerState::new(limiter, jwt, trusted);
/// Router::new()
///     .route("/v1/...", post(handler))
///     .layer(axum::middleware::from_fn_with_state(
///         state,
///         rate_limit_layer_authenticated,
///     ))
/// ```
pub async fn rate_limit_layer_authenticated(
    axum::extract::State(state): axum::extract::State<RateLimitLayerState>,
    req: Request,
    next: Next,
) -> Response {
    // Pull ConnectInfo + headers from the Request instead of listing them
    // as separate middleware extractors. axum's `from_fn_with_state`
    // impl-ladder has `FromFn<F, S, I, T>` implementations where `T` is
    // a tuple of up to 16 `FromRequestParts` extractors (see axum-0.8
    // `middleware/from_fn.rs` macro_rules expansion). Our first cut
    // had State + Option<ConnectInfo> + HeaderMap + Request + Next and
    // failed with E0277 ("FromFn is not Service") because the specific
    // 5-extractor combination wasn't resolved; consolidating via
    // `req.extensions()` + `req.headers()` avoids the issue entirely
    // and reads more naturally.
    let peer_addr = req
        .extensions()
        .get::<ConnectInfo<std::net::SocketAddr>>()
        .map(|ConnectInfo(sa)| sa.ip());
    let key = extract_authenticated_rate_limit_key(
        req.headers(),
        &state.jwt_issuer,
        peer_addr,
        &state.trusted_proxies,
    );
    let decision = state.limiter.check(&key);

    if !decision.allowed {
        warn!("rate limit exceeded for key={}", &key[..key.len().min(32)]);
        return rate_limit_response(&decision);
    }

    let mut response = next.run(req).await;
    apply_rate_limit_headers(response.headers_mut(), &decision);
    response
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    fn strict_limiter(rpm: u32) -> RateLimiter {
        RateLimiter::new(RateLimitConfig {
            requests_per_minute: rpm,
            requests_per_hour: 1000,
            burst_size: 1,
        })
    }

    // ── Plan 0022 T2: TRUSTED_PROXIES + real_client_ip tests ────────────────

    fn peer_v4() -> IpAddr {
        "10.0.0.5".parse().unwrap()
    }

    fn peer_v6() -> IpAddr {
        "fc00::1".parse().unwrap()
    }

    fn xff_header(value: &str) -> HeaderMap {
        let mut h = HeaderMap::new();
        h.insert("x-forwarded-for", HeaderValue::from_str(value).unwrap());
        h
    }

    #[test]
    fn trusted_proxies_empty_env_ignores_xff() {
        // Fail-closed: when GARRAIA_TRUSTED_PROXIES is unset or empty, no
        // proxy is trusted and X-Forwarded-For is ignored. `peer_addr`
        // becomes the sole source of truth.
        let trusted = parse_trusted_proxies("");
        assert!(trusted.is_empty(), "empty env must produce empty Vec");

        let headers = xff_header("203.0.113.99"); // forged upstream IP
        let resolved = real_client_ip(&headers, peer_v4(), &trusted);
        assert_eq!(
            resolved,
            peer_v4(),
            "empty trusted list ⇒ XFF is ignored, peer_addr wins"
        );
    }

    #[test]
    fn undeclared_proxy_warns_once() {
        let headers = xff_header("203.0.113.99");
        for peer in [
            "127.0.0.1",
            "::1",
            "10.0.0.5",
            "fc00::1",
            "::ffff:127.0.0.1",
            "100.64.0.1",
            "100.127.255.254",
        ] {
            let warned = AtomicBool::new(false);
            let peer = peer.parse().unwrap();
            assert!(warn_undeclared_proxy(&headers, peer, &warned), "{peer}");
            assert!(!warn_undeclared_proxy(&headers, peer, &warned), "{peer}");
        }
    }

    #[test]
    fn undeclared_proxy_stays_quiet_without_evidence() {
        let warned = AtomicBool::new(false);
        // No header: a local client, not a proxy.
        assert!(!warn_undeclared_proxy(
            &HeaderMap::new(),
            peer_v4(),
            &warned
        ));
        // Public peer: anyone can write the header.
        let headers = xff_header("203.0.113.99");
        for peer in ["198.51.100.7", "100.63.0.1", "100.128.0.1", "2001:db8::7"] {
            assert!(!warn_undeclared_proxy(
                &headers,
                peer.parse().unwrap(),
                &warned
            ));
        }
        assert!(
            !warned.load(Ordering::Relaxed),
            "silence must not spend the only warning"
        );
    }

    #[test]
    fn trusted_proxies_peer_in_allowlist_accepts_xff() {
        // Peer is a listed proxy ⇒ XFF is honored. Exact-IP form `/32`
        // and CIDR form `10.0.0.0/8` both match `peer_v4() = 10.0.0.5`.
        let trusted = parse_trusted_proxies("10.0.0.0/8, ::1");
        assert_eq!(trusted.len(), 2);

        let headers = xff_header("203.0.113.99");
        let resolved = real_client_ip(&headers, peer_v4(), &trusted);
        assert_eq!(
            resolved.to_string(),
            "203.0.113.99",
            "trusted proxy peer ⇒ the hop it reported wins"
        );
    }

    #[test]
    fn trusted_proxies_peer_outside_allowlist_ignores_xff() {
        // Only a different CIDR listed; peer_v4 = 10.0.0.5 is NOT inside it.
        // ⇒ peer is not a trusted proxy ⇒ XFF ignored, peer_addr returned.
        let trusted = parse_trusted_proxies("172.16.0.0/12");
        assert_eq!(trusted.len(), 1);

        let headers = xff_header("203.0.113.99");
        let resolved = real_client_ip(&headers, peer_v4(), &trusted);
        assert_eq!(
            resolved,
            peer_v4(),
            "untrusted peer ⇒ XFF ignored, peer_addr wins (spoofing defense)"
        );
    }

    #[test]
    fn trusted_proxies_cidr_ipv4_and_ipv6_parse() {
        // Exercises (a) bare IPv4 → /32 promotion, (b) IPv4 CIDR,
        // (c) bare IPv6 → /128 promotion, (d) IPv6 CIDR,
        // (e) malformed entry skipped silently.
        let trusted = parse_trusted_proxies(
            "127.0.0.1, 10.0.0.0/8, ::1, fc00::/7, not-an-ip, , 999.999.999.999",
        );
        assert_eq!(
            trusted.len(),
            4,
            "exactly 4 valid CIDRs (bare IPv4+IPv6 + 2 CIDRs); malformed/empty dropped. got: {trusted:?}"
        );

        // IPv6 peer inside fc00::/7.
        let headers = xff_header("2001:db8::1");
        let resolved = real_client_ip(&headers, peer_v6(), &trusted);
        assert_eq!(
            resolved.to_string(),
            "2001:db8::1",
            "IPv6 peer inside fc00::/7 ⇒ XFF honored"
        );
    }

    #[test]
    fn trusted_proxies_malformed_xff_falls_back_to_peer() {
        // Peer IS trusted, but XFF body is unparseable ⇒ fallback to peer.
        // Guards against a trusted proxy sending garbage XFF.
        let trusted = parse_trusted_proxies("10.0.0.0/8");
        let headers = xff_header("not-an-ip");
        let resolved = real_client_ip(&headers, peer_v4(), &trusted);
        assert_eq!(resolved, peer_v4(), "malformed XFF ⇒ fallback to peer_addr");
    }

    #[test]
    fn hops_forged_by_the_client_are_ignored_behind_an_appending_proxy() {
        // nginx's `$proxy_add_x_forwarded_for` appends what it saw to whatever
        // the client sent, so only the rightmost untrusted hop is evidence.
        let trusted = parse_trusted_proxies("10.0.0.0/8");
        for (xff, expected) in [
            ("1.2.3.4, 203.0.113.99", "203.0.113.99"),
            ("1.2.3.4, 203.0.113.99, 10.0.0.9", "203.0.113.99"),
            ("lixo, 203.0.113.99", "203.0.113.99"),
            ("203.0.113.99, lixo", "10.0.0.5"),
            ("203.0.113.99, lixo, 10.0.0.9", "10.0.0.9"),
            // Client inside the trusted range: the left hop is still forged.
            ("10.9.9.9, 10.1.2.3", "10.1.2.3"),
            ("lixo, 10.9.9.9, 10.1.2.3", "10.1.2.3"),
        ] {
            let resolved = real_client_ip(&xff_header(xff), peer_v4(), &trusted);
            assert_eq!(resolved.to_string(), expected, "XFF: {xff}");
        }
    }

    #[test]
    fn repeated_xff_headers_are_read_as_one_chain() {
        let trusted = parse_trusted_proxies("10.0.0.0/8");
        let mut headers = xff_header("1.2.3.4");
        headers.append("x-forwarded-for", HeaderValue::from_static("203.0.113.99"));
        let resolved = real_client_ip(&headers, peer_v4(), &trusted);
        assert_eq!(resolved.to_string(), "203.0.113.99");
    }

    #[tokio::test]
    async fn by_ip_layer_separates_clients_behind_a_trusted_proxy() {
        use tower::ServiceExt;

        let state = IpRateLimitState::new(
            Arc::new(strict_limiter(1)),
            parse_trusted_proxies("10.0.0.0/8"),
        );
        let app = axum::Router::new()
            .route("/", axum::routing::get(|| async { "ok" }))
            .layer(axum::middleware::from_fn_with_state(
                state,
                rate_limit_layer_by_ip,
            ));
        for (xff, expected) in [
            ("203.0.113.1", StatusCode::OK),
            ("203.0.113.2", StatusCode::OK),
            ("1.2.3.4, 203.0.113.1", StatusCode::TOO_MANY_REQUESTS),
        ] {
            let mut req = Request::builder()
                .uri("/")
                .header("x-forwarded-for", xff)
                .body(Body::empty())
                .unwrap();
            req.extensions_mut()
                .insert(ConnectInfo(std::net::SocketAddr::new(peer_v4(), 40404)));
            let resp = app.clone().oneshot(req).await.unwrap();
            assert_eq!(resp.status(), expected, "XFF: {xff}");
        }
    }

    // ── Plan 0022 review follow-up: cover `extract_authenticated_rate_limit_key`
    //    fallback ladder. The JWT-valid happy path is exercised by the A7
    //    integration test; these unit tests cover the 3 fallback branches
    //    (invalid credential, IP via real_client_ip, sentinel) explicitly.
    //
    //    Feature-gated because constructing a real `JwtIssuer` requires
    //    `JwtIssuer::new_for_test`, which lives behind
    //    `garraia-auth/test-support`. The `test-helpers` feature of this
    //    crate enables it transitively.
    #[cfg(feature = "test-helpers")]
    mod auth_extractor_ladder {
        use super::*;

        fn jwt_issuer_for_test() -> garraia_auth::JwtIssuer {
            garraia_auth::JwtIssuer::new_for_test("plan-0022-test-secret-32-chars-long")
        }

        #[test]
        fn api_key_header_never_chooses_the_bucket() {
            // No route behind this layer accepts `X-Api-Key`, so its value is
            // whatever the caller typed: a new one must not buy a new bucket.
            let jwt = jwt_issuer_for_test();
            let peer: std::net::IpAddr = "10.0.0.5".parse().unwrap();
            for authorization in [None, Some("Bearer eyJ.not.valid")] {
                for api_key in ["sk-invented-0000001", "sk-invented-0000002"] {
                    let mut headers = HeaderMap::new();
                    headers.insert("x-api-key", HeaderValue::from_static(api_key));
                    if let Some(value) = authorization {
                        headers.insert("authorization", HeaderValue::from_static(value));
                    }
                    let key = extract_authenticated_rate_limit_key(&headers, &jwt, Some(peer), &[]);
                    assert_eq!(key, "ip:10.0.0.5", "{authorization:?} / {api_key}");
                }
            }
        }

        #[tokio::test(start_paused = true)]
        async fn from_env_drops_idle_keys() {
            let limiter = Arc::new(strict_limiter(5));
            let _state =
                RateLimitLayerState::from_env(limiter.clone(), Arc::new(jwt_issuer_for_test()));
            limiter.check("idle");
            limiter.check("active");
            if let Some(mut entry) = limiter.windows.get_mut("idle") {
                entry.last_seen = 0;
            }
            tokio::time::sleep(CLEANUP_INTERVAL + Duration::from_secs(1)).await;
            assert!(!limiter.windows.contains_key("idle"));
            assert!(limiter.windows.contains_key("active"));
        }

        #[test]
        fn ip_fallback_with_peer_addr() {
            // No bearer, but peer_addr is present ⇒ `ip:{peer}`.
            // XFF is ignored because trusted_proxies is empty (fail-closed).
            let jwt = jwt_issuer_for_test();
            let mut headers = HeaderMap::new();
            headers.insert("x-forwarded-for", HeaderValue::from_static("203.0.113.99"));
            let peer: std::net::IpAddr = "10.0.0.5".parse().unwrap();

            let key = extract_authenticated_rate_limit_key(&headers, &jwt, Some(peer), &[]);
            assert_eq!(key, "ip:10.0.0.5", "fail-closed XFF ⇒ peer_addr wins");
        }

        #[test]
        fn unknown_sentinel_when_no_peer() {
            // No bearer, no peer_addr ⇒ `ip:unknown` sentinel.
            // Conservative: rate-limits callers we cannot identify at all
            // rather than skipping the limit.
            let jwt = jwt_issuer_for_test();
            let headers = HeaderMap::new();

            let key = extract_authenticated_rate_limit_key(&headers, &jwt, None, &[]);
            assert_eq!(key, "ip:unknown");
        }

        #[test]
        fn jwt_sub_wins_over_ip() {
            // Verified JWT and peer address both present ⇒ `jwt-sub:{uuid}` wins.
            let jwt = jwt_issuer_for_test();
            let user_id = uuid::Uuid::new_v4();
            let token = jwt.issue_access_for_test(user_id);

            let mut headers = HeaderMap::new();
            headers.insert(
                "authorization",
                HeaderValue::from_str(&format!("Bearer {token}")).unwrap(),
            );
            headers.insert("x-api-key", HeaderValue::from_static("sk-ignored"));
            headers.insert("x-forwarded-for", HeaderValue::from_static("203.0.113.99"));

            let peer: std::net::IpAddr = "10.0.0.5".parse().unwrap();
            let key = extract_authenticated_rate_limit_key(&headers, &jwt, Some(peer), &[]);
            assert_eq!(
                key,
                format!("jwt-sub:{user_id}"),
                "JWT sub must have highest priority"
            );
        }
    }

    #[test]
    fn allows_requests_under_limit() {
        let limiter = strict_limiter(5);
        for i in 0..5 {
            let decision = limiter.check("test-key");
            assert!(decision.allowed, "request {i} should be allowed");
        }
    }

    #[test]
    fn blocks_requests_over_limit() {
        let limiter = strict_limiter(3);
        for _ in 0..3 {
            limiter.check("blocked-key");
        }
        let blocked = limiter.check("blocked-key");
        assert!(!blocked.allowed, "4th request should be blocked");
        assert_eq!(blocked.remaining, 0);
    }

    /// Puts `ages` (seconds ago) in the window of `key`, in this order.
    fn seed(limiter: &RateLimiter, key: &str, ages: &[u64]) {
        let now = now_secs();
        let mut state = WindowState::new();
        state.timestamps = ages.iter().map(|age| now - age).collect();
        limiter.windows.insert(key.to_string(), state);
    }

    #[test]
    fn retry_after_points_to_when_the_exhausted_window_frees() {
        let limiter = RateLimiter::new(RateLimitConfig {
            requests_per_minute: 2,
            requests_per_hour: 4,
            burst_size: 1,
        });
        // (ages in the window, seconds until the next request passes)
        for (ages, expected) in [
            // Minute exhausted: the oldest of the two leaves in 60 - 50 s.
            (&[50, 5][..], 11),
            // Hour exhausted, minute free: used to say "under a minute".
            (&[3000, 2000, 1000, 500][..], 601),
            // Both exhausted: the later one decides.
            (&[3000, 2000, 10, 5][..], 601),
            // One above the ceiling (the race `check` accepts): two must leave.
            (&[50, 30, 5][..], 31),
            // Out of order after the clock was set back.
            (&[5, 50][..], 11),
        ] {
            seed(&limiter, "k", ages);
            let before = now_secs();
            let decision = limiter.check("k");
            assert!(!decision.allowed, "{ages:?}");
            assert_eq!(decision.remaining, 0, "{ages:?}: a 429 has nothing left");
            let wait = decision.reset_at - before;
            assert!(
                (expected - 1..=expected + 1).contains(&wait),
                "{ages:?}: expected ~{expected}s, got {wait}s"
            );
        }
    }

    #[test]
    fn different_keys_are_independent() {
        let limiter = strict_limiter(2);
        limiter.check("key-a");
        limiter.check("key-a");
        let blocked = limiter.check("key-a");
        assert!(!blocked.allowed);

        // key-b should still be allowed
        let ok = limiter.check("key-b");
        assert!(ok.allowed);
    }

    #[test]
    fn headers_populated() {
        let limiter = strict_limiter(10);
        let decision = limiter.check("header-test");
        let mut headers = HeaderMap::new();
        apply_rate_limit_headers(&mut headers, &decision);

        assert!(headers.contains_key("x-ratelimit-limit"));
        assert!(headers.contains_key("x-ratelimit-remaining"));
        // Plan 0022 T5: X-RateLimit-Reset intentionally NOT emitted
        // (timing leak → brute-force planning). Retry-After on 429
        // responses is the canonical signal.
        assert!(
            !headers.contains_key("x-ratelimit-reset"),
            "X-RateLimit-Reset must not be emitted (plan 0022 T5)"
        );
    }

    #[test]
    fn rate_limit_response_has_retry_after_but_not_reset() {
        // Plan 0022 T5 regression guard: 429 responses carry
        // Retry-After (IETF canonical), Content-Type, and the
        // X-RateLimit-Limit/Remaining pair — but NOT X-RateLimit-Reset.
        let limiter = strict_limiter(1);
        limiter.check("x"); // consume
        let decision = limiter.check("x");
        assert!(!decision.allowed, "second call must hit the limit");

        let resp = rate_limit_response(&decision);
        assert_eq!(resp.status(), StatusCode::TOO_MANY_REQUESTS);
        let headers = resp.headers();
        assert!(headers.contains_key("retry-after"), "Retry-After missing");
        assert!(headers.contains_key("x-ratelimit-limit"));
        assert!(headers.contains_key("x-ratelimit-remaining"));
        assert!(
            !headers.contains_key("x-ratelimit-reset"),
            "X-RateLimit-Reset leaked into 429 response"
        );
        // Content-Type JSON so clients parse the body error envelope.
        assert_eq!(
            headers.get("content-type").and_then(|v| v.to_str().ok()),
            Some("application/json")
        );
    }

    #[test]
    fn evict_stale_clears_inactive_keys() {
        let limiter = strict_limiter(100);
        limiter.check("evict-me");
        assert_eq!(limiter.active_keys(), 1);

        // Force last_seen to ancient past
        if let Some(mut entry) = limiter.windows.get_mut("evict-me") {
            entry.last_seen = 0;
        }

        limiter.evict_stale();
        assert_eq!(limiter.active_keys(), 0);
    }
}
