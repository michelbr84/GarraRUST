use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use ring::aead::{AES_256_GCM, Aad, LessSafeKey, NONCE_LEN, Nonce, UnboundKey};
use ring::pbkdf2;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use tracing::{info, warn};

const PBKDF2_ITERATIONS: u32 = 600_000;
const SALT_LEN: usize = 32;
const KEY_LEN: usize = 32; // 256 bits

/// On-disk representation of the encrypted vault.
#[derive(Debug, Serialize, Deserialize)]
struct VaultFile {
    salt: String,
    nonce: String,
    ciphertext: String,
}

/// Encrypted key-value credential store backed by AES-256-GCM.
///
/// Credentials are kept in memory as a plain `HashMap` after decryption.
/// Call [`save`] to persist changes back to disk.
pub struct CredentialVault {
    path: PathBuf,
    derived_key: Vec<u8>,
    salt: Vec<u8>,
    entries: HashMap<String, String>,
}

impl CredentialVault {
    /// Check whether a vault file exists at `path`.
    pub fn exists(path: &Path) -> bool {
        path.is_file()
    }

    /// Create a brand-new vault at `path`, encrypted with `passphrase`.
    pub fn create(path: &Path, passphrase: &str) -> Result<Self, CredentialError> {
        if path.exists() {
            return Err(CredentialError::AlreadyExists(path.display().to_string()));
        }

        let salt = crate::random_bytes::<SALT_LEN>()
            .map_err(|_| CredentialError::Crypto("failed to generate salt".into()))?
            .to_vec();

        let derived_key = derive_key(passphrase, &salt);

        let vault = Self {
            path: path.to_path_buf(),
            derived_key,
            salt,
            entries: HashMap::new(),
        };
        vault.save()?;

        info!("created new credential vault at {}", path.display());
        Ok(vault)
    }

    /// Open an existing vault, decrypting with `passphrase`.
    pub fn open(path: &Path, passphrase: &str) -> Result<Self, CredentialError> {
        let contents = std::fs::read_to_string(path).map_err(|e| {
            CredentialError::Io(format!("failed to read vault at {}: {e}", path.display()))
        })?;

        let vault_file: VaultFile = serde_json::from_str(&contents)
            .map_err(|e| CredentialError::Format(format!("invalid vault format: {e}")))?;

        let salt = BASE64
            .decode(&vault_file.salt)
            .map_err(|e| CredentialError::Format(format!("invalid salt encoding: {e}")))?;
        let nonce_bytes = BASE64
            .decode(&vault_file.nonce)
            .map_err(|e| CredentialError::Format(format!("invalid nonce encoding: {e}")))?;
        let mut ciphertext = BASE64
            .decode(&vault_file.ciphertext)
            .map_err(|e| CredentialError::Format(format!("invalid ciphertext encoding: {e}")))?;

        let derived_key = derive_key(passphrase, &salt);

        // Decrypt in place
        let key = make_aead_key(&derived_key)?;
        let nonce = Nonce::try_assume_unique_for_key(&nonce_bytes)
            .map_err(|_| CredentialError::Crypto("invalid nonce length".into()))?;

        let plaintext = key
            .open_in_place(nonce, Aad::empty(), &mut ciphertext)
            .map_err(|_| CredentialError::WrongPassphrase)?;

        let entries: HashMap<String, String> = serde_json::from_slice(plaintext)
            .map_err(|e| CredentialError::Format(format!("corrupted vault data: {e}")))?;

        info!(
            "opened credential vault at {} ({} keys)",
            path.display(),
            entries.len()
        );

        Ok(Self {
            path: path.to_path_buf(),
            derived_key,
            salt,
            entries,
        })
    }

