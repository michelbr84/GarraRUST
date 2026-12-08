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

// ---------------------------------------------------------------------------
// GPU fraca e disco curto mudam a ESCOLHA, não só o texto
// ---------------------------------------------------------------------------

#[test]
fn gpu_fraca_nao_torna_pior_que_a_mesma_maquina_sem_gpu() {
    // 32 GiB de RAM com uma placa de 2 GiB: nada cabe na VRAM, mas a CPU
    // continua la. Antes a VRAM substituia a RAM e o veredito era
    // Insuficiente / "use Online" — pior do que sem GPU nenhuma.
    let sem_gpu = avaliar(&cpu_only(32), &catalogo());
    let mut s = cpu_only(32);
    s.gpu = GpuInformado::Nvidia {
        vram_bytes: Some(2 * GIB),
    };
    let com_gpu = avaliar(&s, &catalogo());

    let a = sem_gpu.recomendacao.clone().expect("recomenda sem gpu");
    let b = com_gpu
        .recomendacao
        .clone()
        .expect("recomenda com gpu fraca");
    assert_eq!(a.nivel, Nivel::Recomendado);
    assert_eq!(b.nivel, Nivel::Recomendado, "{b:?}");
    assert_eq!(b.modelo.nome, a.modelo.nome);
    assert_eq!(com_gpu.memoria_disponivel(), Some(32 * GIB));
    assert!(
        b.motivos.iter().any(|m| m.contains("RAM")),
        "a tela precisa dizer que a conta foi pela RAM: {:?}",
        b.motivos
    );
}

#[test]
fn amd_fraca_tambem_cai_para_a_ram() {
    let mut s = cpu_only(32);
    s.gpu = GpuInformado::Amd {
        vram_bytes: Some(GIB),
    };
    let diag = avaliar(&s, &catalogo());
    assert_eq!(diag.memoria_disponivel(), Some(32 * GIB));
    assert_eq!(
        diag.recomendacao.expect("recomenda").nivel,
        Nivel::Recomendado
    );
}

#[test]
fn disco_curto_troca_o_modelo_por_um_que_cabe() {
    // 5 GiB livres: o de 20 GiB nao pode ser a recomendacao, mas ha modelo
    // pequeno no catalogo que cabe em disco e em memoria.
    let mut s = cpu_only(32);
    s.disco_livre_bytes = Some(5 * GIB);

    let diag = avaliar(&s, &catalogo());
    let rec = diag.recomendacao.as_ref().expect("recomenda");

    assert!(
        rec.modelo.tamanho_bytes + GIB <= 5 * GIB,
        "escolheu {} ({} bytes) para 5 GiB livres",
        rec.modelo.nome,
        rec.modelo.tamanho_bytes
    );
    assert_eq!(diag.disco.estado, Capacidade::Ok);
    assert_eq!(rec.nivel, Nivel::Recomendado);
    assert!(
        rec.motivos.iter().any(|m| m.contains("disco")),
        "a tela precisa dizer que o disco limitou a escolha: {:?}",
        rec.motivos
    );
}

#[test]
fn sem_disco_para_nenhum_modelo_o_nivel_nao_fica_recomendado() {
    let mut s = cpu_only(32);
    s.disco_livre_bytes = Some(GIB);

    let diag = avaliar(&s, &catalogo());
    let rec = diag.recomendacao.as_ref().expect("recomenda");

    assert_eq!(diag.disco.estado, Capacidade::Insuficiente);
    assert_eq!(rec.nivel, Nivel::Insuficiente, "{rec:?}");
}

#[test]
fn catalogo_vazio_nao_descarta_a_sonda_de_disco() {
    let diag = avaliar(&cpu_only(32), &CatalogoModelos { modelos: vec![] });
    assert!(diag.recomendacao.is_none());
    assert_eq!(diag.disco.estado, Capacidade::Ok);
}

#[test]
fn placa_melhor_nunca_recomenda_modelo_menor_que_placa_pior() {
    // Com a GPU comportando algum modelo, a conta fica na VRAM: mais VRAM
    // so pode manter ou aumentar o modelo. Comparar nivel entre caminhos
    // dava 32b para 4 GiB de VRAM e 3b para 6 GiB.
    let escolha = |vram: u64| {
        let mut s = cpu_only(64);
        s.gpu = GpuInformado::Nvidia {
            vram_bytes: Some(vram * GIB),
        };
        let d = avaliar(&s, &catalogo());
        (
            d.memoria_disponivel(),
            d.recomendacao.expect("recomenda").modelo,
        )
    };
    let mut anterior = 0u64;
    for vram in [4, 6, 8, 12, 16, 24] {
        let (memoria, modelo) = escolha(vram);
        assert_eq!(memoria, Some(vram * GIB), "{vram} GiB deveria usar a VRAM");
        assert!(
            modelo.tamanho_bytes >= anterior,
            "{vram} GiB escolheu {} menor que a placa anterior",
            modelo.nome
        );
        anterior = modelo.tamanho_bytes;
    }
}
