// ── Sondagem do host (casca falsa) (#2088, S05) ───────────────────────────
//
// O host é injetado: nenhum teste lê `/proc` da máquina que roda o CI, então
// o mesmo teste vale nos tres sistemas e um caminho nao testado nao fica
// escondido atras de "no meu host tem".

use super::hardware::{Arquitetura, GpuInformado, RuntimeLocal, vram_de_informacao_nvidia};
#[cfg(unix)]
use super::sonda_host::HostReal;
use super::sonda_host::{LeitorHost, RaizesHost, gpu_do_host, sondar};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Host falso: mapa de arquivos e de diretórios, sem tocar no sistema.
#[derive(Clone)]
struct Falso {
    textos: BTreeMap<PathBuf, String>,
    dirs: BTreeMap<PathBuf, Vec<PathBuf>>,
    arch: Arquitetura,
    threads: Option<u32>,
    disco: Option<u64>,
    ollama: Option<Vec<String>>,
    ram: Option<u64>,
}

impl Default for Falso {
    fn default() -> Self {
        Self {
            textos: BTreeMap::new(),
            dirs: BTreeMap::new(),
            // `Arquitetura` nao tem Default de proposito; o falso nasce
            // x86_64, como o CI de teste.
            arch: Arquitetura::X86_64,
            threads: None,
            disco: None,
            ollama: None,
            ram: None,
        }
    }
}

impl Falso {
    fn linux() -> Self {
        Self {
            arch: Arquitetura::X86_64,
            ..Self::default()
        }
    }

    fn arquivo(mut self, caminho: &str, texto: &str) -> Self {
        self.textos.insert(PathBuf::from(caminho), texto.into());
        self
    }

    fn dir(mut self, caminho: &str, filhos: &[&str]) -> Self {
        self.dirs.insert(
            PathBuf::from(caminho),
            filhos.iter().map(PathBuf::from).collect(),
        );
        self
    }
}

impl LeitorHost for Falso {
    fn texto(&self, caminho: &Path) -> Option<String> {
        self.textos.get(caminho).cloned()
    }

    fn subdiretorios(&self, dir: &Path) -> Vec<PathBuf> {
        self.dirs.get(dir).cloned().unwrap_or_default()
    }

    fn arquitetura(&self) -> Arquitetura {
        self.arch
    }

    fn ram_bytes(&self) -> Option<u64> {
        self.ram
    }

    fn threads_logicas(&self) -> Option<u32> {
        self.threads
    }

    fn disco_livre_bytes(&self, _caminho: &Path) -> Option<u64> {
        self.disco
    }

    fn ollama(&self, _prazo: Duration) -> Option<Vec<String>> {
        self.ollama.clone()
    }
}

fn raizes() -> RaizesHost {
    RaizesHost {
        meminfo: PathBuf::from("/proc/meminfo"),
        drm: PathBuf::from("/sys/class/drm"),
        nvidia_proc: PathBuf::from("/proc/driver/nvidia/gpus"),
        destino: PathBuf::from("/home/x/.garraia"),
    }
}

const PRAZO: Duration = Duration::from_millis(10);

#[test]
fn meminfo_do_host_vira_ram_e_threads() {
    let f = Falso::linux()
        .arquivo("/proc/meminfo", "MemTotal:       33554432 kB\n")
        .with_threads(16)
        .with_disco(200 * 1024 * 1024 * 1024)
        .with_ollama(Some(vec!["qwen2.5:7b".into()]));
    let s = sondar(&f, &raizes(), PRAZO);
    assert_eq!(s.ram_bytes, Some(32 * 1024 * 1024 * 1024));
    assert_eq!(s.cpu_logical, Some(16));
    assert_eq!(s.disco_livre_bytes, Some(200 * 1024 * 1024 * 1024));
    assert_eq!(s.arch, Arquitetura::X86_64);
    assert_eq!(
        s.runtime,
        RuntimeLocal::OllamaRodando {
            modelos: vec!["qwen2.5:7b".into()]
        }
    );
}

