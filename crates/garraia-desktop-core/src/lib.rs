//! Núcleo do GarraIA Desktop Control Center — **sem Tauri**.
//!
//! # Por que esta crate existe
//!
//! `garraia-desktop` (a casca Tauri) está excluída de *todos* os gates
//! obrigatórios de CI — clippy, build e test rodam com
//! `--exclude garraia-desktop`, porque o `build.rs` do Tauri exige GTK/webkit
//! que os runners não têm. Consequência registrada na issue #1181: a crate tem
//! **zero cobertura automatizada**. Construir o control center inteiro lá
//! dentro seria escrever milhares de linhas que ninguém sabe quando quebram.
//!
//! Esta crate é o outro lado dessa fronteira: toda a lógica que **não precisa**
//! de janela mora aqui, entra nos gates normais e tem teste. A casca Tauri fica
//! fina de propósito — janelas, bandeja, hotkeys, autostart, updater.
//!
//! Decisão em [`docs/adr/0021-garraia-desktop-control-center.md`], opção D.
//!
//! # Módulos
//!
//! - [`state`] — estado ligado/desligado dos módulos do desktop. Puro: sem
//!   relógio, sem I/O, sem thread. Mesmo padrão do `spinner.rs` da CLI, onde o
//!   estado só avança quando alguém o manda avançar.
//! - [`detect`] — detecção de agentes externos. **Leitura, nunca execução**:
//!   varre `PATH` e configs conhecidas e jamais roda um binário para descobrir
//!   quem ele é.
//! - [`locate`] — onde está o aplicativo desktop instalado. É o que permite a
//!   inversão de controle CLI→Desktop do `garra desktop` (M1 do #1181), e vive
//!   aqui para a casca poder reusar a mesma lista de caminhos sem uma segunda
//!   cópia dela.
//! - [`onboarding`] — maquina de estados do Assistente de Primeiro Uso (#1636):
//!   as telas do wizard de WhatsApp + persona, puras, mapeando os eventos
//!   NDJSON do `garra whatsapp link --machine`. Mesmo padrao do [`state`].
//! - [`setup`] — contrato de estados do Garra Setup (#2084): etapas com
//!   dependencias explicitas, invalidacao seletiva por mudanca de
//!   configuracao, conclusao so depois do teste de conversa e checkpoint
//!   sem segredos gravado com troca atomica.
//! - [`supervise`] — primitivos de supervisão de processo (launch / restart /
//!   kill / morte do filho junto com o pai), extraídos do `gateway.rs` da casca
//!   Tauri sem a dependência do Tauri.
//!
//! # O que esta crate não faz
//!
//! Não abre janela, não desenha, não fala com o gateway por HTTP e não
//! reimplementa os adapters do AgentDeck. O conteúdo das abas é servido pelo
//! gateway que o desktop já roda como sidecar (`/api/*`), e a aba de agentes é
//! **cliente** do AgentDeck.
//!
//! [`docs/adr/0021-garraia-desktop-control-center.md`]: https://github.com/michelbr84/GarraRUST/blob/main/docs/adr/0021-garraia-desktop-control-center.md

/// #1824: o assistente nao grava na config de outra instalacao sem
/// confirmacao explicita e backup.
pub mod config_alheia;
pub mod detect;
pub mod instalacao;
/// Job Object do Windows para conter o processo supervisionado (e sua arvore)
/// em morte abrupta do pai. So existe no Windows; no Unix o papel seria do
/// PDEATHSIG. Usado por [`supervise`].
#[cfg(windows)]
pub mod jobobject;
pub mod locate;
pub mod onboarding;
pub mod provedor;
// #2084 (S01 do Garra Setup): estados, dependencias, invalidacao e
// checkpoint atomico da jornada de instalacao/configuracao.
pub mod instancia;
pub mod setup;
// #2087 (S04 do Garra Setup): contrato do cofre de credenciais e troca
// verificada, sem queda para texto aberto.
pub mod credenciais;
#[cfg(test)]
mod credenciais_tests;
// #2087 (S04): adaptador de producao do cofre sobre o Secret Service do SO.
pub mod cofre_servico;
#[cfg(test)]
mod cofre_servico_tests;
// #2087 (S04-f): migracao da credencial legada (texto aberto) para o cofre,
// sem apagar a unica credencial valida antes de confirmar a nova.
pub mod credenciais_migracao;
// #2087 (S04-g): backup e restauracao da credencial protegida, no mesmo cofre
// do SO — nunca em arquivo ou texto aberto.
pub mod credenciais_backup;
#[cfg(test)]
mod credenciais_backup_tests;
// #2087 (S04-z): recuperacao da credencial a partir do backup confirmado —
// o backup deixa de ser so uma copia guardada e passa a ter caminho de volta.
pub mod credenciais_recuperacao;
#[cfg(test)]
mod credenciais_recuperacao_tests;
// #2087 (S04-h): alternativa criptografada propria quando o SO nao oferece
// chaveiro — cofre em arquivo cifrado, desbloqueio guiado por senha.
pub mod cofre_arquivo;
#[cfg(test)]
mod cofre_arquivo_tests;
#[cfg(test)]
mod credenciais_migracao_tests;
// #2087 (S04-f): fiacao da migracao — leitura do `api_key` legado do texto do
// `config.yml` e remocao da linha so depois do relato de sucesso.
#[cfg(test)]
mod credenciais_migracao_config_tests;
pub mod escrita_atomica;
#[cfg(test)]
mod escrita_atomica_tests;
// #2087 (S04-i): fiacao em disco — le o `config.yml` legado, migra para o cofre
// e grava o texto migrado atomicamente, conferindo o resultado relido.
pub mod credenciais_migracao_arquivo;
#[cfg(test)]
mod credenciais_migracao_arquivo_tests;
// #2087 (S04-n): o passo de inicio do Setup migra TODAS as chaves de provedor
// do `config.yml` legado e reescreve o arquivo uma unica vez.
pub mod credenciais_migracao_inicio;
#[cfg(test)]
mod credenciais_migracao_inicio_tests;
pub mod state;
pub mod supervise;

pub use detect::{AgentKind, Confidence, DetectedAgent, Detector, Evidence, Filesystem, RealFs};
#[cfg(windows)]
pub use jobobject::KillOnCloseJob;
pub use locate::{DESKTOP_BINARY, DesktopApp, EnvDirs, Locator, Platform, Source, install_dirs};
pub use onboarding::{
    ARQUIVO_ONBOARDING, EstiloPersona, EventoNdjson, FaseQr, Idioma, Modo, NOME_MAX_CHARS,
    Onboarding, OnboardingPersistido, Personalidade, Tela, VERSAO_PERSISTIDA, args_aplicar_modo,
    args_autorizar_numero, args_pareamento, arquivo_onboarding, montar_system_prompt,
    normalizar_numero, primeiro_uso, sanitizar_nome,
};
pub use state::{Desired, ModuleId, ModuleState, Modules, Power, PowerEvent};
pub use supervise::{
    CommandSpawner, ExitStatus, ProcessHandle, ProcessSpec, RestartPolicy, Spawner, SuperviseError,
    Supervisor,
};
