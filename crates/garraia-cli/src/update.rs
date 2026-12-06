use std::fs;
use std::path::PathBuf;

use anyhow::{Context, Result, bail};

use crate::update_scan::{BINARY_NAMES, report_other_binaries};

const GITHUB_REPO: &str = "michelbr84/GarraRUST";
const RELEASES_API: &str = "https://api.github.com/repos/michelbr84/GarraRUST/releases/latest";
const UPDATE_CHECK_FILE: &str = "update-check.json";
const CHECK_TTL_SECS: u64 = 86400; // 24 hours

/// Cached update check result.
#[derive(serde::Serialize, serde::Deserialize)]
struct UpdateCheck {
    latest_version: String,
    release_notes: String,
    checked_at: u64,
}

/// GitHub release API response (only the fields we need).
#[derive(serde::Deserialize)]
struct GitHubRelease {
    tag_name: String,
    body: Option<String>,
    assets: Vec<GitHubAsset>,
}

#[derive(serde::Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
}

fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

fn cache_path() -> PathBuf {
    garraia_config::ConfigLoader::default_config_dir().join(UPDATE_CHECK_FILE)
}

/// Return the asset name for the current platform.
fn platform_asset_name() -> Result<&'static str> {
    asset_name_for(std::env::consts::OS, std::env::consts::ARCH)
}

/// Map an (os, arch) pair onto the release asset name. These names are the
/// compatibility surface of every release (CLAUDE.md, regra 15): they never
/// change, and every entry needs a `<asset>.sha256` sibling published with it.
/// `garraia-windows-aarch64.exe` exists from v0.3.4 onward; a native ARM64
/// binary asking for it against an older release fails with "no asset for
/// this platform", which is accurate — those releases only served ARM64 via
/// the x86_64 binary under emulation. `garraia-android-aarch64` (bionic,
/// Termux) exists from v0.3.6 onward (ADR 0016).
///
/// A tabela mora no núcleo (`garraia-desktop-core::instalacao::artefato`)
/// desde o Garra Setup (#2085): o assistente precisa do mesmo mapa, e duas
/// cópias de uma superfície de compatibilidade divergem.
fn asset_name_for(os: &str, arch: &str) -> Result<&'static str> {
    garraia_desktop_core::instalacao::artefato::nome_asset(os, arch)
        .map_err(|e| anyhow::anyhow!(e.to_string()))
}

/// Strip leading 'v' from a version tag.
pub(crate) fn strip_v(tag: &str) -> &str {
    tag.strip_prefix('v').unwrap_or(tag)
}

/// Fetch the latest release info from GitHub.
async fn fetch_latest_release(client: &reqwest::Client) -> Result<GitHubRelease> {
    let resp = client
        .get(RELEASES_API)
        .header("user-agent", format!("garraia/{}", current_version()))
        .header("accept", "application/vnd.github+json")
        .send()
        .await
        .context("failed to reach GitHub releases API")?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        bail!("GitHub API returned {status}: {body}");
    }

    resp.json::<GitHubRelease>()
        .await
        .context("failed to parse GitHub release response")
}

/// O binario instalado: o que `update` troca, `rollback` restaura e a varredura
/// do #1030 exclui como "o proprio". E `std::env::current_exe()` RESOLVIDO ate
/// o arquivo real — e esta e a unica chamada dele neste modulo (um teste varre
/// o fonte).
///
/// #1328: os instaladores deixam `garra` como symlink para `garraia`. No
/// Linux/Termux `current_exe()` le `/proc/self/exe`, que o kernel devolve ja
/// resolvido, e no Windows o shim `garra.cmd` executa `garraia.exe` direto —
/// nos dois o link nunca chega aqui. No macOS, porem, o valor vem de
/// `_NSGetExecutablePath`, que a dyld(3) documenta como "may be a symbolic
/// link and not the real file": sem resolver, `garra update` gravaria o
/// binario novo POR CIMA DO LINK — `garra` vira arquivo real na versao nova,
/// `garraia` fica na antiga, e o instalador, ao reencontrar um arquivo real,
/// se recusa a tocar nele. O par que o link existe para manter unido se
/// separa de vez. Canonizar aqui fecha isso em todo SO; no Windows o unico
/// efeito colateral e cosmetico (`\\?\C:\...` nas mensagens), e todas as
/// operacoes de arquivo abaixo aceitam essa forma.
pub(crate) fn installed_exe() -> Result<PathBuf> {
    let exe = std::env::current_exe().context("cannot determine current executable path")?;
    resolve_exe_path(exe)
}