#[test]
fn ram_da_plataforma_vale_quando_nao_ha_meminfo() {
    // macOS nao tem /proc: `sysctl hw.memsize` chega por `ram_bytes()`. O
    // retrato tem de usar essa fonte, senao toda Mac cai em "desconhecida" e
    // a recomendacao de modelo local perde a memoria unificada.
    let f = Falso::linux()
        .with_ram(64 * 1024 * 1024 * 1024)
        .with_threads(10);
    let s = sondar(&f, &raizes(), PRAZO);
    assert_eq!(s.ram_bytes, Some(64 * 1024 * 1024 * 1024));
    assert_eq!(s.cpu_logical, Some(10));
}

#[test]
fn sem_meminfo_a_ram_e_desconhecida_e_nao_zero() {
    let f = Falso::linux();
    let s = sondar(&f, &raizes(), PRAZO);
    assert_eq!(s.ram_bytes, None);
    assert_eq!(s.disco_livre_bytes, None);
    // Nenhum card legivel nao vira "sem GPU".
    assert_eq!(s.gpu, GpuInformado::Desconhecido);
    assert_eq!(s.runtime, RuntimeLocal::Desconhecido);
}

#[test]
fn ollama_vazio_ainda_e_runtime_encontrado() {
    // Um daemon que responde com zero modelos foi encontrado — nao e o mesmo
    // que "nao ha runtime".
    let f = Falso::linux().with_ollama(Some(Vec::new()));
    let s = sondar(&f, &raizes(), PRAZO);
    assert_eq!(s.runtime, RuntimeLocal::OllamaRodando { modelos: vec![] });
}

#[test]
fn placa_amd_com_vram_no_sysfs() {
    let f = Falso::linux()
        .dir("/sys/class/drm", &["/sys/class/drm/card0"])
        .arquivo("/sys/class/drm/card0/device/vendor", "0x1002\n")
        .arquivo(
            "/sys/class/drm/card0/device/mem_info_vram_total",
            "17179869184\n",
        );
    let g = gpu_do_host(&f, &raizes(), "linux", Some(64 << 30));
    assert_eq!(
        g,
        GpuInformado::Amd {
            vram_bytes: Some(16 * 1024 * 1024 * 1024)
        }
    );
}

#[test]
fn vram_zero_do_driver_nao_vira_zero_byte() {
    let f = Falso::linux()
        .dir("/sys/class/drm", &["/sys/class/drm/card0"])
        .arquivo("/sys/class/drm/card0/device/vendor", "0x1002\n")
        .arquivo("/sys/class/drm/card0/device/mem_info_vram_total", "0\n");
    let g = gpu_do_host(&f, &raizes(), "linux", Some(8 << 30));
    assert_eq!(g, GpuInformado::Amd { vram_bytes: None });
}

#[test]
fn placa_integrada_sozinha_nao_prova_ausencia_de_gpu() {
    // Intel: vendor conhecido pelo kernel, familia nao suportada pela conta.
    // O veredito tem de ser "desconhecido", nunca "sem GPU".
    let f = Falso::linux()
        .dir("/sys/class/drm", &["/sys/class/drm/card0"])
        .arquivo("/sys/class/drm/card0/device/vendor", "0x8086\n");
    assert_eq!(
        gpu_do_host(&f, &raizes(), "linux", Some(16 << 30)),
        GpuInformado::Desconhecido
    );
}

#[test]
fn conector_hdmi_nao_conta_como_placa() {
    let f = Falso::linux()
        .dir(
            "/sys/class/drm",
            &["/sys/class/drm/card0-HDMI-A-1", "/sys/class/drm/version"],
        )
        .arquivo("/sys/class/drm/card0-HDMI-A-1/device/vendor", "0x10de\n");
    assert_eq!(
        gpu_do_host(&f, &raizes(), "linux", Some(16 << 30)),
        GpuInformado::Desconhecido
    );
}

#[test]
fn apple_silicon_usa_memoria_unificada_quando_a_ram_e_conhecida() {
    let mut f = Falso::linux();
    f.arch = Arquitetura::Aarch64;
    assert_eq!(
        gpu_do_host(&f, &raizes(), "macos", Some(32 << 30)),
        GpuInformado::AppleUnificada {
            memoria_bytes: Some(32 << 30)
        }
    );
    // Sem a RAM observada, a familia e conhecida e o tamanho nao.
    assert_eq!(
        gpu_do_host(&f, &raizes(), "macos", None),
        GpuInformado::AppleUnificada {
            memoria_bytes: None
        }
    );
}