    /// Retrieve a credential by key.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.entries.get(key).map(|s| s.as_str())
    }

    /// Store or update a credential.
    pub fn set(&mut self, key: impl Into<String>, value: impl Into<String>) {
        self.entries.insert(key.into(), value.into());
    }

    /// Remove a credential. Returns `true` if it existed.
    pub fn remove(&mut self, key: &str) -> bool {
        self.entries.remove(key).is_some()
    }

    /// List all stored credential keys.
    pub fn list_keys(&self) -> Vec<&str> {
        self.entries.keys().map(|k| k.as_str()).collect()
    }

    /// Encrypt and persist the vault to disk.
    pub fn save(&self) -> Result<(), CredentialError> {
        let plaintext = serde_json::to_vec(&self.entries)
            .map_err(|e| CredentialError::Format(format!("failed to serialize vault: {e}")))?;

        let nonce_bytes = crate::random_bytes::<NONCE_LEN>()
            .map_err(|_| CredentialError::Crypto("failed to generate nonce".into()))?;

        let key = make_aead_key(&self.derived_key)?;
        // `random_bytes` returns `[u8; NONCE_LEN]`, so the length is
        // guaranteed by the type and this cannot fail. `open` above keeps the
        // fallible variant: there the nonce is decoded from the vault file and
        // its length is only known at runtime.
        let nonce = Nonce::assume_unique_for_key(nonce_bytes);

        let mut in_out = plaintext;
        key.seal_in_place_append_tag(nonce, Aad::empty(), &mut in_out)
            .map_err(|_| CredentialError::Crypto("encryption failed".into()))?;

        let vault_file = VaultFile {
            salt: BASE64.encode(&self.salt),
            nonce: BASE64.encode(nonce_bytes),
            ciphertext: BASE64.encode(&in_out),
        };

        let json = serde_json::to_string_pretty(&vault_file)
            .map_err(|e| CredentialError::Format(format!("failed to serialize vault file: {e}")))?;
        gravar_atomico(&self.path, json.as_bytes())?;

        Ok(())
    }

    /// Cópia de segurança verificável do cofre (#2087 S04).
    ///
    /// Grava `destino` por troca atômica (`0600` no Unix) e só retorna `Ok`
    /// depois de reabrir a cópia com `passphrase` e conferir que o conteúdo é
    /// idêntico ao que está em memória. Sem essa releitura, um destino cifrado
    /// com outra chave (ou truncado) passaria por backup aceito. A cópia que
    /// não abre é removida — nunca fica arquivo inválido ocupando o nome.
    /// O próprio cofre não pode ser o destino.
    pub fn backup(&self, destino: &Path, passphrase: &str) -> Result<(), CredentialError> {
        if destino == self.path {
            return Err(CredentialError::Io(
                "backup destination is the vault itself".into(),
            ));
        }

        let conteudo = std::fs::read(&self.path).map_err(|e| {
            CredentialError::Io(format!(
                "failed to read vault at {}: {e}",
                self.path.display()
            ))
        })?;
        gravar_atomico(destino, &conteudo)?;

        match Self::open(destino, passphrase) {
            Ok(copia) if copia.entries == self.entries => Ok(()),
            _ => {
                let _ = std::fs::remove_file(destino);
                Err(CredentialError::WrongPassphrase)
            }
        }
    }

    /// Nome do cofre substituído que fica guardado ao lado (#2087 S04).
    pub fn caminho_preservado(path: &Path) -> PathBuf {
        let mut nome = path.as_os_str().to_os_string();
        nome.push(".pre-restore");
        PathBuf::from(nome)
    }

    /// Restaura o cofre a partir de `backup` (#2087 S04).
    ///
    /// A cópia é aberta **antes** de qualquer escrita: um backup que não
    /// decifra com `passphrase` deixa o cofre atual intacto. Só então o
    /// conteúdo é trocado atomicamente sobre `path`.
    ///
    /// O cofre que será substituído é preservado byte a byte em
    /// [`Self::caminho_preservado`] antes da troca: restaurar um backup antigo
    /// não descarta, sem caminho de volta, uma credencial gravada depois dele.
    /// A preservação acontece sem decifrar (o cofre atual pode ter outra
    /// passphrase) e sem tocar em `path` se ela falhar — a troca é a última
    /// operação.
    pub fn restore(backup: &Path, path: &Path, passphrase: &str) -> Result<Self, CredentialError> {
        let mut verificado = Self::open(backup, passphrase)?;
        let conteudo = std::fs::read(backup).map_err(|e| {
            CredentialError::Io(format!(
                "failed to read backup at {}: {e}",
                backup.display()
            ))
        })?;
        if path.exists() {
            let atual = std::fs::read(path).map_err(|e| {
                CredentialError::Io(format!(
                    "failed to read current vault at {} before restore: {e}",
                    path.display()
                ))
            })?;
            gravar_atomico(&Self::caminho_preservado(path), &atual)?;
        }
        gravar_atomico(path, &conteudo)?;
        verificado.path = path.to_path_buf();
        Ok(verificado)
    }
}

/// Falha injetada por teste na janela entre gravar o temporário e trocar o
/// arquivo final — exatamente onde um `write` direto já teria truncado o
/// cofre anterior. É **por caminho**: os testes do crate rodam em paralelo e
/// uma flag global derrubaria o `save` de outro cofre.
#[cfg(test)]
pub(crate) static FALHA_ANTES_DA_TROCA: std::sync::Mutex<Option<std::path::PathBuf>> =
    std::sync::Mutex::new(None);

