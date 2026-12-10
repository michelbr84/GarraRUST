// ── Sondagem do host (#2088, S05) ──────────────────────────────────────────
//
// A leitura de `/proc/meminfo`, do sysfs e de `uname` é I/O e mora na casca.
// O que chega aqui é o texto bruto: interpretar (e recusar o que não dá para
// interpretar) é decisão de produto e fica coberta no CI, em qualquer host.

use super::hardware::{
    Arquitetura, GpuInformado, SistemaObservado, arquitetura_do_alvo, compor, gpu_de_vendor,
    ram_de_meminfo, ram_de_sysctl, vram_de_sysfs,
};

#[test]
fn meminfo_em_kib_vira_bytes() {
    let texto = "MemTotal:       16384000 kB\nMemFree:         1000000 kB\n";
    assert_eq!(ram_de_meminfo(texto), Some(16_384_000 * 1024));
}

#[test]
fn meminfo_sem_unidade_ou_ausente_nao_vira_numero() {
    // Outra unidade não é kB: converter às cegas erraria por 1024x.
    assert_eq!(ram_de_meminfo("MemTotal: 16384000 MB\n"), None);
    assert_eq!(ram_de_meminfo("MemFree: 10 kB\n"), None);
    assert_eq!(ram_de_meminfo(""), None);
    assert_eq!(ram_de_meminfo("MemTotal:    kB\n"), None);
    // Valor ilegível não pode virar zero silencioso.
    assert_eq!(ram_de_meminfo("MemTotal: muitas kB\n"), None);
}

#[test]
fn sysctl_hw_memsize_em_bytes_vira_bytes() {
    // `sysctl -n hw.memsize` imprime o inteiro em bytes, sem unidade.
    assert_eq!(ram_de_sysctl("17179869184\n"), Some(17_179_869_184));
    assert_eq!(ram_de_sysctl("34359738368"), Some(34_359_738_368));
}

#[test]
fn sysctl_zero_ou_lixo_nao_vira_memoria() {
    // 0 é "a sonda nao concluiu", nunca "maquina sem RAM"; e um valor maior
    // que u64 nao pode saturar silenciosamente.
    assert_eq!(ram_de_sysctl("0\n"), None);
    assert_eq!(ram_de_sysctl(""), None);
    assert_eq!(ram_de_sysctl("n/a\n"), None);
    assert_eq!(ram_de_sysctl("99999999999999999999999\n"), None);
    // Unidade no texto (ex.: saida de `sysctl hw.memsize` com nome) nao
    // pode ser lida como bytes.
    assert_eq!(ram_de_sysctl("hw.memsize: 17179869184"), None);
}

#[test]
fn vram_zero_do_driver_e_ausencia_e_nao_zero_byte() {
    assert_eq!(vram_de_sysfs("8589934592\n"), Some(8 * 1024 * 1024 * 1024));
    assert_eq!(vram_de_sysfs("0\n"), None);
    assert_eq!(vram_de_sysfs(""), None);
    assert_eq!(vram_de_sysfs("n/a\n"), None);
}

#[test]
fn vendor_do_sysfs_identifica_a_familia_da_gpu() {
    assert_eq!(
        gpu_de_vendor("0x10de", Some(8 * 1024 * 1024 * 1024)),
        GpuInformado::Nvidia {
            vram_bytes: Some(8 * 1024 * 1024 * 1024)
        }
    );
    assert_eq!(
        gpu_de_vendor("0x10de", None),
        GpuInformado::Nvidia { vram_bytes: None }
    );
    assert_eq!(
        gpu_de_vendor("0x1002", None),
        GpuInformado::Amd { vram_bytes: None }
    );
    // Vendor desconhecido é desconhecido — não "sem GPU".
    assert_eq!(
        gpu_de_vendor("0x8086", Some(1024)),
        GpuInformado::Desconhecido
    );
    assert_eq!(gpu_de_vendor("", None), GpuInformado::Desconhecido);
}

#[test]
fn alvo_do_build_define_a_arquitetura_e_o_resto_e_outra() {
    assert_eq!(
        arquitetura_do_alvo("x86_64-unknown-linux-gnu"),
        Arquitetura::X86_64
    );
    assert_eq!(
        arquitetura_do_alvo("aarch64-apple-darwin"),
        Arquitetura::Aarch64
    );
    assert_eq!(
        arquitetura_do_alvo("i686-pc-windows-msvc"),
        Arquitetura::Outra
    );
    assert_eq!(arquitetura_do_alvo(""), Arquitetura::Outra);
}

#[test]
fn compor_nao_inventa_o_que_a_sonda_nao_leu() {
    let s = compor(
        Arquitetura::X86_64,
        Some(8),
        Some(16 * 1024 * 1024 * 1024),
        GpuInformado::Desconhecido,
        None,
    );
    assert_eq!(
        s,
        SistemaObservado {
            arch: Arquitetura::X86_64,
            cpu_logical: Some(8),
            ram_bytes: Some(16 * 1024 * 1024 * 1024),
            gpu: GpuInformado::Desconhecido,
            disco_livre_bytes: None,
            runtime: s.runtime.clone(),
        }
    );
    // Sem leitura de disco a dimensão fica desconhecida, e o diagnóstico a
    // exibe como tal em vez de reprovar por falta de dado.
    assert!(matches!(
        s.runtime,
        super::hardware::RuntimeLocal::Desconhecido
    ));
}
