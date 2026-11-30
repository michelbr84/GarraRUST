pub mod approval_level;
pub mod contexto_restrito;
pub mod error;
pub mod executavel;
pub mod fs_perms;
pub mod handoff;
pub mod invisivel;
pub mod message;
pub mod metrics;
pub mod parent_watch;
pub mod process_hardening;
pub mod safety_gate;
#[cfg(feature = "ssrf")]
pub mod ssrf;
pub mod systemd;
pub mod types;

pub use approval_level::ApprovalLevel;
pub use error::{Error, Result};
pub use fs_perms::{create_secret_dir, harden_secret_dir, harden_secret_file};
pub use handoff::{
    HandoffAction, HandoffActionKind, HandoffError, HandoffState, RedactedString, redact,
};
pub use message::{Message, MessageContent, MessageDirection};
pub use metrics::{EmbedOp, IngestOutcome};
pub use safety_gate::{SafetyDenied, adaptation_hint, is_risky, safety_gate};
#[cfg(feature = "ssrf")]
pub use ssrf::{
    IpScope, SsrfCategory, SsrfRejection, UrlPolicy, VettedUrl, is_blocked_ip, pinned_client,
    pinned_client_for, vet_url,
};
pub use types::{AgentResponse, ChannelId, RequestContext, SessionId, UserId};