/// A metade pura de `installed_exe`: segue symlinks ate o arquivo real, para
/// que `.old`, `.new` e o `rename` final caiam AO LADO DO BINARIO, nunca do
/// alias. Separada para o teste montar `garra -> garraia` num tempdir.
fn resolve_exe_path(exe: PathBuf) -> Result<PathBuf> {
    fs::canonicalize(&exe)
        .with_context(|| format!("cannot resolve current executable path {}", exe.display()))
}

/// Run `garraia update`. Returns Ok(true) if an update was applied.
pub async fn run_update(yes: bool) -> Result<bool> {
    let client = reqwest::Client::new();
    let release = fetch_latest_release(&client).await?;

    let latest = strip_v(&release.tag_name);
    let current = current_version();

    // #1772: o #1320 corrigiu o convite para rebaixar no AVISO
    // (`check_for_update_notice`), mas o `update` em si continuou comparando
    // por igualdade — um binario a frente do canal (`0.5.0` contra `latest`
    // `0.4.10`, o caso do rc1) recebia "Update to v0.4.10? [Y/n]" com
    // default(true). Mesmo gate do aviso: so `latest > current` oferece.
    if !release_is_newer(current, latest) {
        if latest == current {
            println!("Already up to date (v{current}).");
        } else {
            println!(
                "You are running v{current}, which is newer than the stable channel (v{latest}). Nothing to do."
            );
        }
        save_check_cache(latest, release.body.as_deref().unwrap_or(""));
        return Ok(false);
    }

    println!("Current version:   v{current}");
    println!("Latest version:    v{latest}");
    println!();

    // Show release notes (truncated)
    if let Some(notes) = &release.body {
        let preview: String = notes.lines().take(20).collect::<Vec<_>>().join("\n");
        println!("Release notes:");
        println!("{preview}");
        if notes.lines().count() > 20 {
            println!(
                "  ... (truncated, see https://github.com/{GITHUB_REPO}/releases/tag/{})",
                release.tag_name
            );
        }
        println!();
    }

    // Confirm unless --yes
    if !yes {
        let confirm = dialoguer::Confirm::new()
            .with_prompt(format!("Update to v{latest}?"))
            .default(true)
            .interact()
            .context("failed to read confirmation")?;

        if !confirm {
            println!("Update cancelled.");
            return Ok(false);
        }
    }

    // Find the right asset. O manifesto é entrada não confiável: o núcleo
    // (#2085) exige unicidade, URL canônica da release e o `.sha256` irmão
    // com o nome exato — não basta o primeiro asset que casar o nome.
    let asset_name = platform_asset_name()?;
    let candidatos: Vec<garraia_desktop_core::instalacao::artefato::Asset> = release
        .assets
        .iter()
        .map(|a| garraia_desktop_core::instalacao::artefato::Asset {
            name: a.name.clone(),
            url: a.browser_download_url.clone(),
        })
        .collect();
    let escolha = garraia_desktop_core::instalacao::artefato::selecionar(
        &candidatos,
        &release.tag_name,
        asset_name,
    )
    .context("release assets rejected by the official-artifact check")?;

    // Download binary
    println!("Downloading {asset_name}...");
    let binary_bytes = client
        .get(&escolha.url_asset)
        .header("user-agent", format!("garraia/{current}"))
        .send()
        .await
        .context("failed to download binary")?
        .bytes()
        .await
        .context("failed to read binary bytes")?;

    // Verify checksum
    print!("Verifying checksum...");
    let cs_text = client
        .get(&escolha.url_checksum)
        .header("user-agent", format!("garraia/{current}"))
        .send()
        .await
        .context("failed to download checksum")?
        .text()
        .await
        .context("failed to read checksum")?;

    let expected_hash =
        garraia_desktop_core::instalacao::artefato::le_checksum(&cs_text, asset_name)
            .context("invalid checksum file")?;

    use std::fmt::Write;
    let digest = sha256_digest(&binary_bytes);
    let mut actual_hash = String::with_capacity(64);
    for byte in &digest {
        write!(&mut actual_hash, "{byte:02x}").unwrap();
    }

    if let Err(divergencia) = garraia_desktop_core::instalacao::artefato::conferir_integridade(
        &expected_hash,
        &actual_hash,
    ) {
        bail!("{divergencia}\n\nDownload may be corrupted. Update aborted.");
    }
    println!(" ok");

    // Locate current binary -- resolved past the `garra` alias, see installed_exe.
    let current_exe = installed_exe()?;
    let backup_path = current_exe.with_extension("old");

    // Write new binary to temp file
    let temp_path = current_exe.with_extension("new");
    fs::write(&temp_path, &binary_bytes).context("failed to write new binary")?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&temp_path, fs::Permissions::from_mode(0o755))
            .context("failed to set executable permissions")?;

        // Backup current binary
        if current_exe.exists() {
            fs::copy(&current_exe, &backup_path).context("failed to backup current binary")?;
            println!("Backed up current binary to {}", backup_path.display());
        }

        // Atomic replace
        fs::rename(&temp_path, &current_exe).context("failed to replace binary")?;
    }

    #[cfg(windows)]
    {
        // Windows replacement strategy:
        // 1. Remove old backup if exists (rename target must not exist)
        if backup_path.exists() {
            let _ = fs::remove_file(&backup_path);
        }

        // 2. Rename current to backup (this works even if running)
        if current_exe.exists() {
            fs::rename(&current_exe, &backup_path)
                .context("failed to move current binary to backup")?;
            println!("Backed up current binary to {}", backup_path.display());
        }

        // 3. Rename new to current
        if let Err(e) = fs::rename(&temp_path, &current_exe) {
            // Rollback attempt if rename fails
            let _ = fs::rename(&backup_path, &current_exe);
            return Err(e).context("failed to replace binary");
        }
    }

    // Update cache
    save_check_cache(latest, release.body.as_deref().unwrap_or(""));

    println!();
    println!("Updated to v{latest}.");
    println!("Restart the daemon to apply: garraia restart");

    // #1030: o update so troca ESTE binario. Um `/usr/bin/garraia` de outra
    // instalacao segue no PATH, intocado e sem aviso — e e ele que scripts,
    // cron e terminais com PATH diferente passam a rodar.
    if let Some(report) = report_other_binaries(&current_exe, latest).await {
        println!();
        println!("{report}");
    }

    Ok(true)
}

