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
use garraia_desktop_core::setup::{
    self, CheckpointSetup, Divergencia, Escolhas, Etapa, Observacao,
};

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

/// O que o preparo da atualizacao devolve para a interface (#2085, S02).
#[derive(Debug, serde::Serialize)]
pub struct PreparoAtualizacao {
    /// Etapas herdadas da instalacao anterior nesta chamada.
    pub herdadas: Vec<Etapa>,
    /// Diferencas entre o checkpoint anterior e o que existe agora.
    pub divergencias: Vec<Divergencia>,
    /// Checkpoint ja gravado, para a interface continuar dali.
    pub checkpoint: CheckpointSetup,
}

/// Fatos do disco e do processo que alimentam [`Observacao`].
///
/// So leitura: diretorio do programa, `config.yml` no diretorio de dados (o
/// mesmo que o sidecar le) e gateway de pe. A versao vem do `/health` quando
/// o gateway responde — sem resposta, fica `None`, e o core trata "versao
/// desconhecida" como divergencia, nunca como "igual".
pub fn observacao_do_disco(
    escolhas: &Escolhas,
    dir: &Path,
    versao_gateway: Option<String>,
) -> Observacao {
    Observacao {
        versao_programa: versao_gateway,
        destino_presente: escolhas.destino.programa.is_dir(),
        config_presente: escolhas.destino.dados.join("config.yml").is_file(),
        gateway_rodando: crate::gateway::algum_rodando(dir),
    }
}

/// Prepara a jornada de atualizacao: le escolhas e checkpoint, herda o que a
/// instalacao anterior prova, reconcilia com o disco e grava o checkpoint
/// resultante. Recusa sem gravar nada quando o core recusa.
pub async fn preparar_atualizacao_em(dir: &Path) -> Result<PreparoAtualizacao, String> {
    let escolhas = escolhas_ler_em(dir)?
        .ok_or_else(|| "o Setup ainda nao tem escolhas gravadas".to_string())?;
    let checkpoint = checkpoint_ler_em(dir)?;
    let saude = crate::onboarding::gateway_saude().await;
    let obs = observacao_do_disco(&escolhas, dir, saude.versao);
    let preparo = setup::preparar_atualizacao(&escolhas, checkpoint, &obs)
        .map_err(|e| format!("preparar a atualizacao: {e}"))?;
    let novo = preparo.setup.checkpoint();
    checkpoint_gravar_em(dir, &novo)?;
    Ok(PreparoAtualizacao {
        herdadas: preparo.herdadas,
        divergencias: preparo.divergencias,
        checkpoint: novo,
    })
}

#[tauri::command]
pub async fn setup_atualizacao_preparar() -> Result<PreparoAtualizacao, String> {
    preparar_atualizacao_em(&dir_do_produto()).await
}