/// Diretório onde mora o cofre. Um caminho relativo nu (`vault.json`) tem
/// `parent() == Some("")`, que não é diretório nenhum: `set_permissions("")`
/// falharia com `ENOENT`. Nesse caso o diretório é o corrente (`.`).
fn diretorio_do_cofre(path: &Path) -> Option<&Path> {
    path.parent().map(|p| {
        if p.as_os_str().is_empty() {
            Path::new(".")
        } else {
            p
        }
    })
}

/// Garante que o diretório do cofre existe e é privado **sem tocar em
/// diretório alheio**.
///
/// O diretório que o próprio cofre cria nasce `0700` pela política única do
/// workspace ([`garraia_common::fs_perms::create_secret_dir`]). Um pai que já
/// existia (`/tmp`, `~/.config`) não é nosso: apertá-lo mudaria as permissões
/// de um diretório compartilhado — e num runner o `chmod` de `/tmp` chega a
/// falhar com `EPERM`, derrubando o `save`. Nesses casos a garantia é o
/// arquivo `0600`, que é onde a credencial mora; o diretório fica como está.
fn criar_diretorio_privado(parent: &Path) -> Result<(), CredentialError> {
    if parent.is_dir() {
        return Ok(());
    }

    garraia_common::fs_perms::create_secret_dir(parent).map_err(|e| {
        CredentialError::Io(format!(
            "failed to create vault directory {}: {e}",
            parent.display()
        ))
    })
}

/// Grava `conteudo` em `path` por troca atômica: escreve um temporário no
/// **mesmo diretório** (mesmo sistema de arquivos), sincroniza, e só então
/// renomeia sobre o arquivo final. Uma falha em qualquer passo remove o
/// temporário e deixa o cofre anterior intacto.
///
/// No Unix o arquivo nasce `0600` e o diretório criado pelo cofre nasce
/// `0700`; nos demais alvos o temporário é criado com `create_new` e a troca
/// usa o caminho de reserva de [`substituir_arquivo`].
fn gravar_atomico(path: &Path, conteudo: &[u8]) -> Result<(), CredentialError> {
    use std::io::Write;

    let parent = diretorio_do_cofre(path).ok_or_else(|| {
        CredentialError::Io(format!("vault path has no parent: {}", path.display()))
    })?;

    // O diretório que o cofre cria nasce privado; um que já existia fica como
    // está (ver [`criar_diretorio_privado`]) e a garantia é o arquivo `0600`.
    criar_diretorio_privado(parent)?;

    let nome = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "vault.json".to_string());
    let sufixo = crate::random_bytes::<8>()
        .map_err(|_| CredentialError::Crypto("failed to generate temp suffix".into()))?;
    let hex: String = sufixo.iter().map(|b| format!("{b:02x}")).collect();
    let temporario = parent.join(format!(".{nome}.tmp-{hex}"));

    let resultado = (|| -> Result<(), CredentialError> {
        let mut opcoes = std::fs::OpenOptions::new();
        opcoes.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opcoes.mode(0o600);
        }
        let mut arquivo = opcoes.open(&temporario).map_err(|e| {
            CredentialError::Io(format!(
                "failed to create vault temp {}: {e}",
                temporario.display()
            ))
        })?;
        arquivo.write_all(conteudo).map_err(|e| {
            CredentialError::Io(format!(
                "failed to write vault temp {}: {e}",
                temporario.display()
            ))
        })?;
        arquivo.sync_all().map_err(|e| {
            CredentialError::Io(format!(
                "failed to sync vault temp {}: {e}",
                temporario.display()
            ))
        })?;
        drop(arquivo);

        #[cfg(test)]
        {
            let mut alvo = FALHA_ANTES_DA_TROCA
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if alvo.as_deref() == Some(path) {
                *alvo = None;
                return Err(CredentialError::Crypto(
                    "falha simulada antes da troca atomica".into(),
                ));
            }
        }

        substituir_arquivo(&temporario, path)?;

        // Durabilidade da troca: sem o sync do diretório o rename pode não
        // sobreviver a uma queda logo depois do save.
        #[cfg(unix)]
        {
            let dir = std::fs::File::open(parent).map_err(|e| {
                CredentialError::Io(format!(
                    "failed to open vault directory {}: {e}",
                    parent.display()
                ))
            })?;
            dir.sync_all().map_err(|e| {
                CredentialError::Io(format!(
                    "failed to sync vault directory {}: {e}",
                    parent.display()
                ))
            })?;
        }

        Ok(())
    })();

    if resultado.is_err() {
        let _ = std::fs::remove_file(&temporario);
    }
    resultado
}