/// Run `garraia update --check-binaries`: so a varredura do PATH, sem rede.
pub async fn run_check_binaries() -> Result<()> {
    let current_exe = installed_exe()?;
    match report_other_binaries(&current_exe, current_version()).await {
        Some(report) => println!("{report}"),
        None => println!(
            "Nenhum outro binario {} no PATH alem de {}.",
            BINARY_NAMES.join("/"),
            current_exe.display()
        ),
    }
    Ok(())
}

/// Run `garraia rollback`.
pub fn run_rollback() -> Result<()> {
    let current_exe = installed_exe()?;
    let backup_path = current_exe.with_extension("old");

    if !backup_path.exists() {
        bail!(
            "no backup found at {}. Nothing to roll back to.",
            backup_path.display()
        );
    }

    #[cfg(windows)]
    restore_backup_via_aside(&current_exe, &backup_path)?;
    #[cfg(not(windows))]
    fs::rename(&backup_path, &current_exe).context("failed to restore backup")?;

    println!("Rolled back to previous version.");
    println!("Restart the daemon to apply: garraia restart");

    Ok(())
}

/// Restaura `backup` sobre `current` sem renomear por cima de uma imagem em
/// execucao (#1720). No Windows isso falha com "Access is denied" quando
/// `current` e o proprio processo; mover o atual para o lado funciona mesmo
/// rodando, e so depois o backup toma o lugar — a mesma estrategia do
/// `run_update`, com desfazer se o segundo passo falhar.
#[cfg(any(windows, test))]
fn restore_backup_via_aside(current: &std::path::Path, backup: &std::path::Path) -> Result<()> {
    let aside = current.with_extension("rollback");
    // Sobra de um rollback anterior (ainda mapeada na epoca): o alvo do
    // rename nao pode existir.
    if aside.exists() {
        let _ = fs::remove_file(&aside);
    }

    let moved = current.exists();
    if moved {
        fs::rename(current, &aside).context("failed to move current binary aside")?;
    }

    if let Err(e) = fs::rename(backup, current) {
        if moved {
            let _ = fs::rename(&aside, current);
        }
        return Err(e).context("failed to restore backup");
    }

    // Best-effort: no Windows o arquivo ainda pode estar em uso.
    let _ = fs::remove_file(&aside);
    Ok(())
}

