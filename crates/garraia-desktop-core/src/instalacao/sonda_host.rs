//! Sondagem do host para a tela "Verificar meu computador" (#2088, S05).
//!
//! Separação igual à de [`super::sonda`]: aqui mora a **obtenção** das
//! observações; a decisão (o que recomendar) fica em
//! [`super::hardware::avaliar`], pura e coberta em qualquer host. A leitura é
//! acessada por trás de [`LeitorHost`], então os testes injetam um host falso —
//! nenhum teste depende da máquina em que roda, e nenhuma leitura real pode
//! esconder um caminho não testado.
//!
//! # Regras
//!
//! - Sonda que não concluiu vira `None`/`Desconhecido`, nunca zero e nunca
//!   "sem GPU": um `/proc` ilegível não prova ausência de placa.
//! - GPU integrada (vendor desconhecido) não é rebaixada a [`GpuInformado::SemGpu`];
//!   só a ausência de qualquer placa conhecida vira `SemGpu`.
//! - A VRAM da NVIDIA não está no sysfs: vem de
//!   `/proc/driver/nvidia/gpus/<bus>/information` (parser no núcleo).
//!
//! Cada sistema tem o seu caminho: Linux lê `/proc` e sysfs; macOS só sabe a
//! memória unificada quando o leitor a informa (o `HostReal` pergunta ao
//! `/usr/sbin/sysctl hw.memsize`); Windows não é sondado nesta fatia e sai `Desconhecido`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use super::hardware::{
    Arquitetura, GpuInformado, RuntimeLocal, SistemaObservado, vram_de_informacao_nvidia,
    vram_de_sysfs,
};
use super::hardware::{arquitetura_do_alvo, gpu_de_vendor, ram_de_meminfo};
use crate::provedor;

/// Caminhos que a sondagem consulta. Parametrizados para que o teste aponte
/// para uma árvore falsa em vez de para o host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RaizesHost {
    /// `/proc/meminfo` no Linux.
    pub meminfo: PathBuf,
    /// `/sys/class/drm`, onde cada `cardN` tem `device/`.
    pub drm: PathBuf,
    /// `/proc/driver/nvidia/gpus`, com um diretório por placa.
    pub nvidia_proc: PathBuf,
    /// Diretório do produto: onde o modelo será guardado e de onde o espaço
    /// livre é medido.
    pub destino: PathBuf,
}

impl RaizesHost {
    /// Caminhos reais do sistema, medindo o disco do diretório de destino.
    pub fn do_sistema(destino: PathBuf) -> Self {
        Self {
            meminfo: PathBuf::from("/proc/meminfo"),
            drm: PathBuf::from("/sys/class/drm"),
            nvidia_proc: PathBuf::from("/proc/driver/nvidia/gpus"),
            destino,
        }
    }
}

/// O que a sondagem precisa do host. Implementado de verdade por
/// [`HostReal`]; os testes usam um mapa em memória.
pub trait LeitorHost {
    /// Conteúdo de um arquivo de texto; `None` = não existe ou ilegível.
    fn texto(&self, caminho: &Path) -> Option<String>;
    /// Subdiretórios de um diretório, ordenados; vazio se ilegível.
    fn subdiretorios(&self, dir: &Path) -> Vec<PathBuf>;
    /// Arquitetura do processo em execução.
    fn arquitetura(&self) -> Arquitetura;
    /// RAM total em bytes, quando a plataforma não a expõe por arquivo (macOS
    /// via `sysctl hw.memsize`). `None` = não perguntado; o `meminfo` ainda é
    /// consultado como fonte primária no Linux.
    fn ram_bytes(&self) -> Option<u64> {
        None
    }
    /// Número de threads lógicas (não núcleos físicos: é o que o runtime usa).
    fn threads_logicas(&self) -> Option<u32>;
    /// Espaço livre no sistema de arquivos que contém o caminho.
    fn disco_livre_bytes(&self, caminho: &Path) -> Option<u64>;
    /// Modelos do Ollama, quando um daemon responde dentro do prazo.
    fn ollama(&self, prazo: Duration) -> Option<Vec<String>>;
}

/// Leitor real: `std::fs` para textos e diretórios, `statvfs` para o disco.
#[derive(Debug, Clone)]
pub struct HostReal {
    pub raizes: RaizesHost,
}

