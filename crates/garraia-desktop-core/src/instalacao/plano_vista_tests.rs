//! Testes da vista do plano de instalação (#2085, S02).
//!
//! A tela precisa exibir o plano **concreto** antes de baixar: cada passo com o
//! seu custo, o total de download, o pico de disco (que inclui o backup dos
//! dados numa atualização) e se ele cabe no espaço livre informado. O que se
//! prova aqui é que a vista deriva tudo do [`Plano`] e que ela nunca arredonda
//! a falta de espaço a favor da instalação.

use super::plano::{Diretorios, EntradaPlano, Tamanhos};
use super::plano_vista::vista;
use crate::instalacao::Origem;
use std::path::PathBuf;

fn base() -> PathBuf {
    std::env::temp_dir().join("garraia-plano-vista-teste")
}

fn dirs() -> Diretorios {
    Diretorios {
        programa: base().join("programa"),
        dados: base().join("dados"),
        modelos: base().join("modelos"),
    }
}

fn tamanhos() -> Tamanhos {
    Tamanhos {
        download: 40_000_000,
        instalado: 120_000_000,
    }
}

fn entrada(instalada: Option<Origem>, nova: Origem) -> EntradaPlano {
    EntradaPlano {
        instalada,
        nova,
        dirs: dirs(),
        programa_do_sistema: false,
        tamanhos: tamanhos(),
    }
}

// ---------------------------------------------------------------------------
// Instalação limpa
// ---------------------------------------------------------------------------

#[test]
fn instalacao_limpa_mostra_download_e_disco_do_plano() {
    let plano = super::plano::planejar(entrada(None, Origem::Deb)).expect("plano valido");
    let vista = vista(&plano, 300_000_000, 0);

    assert_eq!(vista.download_total, 40_000_000);
    // Baixar (40 MB) + instalar (120 MB).
    assert_eq!(vista.disco_total, 160_000_000);
    // Sem dados do usuário para preservar, o pico é o próprio disco do plano.
    assert_eq!(vista.espaco_necessario, 160_000_000);
    assert_eq!(vista.espaco_disponivel, 300_000_000);
    assert!(vista.cabe);
    assert_eq!(vista.falta_bytes, 0);
}

#[test]
fn instalacao_limpa_lista_passo_a_passo_com_etapa_e_custo() {
    let plano = super::plano::planejar(entrada(None, Origem::Deb)).expect("plano valido");
    let vista = vista(&plano, 300_000_000, 0);

    assert_eq!(vista.passos.len(), 4);
    assert_eq!(vista.passos[0].etapa, "baixar");
    assert_eq!(vista.passos[0].download_bytes, 40_000_000);
    assert_eq!(vista.passos[0].disco_bytes, 40_000_000);
    assert_eq!(vista.passos[2].etapa, "instalar_pacote_nativo");
    assert_eq!(vista.passos[2].disco_bytes, 120_000_000);
    // A ordem exibida é a ordem de execução do plano.
    let etapas: Vec<&str> = vista.passos.iter().map(|p| p.etapa.as_str()).collect();
    assert_eq!(
        etapas,
        vec![
            "baixar",
            "verificar_artefato",
            "instalar_pacote_nativo",
            "criar_atalho"
        ]
    );
}

// ---------------------------------------------------------------------------
// Atualização com backup dos dados
// ---------------------------------------------------------------------------

#[test]
fn atualizacao_soma_backup_dos_dados_ao_pico_de_disco() {
    let plano =
        super::plano::planejar(entrada(Some(Origem::Deb), Origem::Deb)).expect("plano valido");
    let vista = vista(&plano, 300_000_000, 50_000_000);

    assert_eq!(vista.disco_total, 160_000_000);
    // O backup protegido coexiste com o original durante a troca.
    assert_eq!(vista.espaco_necessario, 210_000_000);
    assert!(vista.cabe);
}

#[test]
fn atualizacao_sem_espaco_para_o_backup_nao_cabe_e_informa_o_que_falta() {
    let plano =
        super::plano::planejar(entrada(Some(Origem::Deb), Origem::Deb)).expect("plano valido");
    // Livre suficiente para o disco do plano (160 MB), insuficiente para o pico (210 MB).
    let vista = vista(&plano, 180_000_000, 50_000_000);

    assert!(!vista.cabe);
    assert_eq!(vista.espaco_necessario, 210_000_000);
    assert_eq!(vista.falta_bytes, 30_000_000);
    // O veredito da vista tem de bater com o bloqueio do próprio plano.
    assert_eq!(
        vista.cabe,
        !plano.verificar_espaco(180_000_000, 50_000_000).bloqueia()
    );
}

// ---------------------------------------------------------------------------
// Elevação e passos destrutivos
// ---------------------------------------------------------------------------

