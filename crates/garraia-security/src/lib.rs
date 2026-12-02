pub mod allowlist;
pub mod credentials;
pub mod pairing;
pub mod random;
pub mod redaction;
pub mod validation;

pub use allowlist::{Allowlist, AllowlistMode};
pub use credentials::{
    CredentialError, CredentialVault, VAULT_PASSPHRASE_ENV, VAULT_PASSPHRASE_ENV_LEGACY,
    try_vault_delete_prefix, try_vault_get, try_vault_set, vault_passphrase_from_env,
};
pub use pairing::{ClaimLimits, ClaimOutcome, GenerateStatus, PairingManager};
pub use random::{RandomError, random_bytes};
pub use redaction::{
    RedactingMakeWriter, RedactingWriter, mascarar_numeros_longos, redact_secrets,
};
pub use validation::InputValidator;

pub mod injection;
mod latin_fold;
pub use injection::{
    IndirectReport, InjectionLevel, assess_indirect, sanitize_indirect, warning_banner,
};