impl HostReal {
    pub fn com_raizes(raizes: RaizesHost) -> Self {
        Self { raizes }
    }

    /// Leitor do host real, medindo o disco do diretório do produto.
    pub fn do_sistema(destino: PathBuf) -> Self {
        Self {
            raizes: RaizesHost::do_sistema(destino),
        }
    }
}

impl LeitorHost for HostReal {
    fn texto(&self, caminho: &Path) -> Option<String> {
        std::fs::read_to_string(caminho).ok()
    }

    fn subdiretorios(&self, dir: &Path) -> Vec<PathBuf> {
        let Ok(entradas) = std::fs::read_dir(dir) else {
            return Vec::new();
        };
        let mut v: Vec<PathBuf> = entradas
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        v.sort();
        v
    }

    fn arquitetura(&self) -> Arquitetura {
        arquitetura_do_alvo(std::env::consts::ARCH)
    }

    fn ram_bytes(&self) -> Option<u64> {
        #[cfg(target_os = "macos")]
        {
            // macOS nao publica /proc/meminfo; o total vem do sysctl. Saida
            // ilegivel ou exit nao-zero vira None — nunca um numero inventado.
            // Caminho absoluto: resolver `sysctl` pelo PATH deixaria o app
            // executar o binario que estivesse primeiro na PATH.
            let saida = std::process::Command::new("/usr/sbin/sysctl")
                .args(["-n", "hw.memsize"])
                .output()
                .ok()?;
            if !saida.status.success() {
                return None;
            }
            super::hardware::ram_de_sysctl(&String::from_utf8_lossy(&saida.stdout))
        }
        #[cfg(not(target_os = "macos"))]
        {
            // Linux: mesma fonte de `sondar` (parametrizada em RaizesHost);
            // Windows: nao ha fonte por arquivo nesta fatia.
            self.texto(&self.raizes.meminfo)
                .and_then(|t| super::hardware::ram_de_meminfo(&t))
        }
    }

    fn threads_logicas(&self) -> Option<u32> {
        std::thread::available_parallelism()
            .ok()
            .and_then(|n| u32::try_from(n.get()).ok())
    }

    fn disco_livre_bytes(&self, caminho: &Path) -> Option<u64> {
        #[cfg(unix)]
        {
            use std::ffi::CString;
            use std::os::unix::ffi::OsStrExt;
            // O destino pode ainda nao existir (Setup antes de criar o
            // diretorio): mede o ancestral existente mais proximo, que e o
            // mesmo sistema de arquivos onde o modelo vai cair.
            let mut alvo = caminho;
            loop {
                let c = CString::new(alvo.as_os_str().as_bytes()).ok()?;
                let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
                let rc = unsafe { libc::statvfs(c.as_ptr(), &mut st) };
                if rc == 0 {
                    // `f_bavail`/`f_frsize` variam de tipo por plataforma;
                    // o cast para u64 e o alargamento correto em todas elas.
                    return (st.f_bavail as u64).checked_mul(st.f_frsize as u64);
                }
                alvo = alvo.parent()?;
            }
        }
        #[cfg(not(unix))]
        {
            let _ = caminho;
            // Windows: sem statvfs nesta fatia — o campo sai desconhecido em
            // vez de um numero inventado.
            None
        }
    }

    fn ollama(&self, prazo: Duration) -> Option<Vec<String>> {
        provedor::detectar_ollama(prazo)
    }
}