/// Check for updates (non-blocking, cached). Returns a message if an update
/// is available, or None.
pub fn check_for_update_notice() -> Option<String> {
    if std::env::var("GARRAIA_NO_UPDATE_CHECK").is_ok() {
        return None;
    }

    let cache = read_check_cache()?;
    let current = current_version();
    let latest = strip_v(&cache.latest_version);

    if release_is_newer(current, latest) {
        Some(format!(
            "Update available: v{current} -> v{latest}  —  run `garraia update`"
        ))
    } else {
        None
    }
}

/// `latest` e uma release **mais nova** que `current`? (#1320)
///
/// A comparacao antiga era `latest != current`: qualquer binario a frente da
/// ultima release publicada — build de um branch de release, RC, ou a janela
/// entre o merge do bump e o tag — recebia um convite para REBAIXAR
/// (`v0.4.3 -> v0.4.2`). Aqui as duas versoes sao lidas como `X.Y.Z` e so
/// `latest > current` anuncia update. Sufixo de pre-release (`0.5.0-rc1`) ou
/// texto que nao parseia caem no comportamento antigo (desigualdade), para o
/// aviso nunca sumir por causa de um formato inesperado — o que e conservador
/// no sentido certo: em caso de duvida, avisa.
fn release_is_newer(current: &str, latest: &str) -> bool {
    match (parse_release(current), parse_release(latest)) {
        (Some(cur), Some(lat)) => lat > cur,
        _ => latest != current,
    }
}

/// `X.Y.Z` -> `(X, Y, Z)`; `None` para qualquer outra forma (pre-release,
/// build metadata, campos a mais ou a menos, nao-numerico).
fn parse_release(v: &str) -> Option<(u64, u64, u64)> {
    let mut it = v.trim().split('.');
    let x = it.next()?.parse::<u64>().ok()?;
    let y = it.next()?.parse::<u64>().ok()?;
    let z = it.next()?.parse::<u64>().ok()?;
    if it.next().is_some() {
        return None;
    }
    Some((x, y, z))
}

/// Spawn a background version check that updates the cache file.
/// Does not block. Failures are silently ignored.
pub fn spawn_background_check() {
    if std::env::var("GARRAIA_NO_UPDATE_CHECK").is_ok() {
        return;
    }

    // Skip if cache is fresh
    if let Some(cache) = read_check_cache() {
        let now = epoch_secs();
        if now.saturating_sub(cache.checked_at) < CHECK_TTL_SECS {
            return;
        }
    }

    tokio::spawn(async {
        let client = reqwest::Client::new();
        if let Ok(release) = fetch_latest_release(&client).await {
            let version = strip_v(&release.tag_name);
            save_check_cache(version, release.body.as_deref().unwrap_or(""));
        }
    });
}

fn read_check_cache() -> Option<UpdateCheck> {
    let path = cache_path();
    let contents = fs::read_to_string(&path).ok()?;
    serde_json::from_str(&contents).ok()
}

fn save_check_cache(version: &str, notes: &str) {
    let check = UpdateCheck {
        latest_version: version.to_string(),
        release_notes: notes.to_string(),
        checked_at: epoch_secs(),
    };
    if let Ok(json) = serde_json::to_string_pretty(&check) {
        let _ = fs::write(cache_path(), json);
    }
}

fn epoch_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

