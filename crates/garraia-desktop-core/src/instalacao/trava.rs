//! Trava de instalação: uma operação por diretório de cada vez (#2085, S02).
//!
//! Dois assistentes podem tentar instalar ao mesmo tempo: o Desktop aberto
//! duas vezes, o updater automático junto de uma instalação manual, ou o
//! usuário repetindo o passo enquanto o download ainda roda. Sem uma trava,
//! os dois escrevem o mesmo arquivo e o resultado é um binário misturado.
//!
//! A trava é um arquivo no diretório de configuração, criado de forma atômica
//! e exclusiva. O conteúdo é o dono (`pid` e o instante da aquisição); nada
//! sensível. A semântica é **fail-closed**: arquivo ilegível não autoriza
//! assumir a instalação nem apagar a trava — só o dono libera, ou uma
//! recuperação explícita de processo comprovadamente morto.
//!
//! # Por que aqui
//!
//! A decisão "posso escrever agora?" é a mesma nos três sistemas e precisa de
//! teste no CI, que não roda a casca Tauri. Quem sabe se um PID está vivo é a
//! casca: ela injeta o teste de vida ([`recuperar_obsoleta`]), e o núcleo fica
//! testável sem perguntar ao sistema operacional.

use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Nome do arquivo de trava dentro do diretório de configuração.
pub const ARQUIVO_TRAVA: &str = "instalacao.lock";

/// Quem detém a trava.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dono {
    /// PID do processo que adquiriu a trava.
    pub pid: u32,
    /// Instante (segundos desde a época) da aquisição original.
    pub desde: u64,
}

/// Por que a trava não pôde ser adquirida, liberada ou recuperada.
#[derive(Debug, thiserror::Error)]
pub enum ErroTrava {
    /// Outro processo detém a trava.
    #[error("instalação em andamento pelo processo {0:?}")]
    Ocupada(Dono),
    /// A trava existe, mas não foi escrita por nós: o dono mudou.
    #[error("a trava pertence a outro processo ({0:?}); não a libero")]
    NaoSouDono(Dono),
    /// Arquivo de trava ilegível. Não se assume nem se apaga.
    #[error("arquivo de trava ilegível; inspeção manual necessária")]
    Corrompida,
    /// PID inválido para uma trava.
    #[error("PID inválido para a trava")]
    PidInvalido,
    /// Falha de sistema de arquivos.
    #[error("falha de E/S na trava: {0}")]
    Io(#[from] std::io::Error),
}

/// Resultado de tentar recuperar uma trava deixada por um processo morto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recuperacao {
    /// Não havia trava.
    Ausente,
    /// A trava estava órfã e foi removida.
    Recuperada(Dono),
    /// O dono ainda está vivo; a trava continua valendo.
    AindaViva(Dono),
}

/// Trava adquirida. Liberada explicitamente por [`Trava::liberar`] ou, na
/// saída de escopo, por `Drop` (que ignora falhas).
#[derive(Debug)]
pub struct Trava {
    caminho: PathBuf,
    dono: Dono,
}

impl Trava {
    /// Adquire a trava do diretório `dir`, criando-o se necessário.
    ///
    /// Reentrar com o **mesmo** PID é idempotente: devolve a trava existente
    /// sem reescrever o carimbo, porque voltar uma etapa do assistente não é
    /// concorrência.
    pub fn adquirir(dir: &Path, pid: u32, agora: u64) -> Result<Self, ErroTrava> {
        if pid == 0 {
            return Err(ErroTrava::PidInvalido);
        }
        fs::create_dir_all(dir)?;
        let caminho = dir.join(ARQUIVO_TRAVA);

        if let Some(dono) = ler(dir)? {
            if dono.pid == pid {
                return Ok(Trava { caminho, dono });
            }
            return Err(ErroTrava::Ocupada(dono));
        }

        let dono = Dono { pid, desde: agora };
        let corpo = serde_json::to_vec(&dono).map_err(|_| ErroTrava::Corrompida)?;
        criar_exclusivo(dir, &caminho, &corpo)?;

        // Relê: se outra thread venceu entre a criação e a leitura, o arquivo
        // já traz o dono dela e esta aquisição falha como ocupada.
        match ler(dir)? {
            Some(atual) if atual == dono => Ok(Trava { caminho, dono }),
            Some(outro) => Err(ErroTrava::Ocupada(outro)),
            None => Err(ErroTrava::Corrompida),
        }
    }

    /// Quem detém a trava.
    pub fn dono(&self) -> Dono {
        self.dono
    }

    /// Libera a trava. Idempotente se o arquivo já sumiu; recusa apagar a
    /// trava de outro processo.
    pub fn liberar(self) -> Result<(), ErroTrava> {
        let resultado = liberar_caminho(&self.caminho, self.dono);
        // Consome `self` sem rodar o `Drop` de novo.
        std::mem::forget(self);
        resultado
    }
}

impl Drop for Trava {
    fn drop(&mut self) {
        let _ = liberar_caminho(&self.caminho, self.dono);
    }
}

fn liberar_caminho(caminho: &Path, dono: Dono) -> Result<(), ErroTrava> {
    let dir = match caminho.parent() {
        Some(d) => d,
        None => return Err(ErroTrava::Corrompida),
    };
    match ler(dir)? {
        None => Ok(()),
        Some(atual) if atual.pid == dono.pid => {
            fs::remove_file(caminho)?;
            Ok(())
        }
        Some(atual) => Err(ErroTrava::NaoSouDono(atual)),
    }
}