/// Troca o temporário pelo arquivo final. No Unix o `rename` substitui
/// atomicamente. No Windows o rename não sobrescreve: o anterior vai para um
/// `.bak-troca` e é restaurado se a segunda troca falhar.
fn substituir_arquivo(temporario: &Path, destino: &Path) -> Result<(), CredentialError> {
    match std::fs::rename(temporario, destino) {
        Ok(()) => Ok(()),
        Err(primeiro) => {
            #[cfg(windows)]
            {
                if destino.exists() {
                    let backup = destino.with_extension("bak-troca");
                    std::fs::rename(destino, &backup).map_err(|e| {
                        CredentialError::Io(format!(
                            "failed to move previous vault {} aside: {e}",
                            destino.display()
                        ))
                    })?;
                    return match std::fs::rename(temporario, destino) {
                        Ok(()) => {
                            let _ = std::fs::remove_file(&backup);
                            Ok(())
                        }
                        Err(segundo) => {
                            let _ = std::fs::rename(&backup, destino);
                            Err(CredentialError::Io(format!(
                                "failed to replace vault {}: {segundo}",
                                destino.display()
                            )))
                        }
                    };
                }
            }
            Err(CredentialError::Io(format!(
                "failed to replace vault {}: {primeiro}",
                destino.display()
            )))
        }
    }
}

/// Canonical environment variable carrying the credential-vault passphrase.
pub const VAULT_PASSPHRASE_ENV: &str = "GARRAIA_VAULT_PASSPHRASE";

/// Deprecated mixed-case spelling of [`VAULT_PASSPHRASE_ENV`]. Historically it
/// only fed the JWT-secret fallback in `garraia-config::auth`, so exporting it
/// with the intent of unlocking the vault failed silently (issue #824). It is
/// now accepted here as a fallback so a casing slip no longer strands the
/// operator, but the canonical all-caps spelling always wins.
pub const VAULT_PASSPHRASE_ENV_LEGACY: &str = "GarraIA_VAULT_PASSPHRASE";

/// Read the vault passphrase from the environment: the canonical
/// [`VAULT_PASSPHRASE_ENV`] first, then the deprecated mixed-case
/// [`VAULT_PASSPHRASE_ENV_LEGACY`] with a deprecation warning. Empty values
/// count as unset on both tiers, matching the key-resolution convention in
/// `garraia-config::provider_keys` (an empty passphrase cannot open a vault).
pub fn vault_passphrase_from_env() -> Option<String> {
    if let Some(v) = std::env::var(VAULT_PASSPHRASE_ENV)
        .ok()
        .filter(|v| !v.is_empty())
    {
        return Some(v);
    }
    let legacy = std::env::var(VAULT_PASSPHRASE_ENV_LEGACY)
        .ok()
        .filter(|v| !v.is_empty())?;
    warn!(
        "vault passphrase read from deprecated mixed-case {VAULT_PASSPHRASE_ENV_LEGACY}; \
         prefer the canonical {VAULT_PASSPHRASE_ENV} spelling"
    );
    Some(legacy)
}

/// Try to load a credential from the vault, returning `None` if the vault
/// doesn't exist or can't be opened (no passphrase prompt in server mode).
pub fn try_vault_get(vault_path: &Path, key: &str) -> Option<String> {
    if !CredentialVault::exists(vault_path) {
        return None;
    }
    // In server mode we cannot prompt for a passphrase, so try the
    // environment (canonical spelling, then the deprecated mixed-case
    // alias) as a fallback.
    let passphrase = vault_passphrase_from_env()?;
    match CredentialVault::open(vault_path, &passphrase) {
        Ok(vault) => vault.get(key).map(|s| s.to_string()),
        Err(e) => {
            warn!("could not open credential vault: {e}");
            None
        }
    }
}

/// Try to store a credential in the vault, returning `true` on success.
/// Falls back silently if the vault passphrase is not available or the vault
/// cannot be opened/created. This is intended for best-effort key persistence
/// at runtime (e.g. when a user adds a provider via the web UI).
pub fn try_vault_set(vault_path: &Path, key: &str, value: &str) -> bool {
    let Some(passphrase) = vault_passphrase_from_env() else {
        return false;
    };

    let mut vault = if CredentialVault::exists(vault_path) {
        match CredentialVault::open(vault_path, &passphrase) {
            Ok(v) => v,
            Err(e) => {
                warn!("try_vault_set: could not open vault: {e}");
                return false;
            }
        }
    } else {
        match CredentialVault::create(vault_path, &passphrase) {
            Ok(v) => v,
            Err(e) => {
                warn!("try_vault_set: could not create vault: {e}");
                return false;
            }
        }
    };

    vault.set(key, value);
    match vault.save() {
        Ok(()) => {
            info!("stored credential '{key}' in vault");
            true
        }
        Err(e) => {
            warn!("try_vault_set: failed to save vault: {e}");
            false
        }
    }
}

