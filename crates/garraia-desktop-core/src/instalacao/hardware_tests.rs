//! Testes da avaliação de hardware e recomendação de modelo local (#2088, S05).
//!
//! Puro: nenhum teste lê `/proc`, chama `nvidia-smi` ou toca em disco. As
//! observações entram como dados, então CPU-only, NVIDIA, Apple Silicon, AMD
//! com VRAM desconhecida, sonda inconclusiva e disco curto são todos casos
//! determinísticos — inclusive no CI do Windows/macOS.

use super::hardware::*;

fn catalogo() -> CatalogoModelos {
    CatalogoModelos::embutido()
}

fn cpu_only(ram_gib: u64) -> SistemaObservado {
    SistemaObservado {
        arch: Arquitetura::X86_64,
        cpu_logical: Some(8),
        ram_bytes: Some(ram_gib * GIB),
        gpu: GpuInformado::SemGpu,
        disco_livre_bytes: Some(200 * GIB),
        runtime: RuntimeLocal::Nenhum,
    }
}

#[test]
fn cpu_sem_gpu_nao_torna_inferencia_local_impossivel() {
    let diag = avaliar(&cpu_only(16), &catalogo());

    assert_eq!(diag.cpu.estado, Capacidade::Ok);
    assert_eq!(diag.gpu.estado, Capacidade::Ausente);
    assert_eq!(diag.memoria_disponivel(), Some(16 * GIB));
    let rec = diag
        .recomendacao
        .expect("ha modelo viavel com 16 GiB de RAM");
    assert!(
        matches!(rec.nivel, Nivel::Recomendado | Nivel::Possivel),
        "{rec:?}"
    );
}

#[test]
fn nvidia_8gib_nao_recomenda_modelo_de_32b() {
    let mut s = cpu_only(64);
    s.gpu = GpuInformado::Nvidia {
        vram_bytes: Some(8 * GIB),
    };

    let diag = avaliar(&s, &catalogo());
    let rec = diag.recomendacao.as_ref().expect("recomenda algo");

    assert!(
        rec.modelo.parametros_bilhoes <= 9.0,
        "escolheu {}",
        rec.modelo.nome
    );
    assert_eq!(diag.memoria_disponivel(), Some(8 * GIB), "usa VRAM da GPU");
}

#[test]
fn apple_silicon_usa_memoria_unificada() {
    let s = SistemaObservado {
        arch: Arquitetura::Aarch64,
        cpu_logical: Some(10),
        ram_bytes: Some(32 * GIB),
        gpu: GpuInformado::AppleUnificada {
            memoria_bytes: Some(32 * GIB),
        },
        disco_livre_bytes: Some(300 * GIB),
        runtime: RuntimeLocal::Nenhum,
    };

    let diag = avaliar(&s, &catalogo());

    assert_eq!(diag.gpu.estado, Capacidade::Ok);
    assert_eq!(diag.memoria_disponivel(), Some(32 * GIB));
    let rec = diag.recomendacao.expect("recomenda");
    assert!(
        rec.modelo.parametros_bilhoes >= 7.0,
        "recomendou {}",
        rec.modelo.nome
    );
}

#[test]
fn amd_sem_vram_reportada_fica_desconhecida_mas_nao_bloqueia() {
    let mut s = cpu_only(16);
    s.gpu = GpuInformado::Amd { vram_bytes: None };

    let diag = avaliar(&s, &catalogo());

    assert_eq!(diag.gpu.estado, Capacidade::Desconhecida);
    assert_eq!(diag.memoria_disponivel(), Some(16 * GIB), "cai na RAM");
    assert!(diag.recomendacao.is_some());
}

#[test]
fn ram_desconhecida_nao_vira_zero_nem_recomendacao_inventada() {
    let s = SistemaObservado {
        ram_bytes: None,
        ..cpu_only(16)
    };

    let diag = avaliar(&s, &catalogo());

    assert_eq!(diag.cpu.estado, Capacidade::Desconhecida);
    let rec = diag.recomendacao.expect("catalogo tem modelo minimo");
    assert_eq!(rec.nivel, Nivel::Desconhecido, "{rec:?}");
}

#[test]
fn disco_curto_reprova_antes_de_baixar() {
    let mut s = cpu_only(32);
    s.disco_livre_bytes = Some(GIB);

    let diag = avaliar(&s, &catalogo());
    let rec = diag.recomendacao.as_ref().expect("recomenda");

    assert_eq!(diag.disco.estado, Capacidade::Insuficiente);
    assert!(
        rec.motivos.iter().any(|m| m.contains("disco")),
        "{:?}",
        rec.motivos
    );
}

#[test]
fn modelo_recomendado_carrega_tamanho_licenca_e_contexto_antes_do_download() {
    let diag = avaliar(&cpu_only(16), &catalogo());
    let rec = diag.recomendacao.expect("recomenda");

    assert!(rec.modelo.tamanho_bytes > 0);
    assert!(!rec.modelo.licenca.trim().is_empty());
    assert!(rec.modelo.contexto_tokens > 0);
    assert!(rec.margem_bytes > 0, "reserva para KV cache/sobrecarga");
}

#[test]
fn ollama_ja_instalado_e_reaproveitado_sem_reinstalar() {
    let mut s = cpu_only(16);
    s.runtime = RuntimeLocal::OllamaRodando {
        modelos: vec!["llama3.2:3b".into()],
    };

    let diag = avaliar(&s, &catalogo());

    assert_eq!(
        diag.runtime,
        RuntimeLocal::OllamaRodando {
            modelos: vec!["llama3.2:3b".into()]
        }
    );
    assert!(diag.reaproveita_runtime());
}

#[test]
fn diagnostico_nunca_executa_nem_le_io() {
    // Garantia estrutural: avaliar() só recebe dados observados. Uma sonda
    // inconclusiva (campo None) não derruba a avaliação.
    let s = SistemaObservado {
        arch: Arquitetura::Outra,
        cpu_logical: None,
        ram_bytes: None,
        gpu: GpuInformado::Desconhecido,
        disco_livre_bytes: None,
        runtime: RuntimeLocal::Desconhecido,
    };

    let diag = avaliar(&s, &catalogo());

    assert_eq!(diag.cpu.estado, Capacidade::Desconhecida);
    assert_eq!(diag.disco.estado, Capacidade::Desconhecida);
}

#[test]
fn modelo_que_cabe_sem_margem_e_possivel_e_nao_recomendado() {
    // 8 GiB de VRAM: o 8B ocupa 6.9 GiB (tamanho + KV) e "cabe", mas não
    // sobram os ~1 GiB de reserva. Sem essa reserva, a conta diria
    // Recomendado e o primeiro prompt longo estouraria a memória.
    let catalogo = catalogo();
    let m = catalogo
        .por_nome("llama3.1:8b-instruct-q4_K_M")
        .expect("catalogo");

    assert_eq!(classificar(m, Some(8 * GIB)), Nivel::Possivel);
    assert_eq!(classificar(m, None), Nivel::Desconhecido);
}

#[test]
fn catalogo_e_dados_serializam_para_a_casca_exibir() {
    let diag = avaliar(&cpu_only(16), &catalogo());
    let json = serde_json::to_string(&diag).expect("serializa");
    assert!(json.contains("\"recomendacao\""));
}