/// Simple SHA-256 using ring.
fn sha256_digest(data: &[u8]) -> [u8; 32] {
    use ring::digest;
    let d = digest::digest(&digest::SHA256, data);
    let mut out = [0u8; 32];
    out.copy_from_slice(d.as_ref());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // Regra 15 do CLAUDE.md: estes nomes são superfície de compatibilidade.
    // Renomear qualquer um quebra `garra update` de toda instalação em campo.
    #[test]
    fn asset_names_are_the_published_compatibility_surface() {
        let expected = [
            (("linux", "x86_64"), "garraia-linux-x86_64"),
            (("linux", "aarch64"), "garraia-linux-aarch64"),
            (("macos", "x86_64"), "garraia-macos-x86_64"),
            (("macos", "aarch64"), "garraia-macos-aarch64"),
            (("windows", "x86_64"), "garraia-windows-x86_64.exe"),
            (("windows", "aarch64"), "garraia-windows-aarch64.exe"),
            // bionic/Termux desde a v0.3.6 (ADR 0016).
            (("android", "aarch64"), "garraia-android-aarch64"),
        ];
        for ((os, arch), name) in expected {
            assert_eq!(asset_name_for(os, arch).unwrap(), name, "{os}/{arch}");
        }
    }

    #[test]
    fn unsupported_platforms_fail_instead_of_guessing() {
        for (os, arch) in [
            ("freebsd", "x86_64"),
            ("linux", "riscv64"),
            ("windows", "x86"),
        ] {
            let err = asset_name_for(os, arch).unwrap_err();
            assert!(
                err.to_string().contains("unsupported platform"),
                "{os}/{arch}: {err}"
            );
        }
    }

    // O download só prossegue quando existe o irmão `<asset>.sha256` com esse
    // nome exato na release — o formato derivado aqui é o contrato que o
    // release.yml cumpre ao gerar um `.sha256` por asset.
    #[test]
    fn checksum_sibling_name_appends_sha256_to_the_full_asset_name() {
        let asset = asset_name_for("windows", "aarch64").unwrap();
        assert_eq!(
            format!("{asset}.sha256"),
            "garraia-windows-aarch64.exe.sha256"
        );
    }

    #[test]
    fn current_platform_resolves_to_a_known_asset() {
        // Em qualquer alvo em que a suíte compile e rode hoje, o updater deve
        // resolver um nome — se um dia um alvo novo de CI cair no bail!, este
        // teste aponta direto para o mapa em asset_name_for.
        let name = platform_asset_name().unwrap();
        assert!(name.starts_with("garraia-"));
    }
}

#[cfg(test)]
mod update_notice_tests {
    use super::{parse_release, release_is_newer};

    /// #1320: a release publicada mais ANTIGA que o binario nao e update.
    #[test]
    fn binario_a_frente_da_release_nao_recebe_convite_para_rebaixar() {
        assert!(!release_is_newer("0.4.3", "0.4.2"));
        assert!(!release_is_newer("0.5.0", "0.4.9"));
        assert!(!release_is_newer("1.0.0", "0.99.99"));
    }

    #[test]
    fn release_mais_nova_anuncia_e_igual_nao() {
        assert!(release_is_newer("0.4.2", "0.4.3"));
        assert!(release_is_newer("0.4.9", "0.5.0"));
        assert!(
            release_is_newer("0.4.3", "0.4.10"),
            "comparacao numerica, nao lexica"
        );
        assert!(!release_is_newer("0.4.3", "0.4.3"));
    }

    /// Formato que nao e `X.Y.Z` cai na desigualdade de antes: em caso de
    /// duvida o aviso continua saindo, nunca somindo.
    #[test]
    fn forma_inesperada_cai_na_desigualdade_conservadora() {
        assert!(release_is_newer("0.4.3", "0.5.0-rc1"));
        assert!(release_is_newer("0.4.3-dev", "0.4.3"));
        assert!(!release_is_newer("0.4.3-dev", "0.4.3-dev"));
        assert_eq!(parse_release("0.4.3"), Some((0, 4, 3)));
        assert_eq!(parse_release("0.4"), None);
        assert_eq!(parse_release("0.4.3.1"), None);
        assert_eq!(parse_release("0.4.x"), None);
        assert_eq!(parse_release("0.5.0-rc1"), None);
    }

    /// #1772: o `run_update` compartilha o gate do aviso — o caso real do rc1
    /// (`0.5.0` instalado, canal em `0.4.10`) nao pode chegar ao prompt
    /// "Update to v0.4.10? [Y/n]". O corpo de `run_update` tem de citar
    /// `release_is_newer` antes de qualquer oferta; a igualdade so decide a
    /// frase ("Already up to date" vs "Nothing to do").
    #[test]
    fn run_update_sofre_o_mesmo_gate_do_aviso_antes_do_prompt() {
        let source = include_str!("update.rs");
        let corpo: String = source
            .split("pub async fn run_update")
            .nth(1)
            .and_then(|r| r.split("pub async fn run_check_binaries").next())
            .expect("corpo de run_update delimitado no fonte")
            .lines()
            // Comentarios fora da varredura (o texto acima cita o prompt).
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        let pos_gate = corpo
            .find("release_is_newer")
            .expect("run_update deve chamar release_is_newer");
        let pos_prompt = corpo
            .find("Update to v")
            .expect("o prompt de confirmacao deve existir");
        assert!(
            pos_gate < pos_prompt,
            "o gate release_is_newer tem de preceder o prompt de oferta"
        );
        assert!(
            !corpo[..pos_prompt].contains("Update to v"),
            "nenhuma frase de oferta antes do gate"
        );
    }
}