/// Try to remove all vault credentials whose key starts with `prefix`.
/// Returns the number of keys removed, or `0` on any error.
pub fn try_vault_delete_prefix(vault_path: &Path, prefix: &str) -> usize {
    let Some(passphrase) = vault_passphrase_from_env() else {
        return 0;
    };
    if !CredentialVault::exists(vault_path) {
        return 0;
    }
    let mut vault = match CredentialVault::open(vault_path, &passphrase) {
        Ok(v) => v,
        Err(e) => {
            warn!("try_vault_delete_prefix: could not open vault: {e}");
            return 0;
        }
    };
    let keys: Vec<String> = vault
        .list_keys()
        .into_iter()
        .filter(|k| k.starts_with(prefix))
        .map(|k| k.to_string())
        .collect();
    let count = keys.len();
    for k in &keys {
        vault.remove(k);
    }
    if count > 0 {
        match vault.save() {
            Ok(()) => info!("removed {count} credential(s) with prefix '{prefix}' from vault"),
            Err(e) => {
                warn!("try_vault_delete_prefix: failed to save vault: {e}");
                return 0;
            }
        }
    }
    count
}

fn derive_key(passphrase: &str, salt: &[u8]) -> Vec<u8> {
    let iterations = NonZeroU32::new(PBKDF2_ITERATIONS).expect("iterations > 0");
    let mut key = vec![0u8; KEY_LEN];
    pbkdf2::derive(
        pbkdf2::PBKDF2_HMAC_SHA256,
        iterations,
        salt,
        passphrase.as_bytes(),
        &mut key,
    );
    key
}

fn make_aead_key(derived: &[u8]) -> Result<LessSafeKey, CredentialError> {
    let unbound = UnboundKey::new(&AES_256_GCM, derived)
        .map_err(|_| CredentialError::Crypto("failed to create AES key".into()))?;
    Ok(LessSafeKey::new(unbound))
}

#[derive(Debug, thiserror::Error)]
pub enum CredentialError {
    #[error("vault already exists: {0}")]
    AlreadyExists(String),
    #[error("wrong passphrase or corrupted vault")]
    WrongPassphrase,
    #[error("cryptographic error: {0}")]
    Crypto(String),
    #[error("vault format error: {0}")]
    Format(String),
    #[error("I/O error: {0}")]
    Io(String),
}

#[cfg(test)]
mod tests {
    #[test]
    fn caminho_relativo_nu_grava_no_diretorio_corrente() {
        use std::path::Path;
        assert_eq!(
            super::diretorio_do_cofre(Path::new("vault.json")),
            Some(Path::new("."))
        );
        assert_eq!(
            super::diretorio_do_cofre(Path::new("dir/vault.json")),
            Some(Path::new("dir"))
        );
        assert_eq!(super::diretorio_do_cofre(Path::new("/")), None);
    }

    use super::*;
    use std::fs;

