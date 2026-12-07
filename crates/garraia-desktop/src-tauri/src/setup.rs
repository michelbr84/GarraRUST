//! Casca Tauri do **Garra Setup** (#2084, S01).
//!
//! Fina de propósito, como o `onboarding.rs` (ADR 0021): toda decisão — validação
//! das escolhas, estados, dependências, invalidacão e checkpoint — mora em
//! [`garraia_desktop_core::setup`], puro e testado no CI normal. Este módulo só
//! faz o que precisa de processo e disco:
//!
//! - resolve o **diretório de configuração do produto** com o mesmo
//!   [`ConfigLoader::default_config_dir`] que o sidecar `garraia start` usa
//!   (respeita `GARRAIA_CONFIG_DIR` e o diretório legado `~/.garraia` — #1240);
//! - lê/grava `setup-escolhas.json` e `setup-checkpoint.json` **atômicamente**
//!   pelas funções do core, sem reimplementar validação nem formato;
//! - não recebe segredo nenhum: por construção o checkpoint não carrega
//!   credencial, e as escolhas só apontam canal, nunca token.
//!
//! A webview conversa por IPC com comandos de aplicação (o ACL do Tauri não
//! exige permissão para eles; a janela precisa estar numa capability — ver
//! `capabilities/setup.json`).

use std::path::{Path, PathBuf};

use garraia_config::ConfigLoader;
use garraia_desktop_core::setup::{self, CheckpointSetup, Escolhas};

/// Diretório de configuração/dados do produto, resolvido pelo mesmo loader do
/// gateway e da CLI. Nunca uma cópia local da regra: as duas pontas têm de
/// apontar para o mesmo arquivo, senão o Setup grava onde ninguém lê.
pub fn dir_do_produto() -> PathBuf {
    ConfigLoader::default_config_dir()
}

/// Lê as escolhas do Setup gravadas no diretório dado.
///
/// `Ok(None)` = documento ausente (Setup ainda não começou). Documento presente
/// e inválido é erro: retomar com "quase certo" é pior que não retomar.
pub fn escolhas_ler_em(dir: &Path) -> Result<Option<Escolhas>, String> {
    setup::ler_escolhas(dir).map_err(|e| format!("ler escolhas do Setup: {e}"))
}

/// Grava as escolhas do Setup de forma atômica, validando antes de tocar no
/// disco (o core recusa destino relativo, modelo vazio, etc.).
pub fn escolhas_gravar_em(dir: &Path, escolhas: &Escolhas) -> Result<(), String> {
    setup::gravar_escolhas(dir, escolhas).map_err(|e| format!("gravar escolhas do Setup: {e}"))
}

/// Lê o checkpoint de execução (estados por etapa). Ausente = ainda não há.
pub fn checkpoint_ler_em(dir: &Path) -> Result<Option<CheckpointSetup>, String> {
    setup::ler_checkpoint(dir).map_err(|e| format!("ler checkpoint do Setup: {e}"))
}

/// Grava o checkpoint de execução de forma atômica.
pub fn checkpoint_gravar_em(dir: &Path, cp: &CheckpointSetup) -> Result<(), String> {
    setup::gravar_checkpoint(dir, cp).map_err(|e| format!("gravar checkpoint do Setup: {e}"))
}

// ── Comandos IPC ────────────────────────────────────────────────────────────

#[tauri::command]
pub fn setup_escolhas_ler() -> Result<Option<Escolhas>, String> {
    escolhas_ler_em(&dir_do_produto())
}

#[tauri::command]
pub fn setup_escolhas_gravar(escolhas: Escolhas) -> Result<(), String> {
    escolhas_gravar_em(&dir_do_produto(), &escolhas)
}

#[tauri::command]
pub fn setup_checkpoint_ler() -> Result<Option<CheckpointSetup>, String> {
    checkpoint_ler_em(&dir_do_produto())
}

#[tauri::command]
pub fn setup_checkpoint_gravar(checkpoint: CheckpointSetup) -> Result<(), String> {
    checkpoint_gravar_em(&dir_do_produto(), &checkpoint)
}