#[cfg(test)]
mod installed_exe_tests {
    use super::resolve_exe_path;

    /// #1328: o instalador deixa `garra -> garraia`. Rodando pelo alias, o
    /// update tem de trocar `garraia`, e `.old`/`.new` tem de nascer ao lado
    /// dele — nunca do link. (No Linux o kernel ja resolve `/proc/self/exe`;
    /// no macOS `_NSGetExecutablePath` pode devolver o link, e e por isso que
    /// a resolucao e explicita e fica testada aqui, onde a suite roda.)
    #[cfg(unix)]
    #[test]
    fn alias_symlink_resolve_para_o_binario_real() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("garraia");
        std::fs::write(&real, b"#!/bin/sh\n").unwrap();
        let alias = dir.path().join("garra");
        std::os::unix::fs::symlink("garraia", &alias).unwrap();

        let resolved = resolve_exe_path(alias).unwrap();
        assert_eq!(resolved, std::fs::canonicalize(&real).unwrap());
        assert_eq!(
            resolved.with_extension("old").file_name().unwrap(),
            "garraia.old",
            "o backup fica ao lado do binario, nao do alias"
        );
        assert_ne!(resolved.file_name().unwrap(), "garra");
    }

    /// Um caminho que nao resolve e erro com o caminho na mensagem — o update
    /// para ANTES de gravar um `.new` em lugar nenhum.
    #[test]
    fn caminho_que_nao_resolve_e_erro_nomeado() {
        let dir = tempfile::tempdir().unwrap();
        let ghost = dir.path().join("garra-que-nao-existe");
        let err = resolve_exe_path(ghost).unwrap_err();
        assert!(err.to_string().contains("garra-que-nao-existe"), "{err}");
    }

    /// Varre o fonte: `std::env::current_exe()` so pode aparecer dentro de
    /// `installed_exe`, que canoniza. Uma segunda chamada crua em qualquer
    /// caminho de escrita reabre a deriva `garra`/`garraia` no macOS.
    #[test]
    fn current_exe_cru_so_dentro_de_installed_exe() {
        let source = include_str!("update.rs");
        let production = source.split("#[cfg(test)]").next().unwrap_or(source);
        let calls = production
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .filter(|l| l.contains("std::env::current_exe()"))
            .count();
        assert_eq!(
            calls, 1,
            "update.rs deve chamar std::env::current_exe() exatamente uma vez, em installed_exe()"
        );
    }
}

#[cfg(test)]
mod rollback_tests {
    use super::restore_backup_via_aside;

    /// #1720: o backup toma o lugar do atual e o `.rollback` nao sobra.
    #[test]
    fn restaura_backup_e_limpa_o_lado() {
        let dir = tempfile::tempdir().unwrap();
        let current = dir.path().join("garraia");
        let backup = dir.path().join("garraia.old");
        std::fs::write(&current, b"novo").unwrap();
        std::fs::write(&backup, b"antigo").unwrap();

        restore_backup_via_aside(&current, &backup).unwrap();

        assert_eq!(std::fs::read(&current).unwrap(), b"antigo");
        assert!(!backup.exists());
        assert!(!dir.path().join("garraia.rollback").exists());
    }

    /// Falha ao trazer o backup desfaz: o binario atual volta ao lugar.
    #[test]
    fn falha_desfaz_e_mantem_o_atual() {
        let dir = tempfile::tempdir().unwrap();
        let current = dir.path().join("garraia");
        let backup = dir.path().join("garraia.old"); // nao existe
        std::fs::write(&current, b"novo").unwrap();

        assert!(restore_backup_via_aside(&current, &backup).is_err());
        assert_eq!(std::fs::read(&current).unwrap(), b"novo");
    }

    /// Sobra de rollback anterior nao bloqueia o proximo.
    #[test]
    fn sobra_de_rollback_anterior_nao_bloqueia() {
        let dir = tempfile::tempdir().unwrap();
        let current = dir.path().join("garraia");
        let backup = dir.path().join("garraia.old");
        std::fs::write(&current, b"novo").unwrap();
        std::fs::write(&backup, b"antigo").unwrap();
        std::fs::write(dir.path().join("garraia.rollback"), b"lixo").unwrap();

        restore_backup_via_aside(&current, &backup).unwrap();
        assert_eq!(std::fs::read(&current).unwrap(), b"antigo");
    }
}