    fn temp_vault_path(label: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "garraia-vault-test-{label}-{}-{nanos}.json",
            std::process::id()
        ))
    }

    #[test]
    fn create_open_round_trip() {
        let path = temp_vault_path("round-trip");
        let passphrase = "test-passphrase-123";

        let mut vault = CredentialVault::create(&path, passphrase).unwrap();
        vault.set("ANTHROPIC_API_KEY", "sk-ant-test");
        vault.set("OPENAI_API_KEY", "sk-openai-test");
        vault.save().unwrap();

        let vault2 = CredentialVault::open(&path, passphrase).unwrap();
        assert_eq!(vault2.get("ANTHROPIC_API_KEY"), Some("sk-ant-test"));
        assert_eq!(vault2.get("OPENAI_API_KEY"), Some("sk-openai-test"));
        assert_eq!(vault2.list_keys().len(), 2);

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn wrong_passphrase_fails() {
        let path = temp_vault_path("wrong-pass");
        let vault = CredentialVault::create(&path, "correct").unwrap();
        drop(vault);

        let result = CredentialVault::open(&path, "wrong");
        assert!(result.is_err());

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn remove_key() {
        let path = temp_vault_path("remove");

        let mut vault = CredentialVault::create(&path, "pass").unwrap();
        vault.set("key1", "val1");
        assert!(vault.remove("key1"));
        assert!(!vault.remove("key1")); // already removed
        assert!(vault.get("key1").is_none());

        let _ = fs::remove_file(&path);
    }

    // ── Issue #824: passphrase env-var spelling fallback ──────────────────
    //
    // These tests mutate the process-global environment, so they serialize
    // on a shared lock (same pattern as garraia-config::auth::tests) and
    // snapshot/restore both variables on exit.

    use std::sync::{LazyLock, Mutex};

    static ENV_LOCK: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));

    struct EnvSnapshot {
        canonical: Option<String>,
        legacy: Option<String>,
    }

    impl EnvSnapshot {
        fn capture_and_clear() -> Self {
            let snap = Self {
                canonical: std::env::var(VAULT_PASSPHRASE_ENV).ok(),
                legacy: std::env::var(VAULT_PASSPHRASE_ENV_LEGACY).ok(),
            };
            // SAFETY: ENV_LOCK held by caller.
            unsafe {
                std::env::remove_var(VAULT_PASSPHRASE_ENV);
                std::env::remove_var(VAULT_PASSPHRASE_ENV_LEGACY);
            }
            snap
        }
    }

    impl Drop for EnvSnapshot {
        fn drop(&mut self) {
            // SAFETY: ENV_LOCK still held while the test unwinds.
            unsafe {
                match self.canonical.take() {
                    Some(v) => std::env::set_var(VAULT_PASSPHRASE_ENV, v),
                    None => std::env::remove_var(VAULT_PASSPHRASE_ENV),
                }
                match self.legacy.take() {
                    Some(v) => std::env::set_var(VAULT_PASSPHRASE_ENV_LEGACY, v),
                    None => std::env::remove_var(VAULT_PASSPHRASE_ENV_LEGACY),
                }
            }
        }
    }

    #[test]
    fn passphrase_env_prefers_canonical_and_falls_back_to_legacy() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let _snapshot = EnvSnapshot::capture_and_clear();

        assert_eq!(vault_passphrase_from_env(), None, "unset ⇒ None");

        // SAFETY: ENV_LOCK held.
        unsafe { std::env::set_var(VAULT_PASSPHRASE_ENV_LEGACY, "legacy-pass") };
        assert_eq!(
            vault_passphrase_from_env().as_deref(),
            Some("legacy-pass"),
            "mixed-case alias must unlock the vault when canonical is unset"
        );

        unsafe { std::env::set_var(VAULT_PASSPHRASE_ENV, "canonical-pass") };
        assert_eq!(
            vault_passphrase_from_env().as_deref(),
            Some("canonical-pass"),
            "canonical spelling must win when both are set"
        );

        // Empty values count as unset on both tiers.
        unsafe {
            std::env::set_var(VAULT_PASSPHRASE_ENV, "");
            std::env::set_var(VAULT_PASSPHRASE_ENV_LEGACY, "");
        }
        assert_eq!(vault_passphrase_from_env(), None, "empty ⇒ None");
    }

    #[test]
    fn try_vault_get_accepts_legacy_spelling() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let _snapshot = EnvSnapshot::capture_and_clear();

        let path = temp_vault_path("legacy-env");
        let mut vault = CredentialVault::create(&path, "legacy-pass").unwrap();
        vault.set("ANTHROPIC_API_KEY", "sk-ant-legacy");
        vault.save().unwrap();

        // The #824 trap: only the mixed-case spelling exported. Before the
        // fix this returned None and the provider was skipped at boot.
        // SAFETY: ENV_LOCK held.
        unsafe { std::env::set_var(VAULT_PASSPHRASE_ENV_LEGACY, "legacy-pass") };
        assert_eq!(
            try_vault_get(&path, "ANTHROPIC_API_KEY").as_deref(),
            Some("sk-ant-legacy"),
            "mixed-case-only export must now unlock the vault"
        );

        let _ = fs::remove_file(&path);
    }

    // ── #2087: gravação atômica e permissões restritas ───────────────────
    //
    // O cofre guarda a única credencial válida de uma instalação. Um `write`
    // direto no arquivo final trunca o conteúdo antes de gravar: uma queda no
    // meio do `save` deixa o cofre ilegível e a credencial perdida. E o
    // arquivo nasce com a permissão do umask (0644), legível por qualquer
    // usuário do host. Os testes abaixo fixam as duas garantias.

    fn temp_vault_dir_path(label: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "garraia-vault-dir-{label}-{}-{nanos}",
            std::process::id()
        ))
    }

    fn temp_vault_dir(label: &str) -> PathBuf {
        let dir = temp_vault_dir_path(label);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn entradas_do_diretorio(dir: &Path) -> Vec<String> {
        let mut nomes: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        nomes.sort();
        nomes
    }

    #[cfg(unix)]
    #[test]
    fn save_torna_cofre_e_diretorio_privados() {
        use std::os::unix::fs::PermissionsExt;

        // O diretório NÃO pré-existe: o `save` o cria, e é esse diretório
        // criado pelo cofre que deve nascer 0700.
        let dir = temp_vault_dir_path("perm");
        let path = dir.join("vault.json");

        let mut vault = CredentialVault::create(&path, "pass").unwrap();
        vault.set("ANTHROPIC_API_KEY", "sk-ant-test");
        vault.save().unwrap();

        let modo_cofre = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(modo_cofre, 0o600, "cofre deve ficar 0600, nunca 0644");

        let modo_dir = fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
        assert_eq!(modo_dir, 0o700, "diretório do cofre deve ficar 0700");

        let _ = fs::remove_dir_all(&dir);
    }

    // Regressão que só apareceu no CI: o cofre dentro de `/tmp` direto fazia o
    // `save` tentar apertar um diretório que não é dele (`/tmp` é do root no
    // runner) e o `save` falhava com EPERM. Um cofre em diretório
    // pré-existente e compartilhado (`/tmp`, `~/.config`) não pode ter as
    // permissões trocadas — só o arquivo é nosso.
    #[cfg(unix)]
    #[test]
    fn save_nao_mexe_nas_permissoes_de_diretorio_preexistente() {
        use std::os::unix::fs::PermissionsExt;

        let dir = temp_vault_dir("preexistente");
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
        let path = dir.join("vault.json");

        let mut vault = CredentialVault::create(&path, "pass").unwrap();
        vault.set("ANTHROPIC_API_KEY", "sk-ant-test");
        vault.save().unwrap();

        let modo_dir = fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
        assert_eq!(
            modo_dir, 0o755,
            "save não pode apertar diretório que já existia e não é exclusivo do cofre"
        );
        let modo_cofre = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(
            modo_cofre, 0o600,
            "mesmo em diretório pré-existente o cofre é 0600"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_nao_deixa_arquivo_temporario_para_tras() {
        let dir = temp_vault_dir("temp-lixo");
        let path = dir.join("vault.json");

        let mut vault = CredentialVault::create(&path, "pass").unwrap();
        vault.set("ANTHROPIC_API_KEY", "sk-ant-test");
        vault.save().unwrap();

        assert_eq!(
            entradas_do_diretorio(&dir),
            vec!["vault.json".to_string()],
            "uma troca concluída não pode deixar temporário no diretório"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_falho_antes_da_troca_preserva_o_cofre_anterior() {
        let dir = temp_vault_dir("troca-falha");
        let path = dir.join("vault.json");
        let passphrase = "pass";

        let mut vault = CredentialVault::create(&path, passphrase).unwrap();
        vault.set("ANTHROPIC_API_KEY", "sk-ant-antiga");
        vault.save().unwrap();

        // Injeta a falha depois de o temporário estar gravado e antes da
        // troca: é exatamente a janela em que um `write` direto já teria
        // truncado o cofre.
        vault.set("OPENAI_API_KEY", "sk-nova");
        *FALHA_ANTES_DA_TROCA
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(path.clone());
        let erro = vault.save();
        assert!(erro.is_err(), "a falha injetada deve ser propagada");

        assert_eq!(
            entradas_do_diretorio(&dir),
            vec!["vault.json".to_string()],
            "o temporário da tentativa falha deve ser removido"
        );

        let relido = CredentialVault::open(&path, passphrase).unwrap();
        assert_eq!(
            relido.get("ANTHROPIC_API_KEY"),
            Some("sk-ant-antiga"),
            "o cofre anterior precisa continuar legível e intacto"
        );
        assert_eq!(
            relido.get("OPENAI_API_KEY"),
            None,
            "a credencial da tentativa falha não pode aparecer como gravada"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn backup_do_cofre_reabre_com_a_mesma_passphrase() {
        let dir = temp_vault_dir("backup-reabre");
        let path = dir.join("vault.json");
        let destino = dir.join("backup.json");

        let mut vault = CredentialVault::create(&path, "pass").unwrap();
        vault.set("ANTHROPIC_API_KEY", "«redacted:sk-…»");
        vault.set("TELEGRAM_BOT_TOKEN", "«redacted:123:…»");
        vault.save().unwrap();

        vault.backup(&destino, "pass").unwrap();

        let copia = CredentialVault::open(&destino, "pass").unwrap();
        assert_eq!(copia.get("ANTHROPIC_API_KEY"), Some("«redacted:sk-…»"));
        assert_eq!(copia.get("TELEGRAM_BOT_TOKEN"), Some("«redacted:123:…»"));

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let modo = fs::metadata(&destino).unwrap().permissions().mode() & 0o777;
            assert_eq!(modo, 0o600, "a cópia de segurança também é segredo");
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn backup_recusa_passphrase_que_nao_abre_e_nao_deixa_copia() {
        let dir = temp_vault_dir("backup-passphrase");
        let path = dir.join("vault.json");
        let destino = dir.join("backup.json");

        let mut vault = CredentialVault::create(&path, "certa").unwrap();
        vault.set("OPENAI_API_KEY", "sk-nova");
        vault.save().unwrap();

        // A cópia só é aceita se reabrir com a passphrase informada; sem essa
        // releitura um backup cifrado com outra chave ficaria no disco.
        let erro = vault.backup(&destino, "errada");
        assert!(
            erro.is_err(),
            "passphrase errada não pode gerar backup aceito"
        );
        assert!(!destino.exists(), "cópia não verificada é removida");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn backup_nao_sobrescreve_o_proprio_cofre() {
        let dir = temp_vault_dir("backup-proprio");
        let path = dir.join("vault.json");

        let mut vault = CredentialVault::create(&path, "pass").unwrap();
        vault.set("OPENAI_API_KEY", "sk-original");
        vault.save().unwrap();

        let erro = vault.backup(&path, "pass");
        assert!(erro.is_err(), "o destino não pode ser o cofre em uso");
        let relido = CredentialVault::open(&path, "pass").unwrap();
        assert_eq!(relido.get("OPENAI_API_KEY"), Some("sk-original"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn restaurar_preserva_o_cofre_atual_antes_de_substituir() {
        let dir = temp_vault_dir("restaurar-preserva");
        let path = dir.join("vault.json");
        let destino = dir.join("backup.json");

        let mut vault = CredentialVault::create(&path, "pass").unwrap();
        vault.set("OPENAI_API_KEY", "sk-antiga");
        vault.save().unwrap();
        vault.backup(&destino, "pass").unwrap();

        // Credencial gravada DEPOIS do backup não pode ser descartada sem
        // deixar caminho de volta: restaurar é uma troca, não uma amputação.
        vault.set("OPENAI_API_KEY", "sk-nova");
        vault.save().unwrap();

        CredentialVault::restore(&destino, &path, "pass").unwrap();
        assert_eq!(
            CredentialVault::open(&path, "pass")
                .unwrap()
                .get("OPENAI_API_KEY"),
            Some("sk-antiga")
        );

        let preservado = CredentialVault::open(&CredentialVault::caminho_preservado(&path), "pass")
            .expect("o cofre substituído fica guardado ao lado");
        assert_eq!(preservado.get("OPENAI_API_KEY"), Some("sk-nova"));

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let modo = fs::metadata(CredentialVault::caminho_preservado(&path))
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(modo, 0o600, "o cofre preservado continua sendo segredo");
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn restaurar_substitui_o_cofre_so_com_backup_verificado() {
        let dir = temp_vault_dir("restaurar");
        let path = dir.join("vault.json");
        let destino = dir.join("backup.json");
        let corrompido = dir.join("corrompido.json");

        let mut vault = CredentialVault::create(&path, "pass").unwrap();
        vault.set("OPENAI_API_KEY", "sk-antiga");
        vault.save().unwrap();
        vault.backup(&destino, "pass").unwrap();

        // O cofre atual muda depois do backup.
        vault.set("OPENAI_API_KEY", "sk-nova");
        vault.save().unwrap();

        // Backup que não decifra não toca no cofre atual.
        fs::write(
            &corrompido,
            "{\"salt\":\"x\",\"nonce\":\"y\",\"ciphertext\":\"z\"}",
        )
        .unwrap();
        assert!(CredentialVault::restore(&corrompido, &path, "pass").is_err());
        let intacto = CredentialVault::open(&path, "pass").unwrap();
        assert_eq!(intacto.get("OPENAI_API_KEY"), Some("sk-nova"));

        // Backup verificado restaura o estado anterior.
        let restaurado = CredentialVault::restore(&destino, &path, "pass").unwrap();
        assert_eq!(restaurado.get("OPENAI_API_KEY"), Some("sk-antiga"));
        let relido = CredentialVault::open(&path, "pass").unwrap();
        assert_eq!(relido.get("OPENAI_API_KEY"), Some("sk-antiga"));
        assert_eq!(
            entradas_do_diretorio(&dir)
                .into_iter()
                .filter(|n| n.contains("tmp-"))
                .count(),
            0,
            "restaurar não pode deixar temporário no diretório"
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