#[test]
fn macos_intel_e_windows_ficam_desconhecidos() {
    let f = Falso::linux();
    assert_eq!(
        gpu_do_host(&f, &raizes(), "macos", Some(16 << 30)),
        GpuInformado::Desconhecido
    );
    assert_eq!(
        gpu_do_host(&f, &raizes(), "windows", Some(16 << 30)),
        GpuInformado::Desconhecido
    );
}

#[test]
fn unidade_desconhecida_na_informacao_da_nvidia_nao_vira_numero() {
    assert_eq!(
        vram_de_informacao_nvidia("Model: RTX 4090\nVideo Memory: 24564 MiB\n"),
        Some(24564 * 1024 * 1024)
    );
    assert_eq!(
        vram_de_informacao_nvidia("Video Memory: 24 GiB\n"),
        Some(24 * 1024 * 1024 * 1024)
    );
    assert_eq!(vram_de_informacao_nvidia("Video Memory: 24564 MB\n"), None);
    assert_eq!(vram_de_informacao_nvidia("Video Memory: 0 MiB\n"), None);
    assert_eq!(vram_de_informacao_nvidia("Sem linha\n"), None);
}

/// NVIDIA no Linux nao tem VRAM no sysfs: o teste monta a arvore real
/// (`read_link` do `device`) em um diretorio temporario e le pelo `HostReal`.
#[cfg(unix)]
#[test]
fn nvidia_le_vram_do_proc_pelo_barramento_do_card() {
    use std::os::unix::fs::symlink;

    let base = tempfile::tempdir().expect("tempdir");
    let drm = base.path().join("drm");
    let card = drm.join("card0");
    let device = base.path().join("devices/0000:01:00.0");
    std::fs::create_dir_all(&card).unwrap();
    std::fs::create_dir_all(&device).unwrap();
    std::fs::write(device.join("vendor"), "0x10de\n").unwrap();
    symlink(&device, card.join("device")).unwrap();
    std::fs::write(device.join("mem_info_vram_total"), "0\n").unwrap_or(());

    let gpus = base.path().join("gpus/0000:01:00.0");
    std::fs::create_dir_all(&gpus).unwrap();
    std::fs::write(
        gpus.join("information"),
        "Model: NVIDIA GeForce RTX 4080\nVideo Memory: 16376 MiB\n",
    )
    .unwrap();

    let raizes = RaizesHost {
        meminfo: base.path().join("meminfo"),
        drm,
        nvidia_proc: base.path().join("gpus"),
        destino: base.path().to_path_buf(),
    };
    let leitor = HostReal::com_raizes(raizes.clone());
    assert_eq!(
        gpu_do_host(&leitor, &raizes, "linux", Some(64 << 30)),
        GpuInformado::Nvidia {
            vram_bytes: Some(16376 * 1024 * 1024)
        }
    );
}

/// `statvfs` real no diretório temporário: o campo tem de sair com um número
/// positivo, não `None`.
#[cfg(unix)]
#[test]
fn disco_livre_real_e_positivo() {
    let base = tempfile::tempdir().expect("tempdir");
    let leitor = HostReal::do_sistema(base.path().to_path_buf());
    let livre = leitor
        .disco_livre_bytes(base.path())
        .expect("statvfs do tempdir");
    assert!(livre > 0, "disco livre deveria ser positivo: {livre}");
}

impl Falso {
    fn with_threads(mut self, n: u32) -> Self {
        self.threads = Some(n);
        self
    }

    fn with_ram(mut self, bytes: u64) -> Self {
        self.ram = Some(bytes);
        self
    }

    fn with_disco(mut self, bytes: u64) -> Self {
        self.disco = Some(bytes);
        self
    }

    fn with_ollama(mut self, modelos: Option<Vec<String>>) -> Self {
        self.ollama = modelos;
        self
    }
}