/// Nome de `cardN` no `drm` — `card0`, `card1`; `card0-HDMI-A-1` é conectores
/// e não uma placa a mais.
fn e_card(nome: &str) -> bool {
    nome.strip_prefix("card")
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// VRAM de uma placa no `sysfs`: AMD expõe `mem_info_vram_total`; NVIDIA não,
/// então a informação vem do `/proc/driver/nvidia/gpus/<bus>/information`
/// pelo PCI de `device` — casado pelo nome do diretório de barramento.
fn vram_amd(leitor: &dyn LeitorHost, card: &Path) -> Option<u64> {
    leitor
        .texto(&card.join("device/mem_info_vram_total"))
        .and_then(|t| vram_de_sysfs(&t))
}

/// Barramento PCI (`0000:01:00.0`) da placa, se o symlink `device` expõe um.
fn barramento_do_card(card: &Path) -> Option<String> {
    std::fs::read_link(card.join("device"))
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
}

fn vram_nvidia(leitor: &dyn LeitorHost, raizes: &RaizesHost, card: &Path) -> Option<u64> {
    let barramento = barramento_do_card(card)?;
    let info = raizes.nvidia_proc.join(&barramento).join("information");
    leitor
        .texto(&info)
        .and_then(|t| vram_de_informacao_nvidia(&t))
}

/// Uma placa encontrada no host — o suficiente para classificar.
struct Placa {
    gpu: GpuInformado,
    vram: Option<u64>,
}

/// GPU do Linux: escolhe a primeira placa com vendor conhecido, preferindo a
/// que tem VRAM reportada. Nenhum `card` legível = `Desconhecido` (não
/// `SemGpu`: ausência de leitura não prova ausência de placa).
fn gpu_linux(leitor: &dyn LeitorHost, raizes: &RaizesHost) -> GpuInformado {
    let mut encontradas: Vec<Placa> = Vec::new();
    for card in leitor.subdiretorios(&raizes.drm) {
        if !e_card(&card.file_name().unwrap_or_default().to_string_lossy()) {
            continue;
        }
        let Some(vendor) = leitor.texto(&card.join("device/vendor")) else {
            continue;
        };
        let vram = vram_amd(leitor, &card).or_else(|| vram_nvidia(leitor, raizes, &card));
        let gpu = gpu_de_vendor(&vendor, vram);
        if matches!(gpu, GpuInformado::Desconhecido) {
            continue;
        }
        encontradas.push(Placa { gpu, vram });
    }
    if encontradas.is_empty() {
        return GpuInformado::Desconhecido;
    }
    // Placa com VRAM vem primeiro; entre iguais, a ordem de `cardN` decide.
    encontradas.sort_by_key(|p| p.vram.is_none());
    encontradas.remove(0).gpu
}

/// GPU do host conforme o sistema, a arquitetura e a RAM observada.
///
/// `so` é parâmetro (e não `cfg!`) para que o teste cubra Apple, Windows e
/// Linux rodando em qualquer host do CI.
pub fn gpu_do_host(
    leitor: &dyn LeitorHost,
    raizes: &RaizesHost,
    so: &str,
    ram: Option<u64>,
) -> GpuInformado {
    match so {
        "linux" => gpu_linux(leitor, raizes),
        // Apple Silicon: a GPU compartilha a memória do sistema. Sem a RAM
        // observada o campo fica `None` — a GPU é conhecida, o tamanho não.
        "macos" if leitor.arquitetura() == Arquitetura::Aarch64 => {
            GpuInformado::AppleUnificada { memoria_bytes: ram }
        }
        // macOS Intel tem GPU integrada sem VRAM separada legível por arquivo;
        // Windows não é sondado nesta fatia. Ambos ficam desconhecidos em vez
        // de "sem GPU".
        _ => GpuInformado::Desconhecido,
    }
}

/// Monta o retrato do host a partir do leitor, com prazo para a única sonda
/// que pode demorar (o Ollama na porta 11434).
pub fn sondar(leitor: &dyn LeitorHost, raizes: &RaizesHost, prazo: Duration) -> SistemaObservado {
    let arch = leitor.arquitetura();
    // Fonte primária da plataforma (macOS: `sysctl hw.memsize`); o `meminfo`
    // continua valendo como fonte no Linux e nos dublês de teste.
    let ram = leitor.ram_bytes().or_else(|| {
        leitor
            .texto(&raizes.meminfo)
            .and_then(|t| ram_de_meminfo(&t))
    });
    let gpu = gpu_do_host(leitor, raizes, std::env::consts::OS, ram);
    let runtime = match leitor.ollama(prazo) {
        Some(modelos) => RuntimeLocal::OllamaRodando { modelos },
        None => RuntimeLocal::Desconhecido,
    };
    SistemaObservado {
        arch,
        cpu_logical: leitor.threads_logicas(),
        ram_bytes: ram,
        gpu,
        disco_livre_bytes: leitor.disco_livre_bytes(&raizes.destino),
        runtime,
    }
}