/// Lê o dono atual da trava.
///
/// `Ok(None)` quando não há trava; [`ErroTrava::Corrompida`] quando o arquivo
/// existe e não é um dono válido.
pub fn ler(dir: &Path) -> Result<Option<Dono>, ErroTrava> {
    let caminho = dir.join(ARQUIVO_TRAVA);
    let bytes = match fs::read(&caminho) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(ErroTrava::Io(e)),
    };
    let dono: Dono = serde_json::from_slice(&bytes).map_err(|_| ErroTrava::Corrompida)?;
    if dono.pid == 0 {
        return Err(ErroTrava::Corrompida);
    }
    Ok(Some(dono))
}

/// Remove uma trava cujo dono comprovadamente não existe mais.
///
/// `vivo` é injetado pela casca. Um PID vivo — inclusive reutilizado por outro
/// processo — mantém a trava: recuperar por idade seria apostar que o dono
/// morreu, e a aposta errada corrompe uma instalação em andamento.
pub fn recuperar_obsoleta(
    dir: &Path,
    vivo: impl Fn(u32) -> bool,
) -> Result<Recuperacao, ErroTrava> {
    match ler(dir)? {
        None => Ok(Recuperacao::Ausente),
        Some(dono) if vivo(dono.pid) => Ok(Recuperacao::AindaViva(dono)),
        Some(dono) => {
            fs::remove_file(dir.join(ARQUIVO_TRAVA))?;
            Ok(Recuperacao::Recuperada(dono))
        }
    }
}

/// Abre o portão do fluxo de instalação: recupera uma trava órfã de processo
/// comprovadamente morto e adquire a trava para `pid`.
///
/// É o que a casca chama antes de preparar/executar a instalação (#2085, S105):
/// sem esta composição a trava existia no core mas nenhum caminho real a
/// adquiria, e duas janelas do Setup ainda instalavam ao mesmo tempo. Dono vivo
/// (ou arquivo ilegível) continua recusando — a recuperação só apaga o que é
/// de processo que já não existe.
pub fn portao_de_instalacao(
    dir: &Path,
    pid: u32,
    agora: u64,
    vivo: impl Fn(u32) -> bool,
) -> Result<Trava, ErroTrava> {
    recuperar_obsoleta(dir, vivo)?;
    Trava::adquirir(dir, pid, agora)
}

/// O processo `pid` existe neste sistema operacional?
///
/// É o teste de vida real que a casca injeta em
/// [`recuperar_obsoleta`]/[`portao_de_instalacao`]. Falha fechada: na dúvida
/// (erro que não seja "não existe"), responde que está vivo — manter a trava de
/// um processo possivelmente vivo é mais seguro que apagá-la.
pub fn pid_vivo(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    pid_vivo_plataforma(pid)
}

#[cfg(unix)]
fn pid_vivo_plataforma(pid: u32) -> bool {
    // SAFETY: `kill(pid, 0)` não envia sinal; só consulta existência/permissão.
    let rc = unsafe { libc::kill(pid as libc::pid_t, 0) };
    if rc == 0 {
        return true;
    }
    // EPERM = processo existe, mas é de outro dono. Qualquer outro erro
    // (ESRCH, EINVAL) é tratado como inexistente.
    std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

#[cfg(windows)]
fn pid_vivo_plataforma(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    // SAFETY: abre com o direito mínimo de consulta; NULL = já não existe.
    let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if h.is_null() {
        return false;
    }
    let mut code: u32 = 0;
    // SAFETY: `h` é um handle válido recém-aberto; `code` é um u32 vivo.
    let ok = unsafe { GetExitCodeProcess(h, &mut code) };
    // SAFETY: fecha o handle de consulta uma única vez.
    unsafe { CloseHandle(h) };
    ok != 0 && code == STILL_ACTIVE as u32
}

/// Cria o arquivo de trava de forma atômica e exclusiva.
///
/// Escreve um temporário no mesmo diretório e o liga ao nome final com
/// `hard_link`, que falha se o destino já existir — assim nenhum leitor vê um
/// arquivo vazio pela metade. Onde o sistema de arquivos não suporta link
/// rígido, cai para `create_new` + escrita.
fn criar_exclusivo(dir: &Path, destino: &Path, corpo: &[u8]) -> Result<(), ErroTrava> {
    // Nome do temporário único por thread: dois instaladores na mesma máquina
    // disputando o mesmo diretório não podem apagar o temporário um do outro.
    static SEQ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let temporario = dir.join(format!(
        ".{ARQUIVO_TRAVA}.{}.{}.tmp",
        std::process::id(),
        seq
    ));
    let _ = fs::remove_file(&temporario);
    {
        let mut arquivo = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporario)?;
        arquivo.write_all(corpo)?;
        arquivo.sync_all()?;
    }

    let ligado = fs::hard_link(&temporario, destino);
    let _ = fs::remove_file(&temporario);

    match ligado {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            // Outro processo criou a trava primeiro.
            Err(match ler(dir)? {
                Some(dono) => ErroTrava::Ocupada(dono),
                None => ErroTrava::Corrompida,
            })
        }
        Err(_) => criar_sem_link(destino, corpo),
    }
}

fn criar_sem_link(destino: &Path, corpo: &[u8]) -> Result<(), ErroTrava> {
    let mut arquivo = match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(destino)
    {
        Ok(a) => a,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            let dir = destino.parent().unwrap_or(Path::new("."));
            return Err(match ler(dir)? {
                Some(dono) => ErroTrava::Ocupada(dono),
                None => ErroTrava::Corrompida,
            });
        }
        Err(e) => return Err(ErroTrava::Io(e)),
    };
    arquivo.write_all(corpo)?;
    arquivo.sync_all()?;
    Ok(())
}
