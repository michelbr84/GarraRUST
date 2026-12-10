//! Testes da jornada do modelo local (#2088).

use super::modelo_local::{Aviso, ErroJornada, Etapa, Jornada, Modalidade, plano_para};
use super::ollama::{Alternativa, EstadoServidor, Passo, Sistema};

fn aviso() -> Aviso {
    Jornada::anunciar(
        "qwen3:8b",
        "cabe na sua RAM",
        5_000_000_000,
        40_000_000_000,
        "Apache-2.0",
    )
    .expect("aviso valido")
}

fn corpo_ok(modelo: &str) -> String {
    format!(r#"{{"model":"{modelo}","message":{{"role":"assistant","content":"ok"}},"done":true}}"#)
}

#[test]
fn aviso_sem_disico_suficiente_recusa_antes_do_download() {
    let erro =
        Jornada::anunciar("qwen3:8b", "m", 9_000_000_000, 1_000_000_000, "Apache-2.0").unwrap_err();
    assert_eq!(
        erro,
        ErroJornada::DiscoInsuficiente {
            faltam_bytes: 8_000_000_000
        }
    );
}

#[test]
fn aviso_sem_licenca_nao_e_oferecido() {
    let erro = Jornada::anunciar("qwen3:8b", "m", 10, 10, "  ").expect_err("licenca vazia recusa");
    assert_eq!(erro, ErroJornada::LicencaAusente);
}

#[test]
fn download_interrompido_retoma_com_o_parcial() {
    let mut j = Jornada::iniciar(aviso());
    let plano = plano_para(
        Sistema::Linux,
        &EstadoServidor::Rodando {
            versao: None,
            modelos: vec![],
        },
        "qwen3:8b",
    )
    .expect("plano valido");
    assert_eq!(j.preparar_download(&plano), Etapa::Download);
    j.alimentar(r#"{"status":"pulling","digest":"sha256:a","total":100,"completed":40}"#)
        .unwrap();
    assert_eq!(j.percentual(), Some(40));
    // stream fecha sem success → interrompido, não concluído
    assert_eq!(j.fechar_download(), Etapa::Download);
    assert_eq!(j.retomar().unwrap(), Etapa::Download);
    assert_eq!(j.percentual(), Some(40), "parcial preservado na retomada");
}

#[test]
fn download_concluido_nao_e_resposta() {
    let mut j = Jornada::iniciar(aviso());
    let plano = plano_para(
        Sistema::Linux,
        &EstadoServidor::Rodando {
            versao: None,
            modelos: vec![],
        },
        "qwen3:8b",
    )
    .expect("plano valido");
    j.preparar_download(&plano);
    j.alimentar(r#"{"status":"success"}"#).unwrap();
    assert_eq!(j.fechar_download(), Etapa::Prova);
    assert!(j.resposta().is_none());
}

#[test]
fn modelo_ja_integro_nao_baixa_de_novo() {
    let mut j = Jornada::iniciar(aviso());
    let plano = plano_para(
        Sistema::Linux,
        &EstadoServidor::Rodando {
            versao: Some("0.5".into()),
            modelos: vec!["qwen3:8b".into()],
        },
        "qwen3:8b",
    )
    .expect("plano valido");
    assert_eq!(
        plano,
        vec![Passo::Verificar {
            modelo: "qwen3:8b".into()
        }]
    );
    assert_eq!(j.preparar_download(&plano), Etapa::Prova);
    assert_eq!(j.percentual(), None, "sem download nao ha percentual");
}

#[test]
fn resposta_real_conclui_e_resposta_vazia_nao() {
    let mut j = Jornada::iniciar(aviso());
    let vazia = r#"{"model":"qwen3:8b","message":{"role":"assistant","content":"  "}}"#;
    assert!(j.provar("qwen3:8b", 200, vazia).is_err());
    assert_eq!(j.etapa(), Etapa::Falhou);

    let mut j2 = Jornada::iniciar(aviso());
    let corpo = corpo_ok("qwen3:8b");
    let resposta = j2.provar("qwen3:8b", 200, &corpo).expect("prova");
    assert_eq!(resposta.conteudo, "ok");
    assert_eq!(j2.etapa(), Etapa::Concluida);
}

#[test]
fn falha_de_memoria_nao_troca_para_online_sozinha() {
    let mut j = Jornada::iniciar(aviso());
    let oom = r#"{"error":"model requires more system memory"}"#;
    assert!(j.provar("qwen3:8b", 500, oom).is_err());
    assert_eq!(
        j.alternativas(),
        vec![
            Alternativa::ModeloMenor,
            Alternativa::Cpu,
            Alternativa::Online
        ]
    );
    assert_eq!(
        j.modalidade(),
        Modalidade::Local,
        "modalidade intacta apos falha"
    );

    assert_eq!(
        j.trocar_para_online(false),
        Err(ErroJornada::TrocaNaoConfirmada)
    );
    assert_eq!(j.modalidade(), Modalidade::Local);
    j.trocar_para_online(true).unwrap();
    assert_eq!(j.modalidade(), Modalidade::Online);
}

#[test]
fn retomar_sem_interrupcao_e_erro_de_etapa() {
    let mut j = Jornada::iniciar(aviso());
    assert!(matches!(
        j.retomar(),
        Err(ErroJornada::EtapaInvalida { .. })
    ));
}

#[test]
fn servidor_incompativel_nao_vira_plano_vazio() {
    // Um servidor fora do esquema suportado precisa chegar à tela como erro:
    // plano vazio é indistinguível de "nada a fazer" e faria o Setup seguir
    // para a prova contra um servidor que não fala o protocolo.
    let erro = plano_para(
        Sistema::Linux,
        &EstadoServidor::Incompativel {
            detalhe: "responde na porta mas nao e Ollama".into(),
        },
        "qwen3:8b",
    )
    .expect_err("servidor incompativel nao pode virar plano");
    assert_eq!(
        erro,
        super::ollama::ErroOllama::ServidorIncompativel {
            detalhe: "responde na porta mas nao e Ollama".into()
        }
    );
}