#[test]
fn elevacao_e_destrutivo_aparecem_no_passo_e_no_topo() {
    // AppImage instalado -> deb novo: remover o anterior é privilegiado e destrutivo.
    let plano =
        super::plano::planejar(entrada(Some(Origem::AppImage), Origem::Deb)).expect("plano valido");
    let vista = vista(&plano, 500_000_000, 0);

    assert!(vista.requer_elevacao);
    assert!(vista.tem_passo_destrutivo);
    let primeiro = &vista.passos[0];
    assert_eq!(primeiro.etapa, "remover_anterior");
    assert!(primeiro.elevacao);
    assert!(primeiro.destrutivo);
    // O passo que não executa nada não pede elevação.
    let baixar = vista
        .passos
        .iter()
        .find(|p| p.etapa == "baixar")
        .expect("passo baixar");
    assert!(!baixar.elevacao);
    assert!(!baixar.destrutivo);
}

#[test]
fn vista_nao_promete_plano_quando_a_origem_e_desconhecida() {
    // A própria vista só recebe plano válido; o contrato é que ela não inventa
    // plano a partir de entrada crua. Aqui se prova que `planejar` recusa antes.
    let erro = super::plano::planejar(entrada(None, Origem::Desconhecida)).unwrap_err();
    assert!(matches!(
        erro,
        super::plano::ErroPlano::EstrategiaIndefinida
    ));
}

// ---------------------------------------------------------------------------
// Custos do plano antes de baixar (estimativa por formato)
// ---------------------------------------------------------------------------

#[test]
fn pacote_nativo_estima_disco_acima_do_arquivo_comprimido() {
    let custos = super::plano_vista::tamanhos_do_plano(Origem::Deb, 40_000_000);
    assert_eq!(custos.tamanhos.download, 40_000_000);
    // O manifesto só publica o tamanho comprimido; o pacote ocupa mais instalado.
    assert_eq!(custos.tamanhos.instalado, 120_000_000);
    assert!(custos.instalado_estimado);
}

#[test]
fn appimage_usa_o_proprio_arquivo_como_custo_de_disco() {
    let custos = super::plano_vista::tamanhos_do_plano(Origem::AppImage, 40_000_000);
    assert_eq!(custos.tamanhos.instalado, 40_000_000);
    // AppImage é o próprio arquivo: é medida, não estimativa.
    assert!(!custos.instalado_estimado);
}

#[test]
fn dmg_estima_bundle_maior_que_o_arquivo() {
    let custos = super::plano_vista::tamanhos_do_plano(Origem::Dmg, 40_000_000);
    assert_eq!(custos.tamanhos.instalado, 80_000_000);
    assert!(custos.instalado_estimado);
}

#[test]
fn estimativa_satura_em_vez_de_estourar() {
    let custos = super::plano_vista::tamanhos_do_plano(Origem::Deb, u64::MAX);
    assert_eq!(custos.tamanhos.download, u64::MAX);
    assert_eq!(custos.tamanhos.instalado, u64::MAX);
}

// ---------------------------------------------------------------------------
// Dados em uso que o backup da atualização precisa copiar (#2085, S02)
// ---------------------------------------------------------------------------

/// Raiz isolada por teste, sem depender de caminho fixo entre execuções.
fn raiz_isolada(nome: &str) -> PathBuf {
    let raiz =
        std::env::temp_dir().join(format!("garraia-plano-vista-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&raiz);
    std::fs::create_dir_all(&raiz).expect("criar raiz do teste");
    raiz
}

#[test]
fn dados_em_uso_soma_arquivos_numa_arvore() {
    let raiz = raiz_isolada("soma");
    std::fs::write(raiz.join("banco.db"), vec![0u8; 1_000]).expect("arquivo 1");
    let sub = raiz.join("sessoes");
    std::fs::create_dir_all(&sub).expect("criar subdir");
    std::fs::write(sub.join("sessao.json"), vec![0u8; 2_500]).expect("arquivo 2");
    std::fs::write(sub.join("config.toml"), vec![0u8; 500]).expect("arquivo 3");

    assert_eq!(super::plano_vista::dados_em_uso(&raiz), 4_000);
}

#[test]
fn dados_em_uso_de_raiz_ausente_e_zero_sem_prometer() {
    let raiz = raiz_isolada("ausente").join("nao-existe");
    assert_eq!(super::plano_vista::dados_em_uso(&raiz), 0);
}

#[cfg(unix)]
#[test]
fn dados_em_uso_nao_segue_symlink_que_sairia_da_raiz() {
    let raiz = raiz_isolada("symlink");
    let fora = raiz.join("fora");
    std::fs::create_dir_all(&fora).expect("criar pasta de fora");
    std::fs::write(fora.join("grande.bin"), vec![0u8; 10_000]).expect("arquivo grande");
    let dados = raiz.join("dados");
    std::fs::create_dir_all(&dados).expect("criar dados");
    std::fs::write(dados.join("pequeno.bin"), vec![0u8; 300]).expect("arquivo pequeno");
    std::os::unix::fs::symlink(fora.join("grande.bin"), dados.join("atalho.bin"))
        .expect("criar symlink");

    // Só o arquivo regular conta: o symlink não é copiado pelo backup e
    // contá-lo inflaria o pico com bytes que não serão gravados.
    assert_eq!(super::plano_vista::dados_em_uso(&dados), 300);
}
