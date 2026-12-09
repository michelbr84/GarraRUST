//! Testes do adaptador Ollama (#2088, S05).
//!
//! O transporte (executar `ollama serve`, `ollama pull`, POST /api/chat) é da
//! casca. Aqui prova-se a decisão: o que instalar/iniciar/baixar segundo o
//! estado observado, como ler o progresso do pull (inclusive falha e
//! interrupção retomável), e que uma resposta só vale quando veio do modelo
//! pedido, com conteúdo não vazio — sem troca silenciosa de modalidade.

use super::ollama::*;

// ---------------------------------------------------------------------------
// Planejamento a partir do estado observado
// ---------------------------------------------------------------------------

#[test]
fn ausente_no_linux_instala_pelo_script_oficial_e_verifica() {
    let passos =
        planejar(Sistema::Linux, &EstadoServidor::Ausente, "llama3.2:3b").expect("planejavel");

    assert!(matches!(
        passos.first(),
        Some(Passo::Instalar {
            metodo: MetodoInstalacao::ScriptOficial,
            requer_admin: true
        })
    ));
    assert!(passos.contains(&Passo::Iniciar));
    assert!(passos.contains(&Passo::Baixar {
        modelo: "llama3.2:3b".into()
    }));
    // A última etapa é sempre a prova real, nunca o download.
    assert_eq!(
        passos.last(),
        Some(&Passo::Verificar {
            modelo: "llama3.2:3b".into()
        })
    );
}

#[test]
fn ausente_no_windows_usa_winget_sem_pedir_admin() {
    let passos =
        planejar(Sistema::Windows, &EstadoServidor::Ausente, "llama3.2:3b").expect("planejavel");
    assert!(matches!(
        passos.first(),
        Some(Passo::Instalar {
            metodo: MetodoInstalacao::Winget,
            requer_admin: false
        })
    ));
}

#[test]
fn ausente_no_macos_nao_promete_instalacao_silenciosa() {
    // macOS: o caminho oficial é o aplicativo; nada de comando inventado.
    let passos =
        planejar(Sistema::MacOs, &EstadoServidor::Ausente, "llama3.2:3b").expect("planejavel");
    assert!(matches!(
        passos.first(),
        Some(Passo::Instalar {
            metodo: MetodoInstalacao::AplicativoOficial,
            requer_admin: false
        })
    ));
}

#[test]
fn instalado_parado_apenas_inicia_antes_de_baixar() {
    let passos = planejar(
        Sistema::Linux,
        &EstadoServidor::InstaladoParado,
        "llama3.2:3b",
    )
    .expect("planejavel");

    assert_eq!(passos.first(), Some(&Passo::Iniciar));
    assert!(!passos.iter().any(|p| matches!(p, Passo::Instalar { .. })));
}

#[test]
fn rodando_com_modelo_presente_nao_baixa_de_novo() {
    // Critério de upgrade: modelo íntegro já baixado não é baixado outra vez.
    let estado = EstadoServidor::Rodando {
        versao: Some("0.5.7".into()),
        modelos: vec!["llama3.2:3b".into(), "qwen2.5:7b".into()],
    };
    let passos = planejar(Sistema::Linux, &estado, "llama3.2:3b").expect("planejavel");

    assert_eq!(
        passos,
        vec![Passo::Verificar {
            modelo: "llama3.2:3b".into()
        }]
    );
}

#[test]
fn rodando_sem_modelo_baixa_e_verifica() {
    let estado = EstadoServidor::Rodando {
        versao: None,
        modelos: vec!["qwen2.5:7b".into()],
    };
    let passos = planejar(Sistema::Linux, &estado, "llama3.2:3b").expect("planejavel");

    assert_eq!(
        passos,
        vec![
            Passo::Baixar {
                modelo: "llama3.2:3b".into()
            },
            Passo::Verificar {
                modelo: "llama3.2:3b".into()
            },
        ]
    );
}

#[test]
fn servidor_incompativel_e_recusado_sem_tocar_no_que_existe() {
    // Reconhecer um servidor compatível existente é suportado; assumir um
    // desconhecido e escrever por cima, não.
    let estado = EstadoServidor::Incompativel {
        detalhe: "responde em /api/chat com esquema divergente".into(),
    };
    assert!(matches!(
        planejar(Sistema::Linux, &estado, "llama3.2:3b"),
        Err(ErroOllama::ServidorIncompativel { .. })
    ));
}

#[test]
fn modelo_vazio_e_recusado() {
    assert_eq!(
        planejar(Sistema::Linux, &EstadoServidor::Ausente, "   "),
        Err(ErroOllama::ModeloInvalido)
    );
}

// ---------------------------------------------------------------------------
// Progresso do pull (NDJSON do `ollama pull`)
// ---------------------------------------------------------------------------

#[test]
fn pull_sem_sucesso_fica_incompleto_e_retomavel() {
    let mut pull = Pull::novo();
    pull.alimentar(r#"{"status":"pulling manifest"}"#)
        .expect("linha valida");
    pull.finalizar();

    assert_eq!(pull.estado(), EstadoPull::Interrompido);
    assert!(pull.retomavel());
    assert!(!pull.concluido());
}

#[test]
fn pull_com_sucesso_conclui_em_cem_por_cento() {
    let mut pull = Pull::novo();
    pull.alimentar(r#"{"status":"success"}"#)
        .expect("linha valida");
    pull.finalizar();

    assert_eq!(pull.estado(), EstadoPull::Completo);
    assert_eq!(pull.percentual(), Some(100));
    assert!(!pull.retomavel());
}

#[test]
fn pull_soma_camadas_para_o_percentual() {
    let mut pull = Pull::novo();
    pull.alimentar(r#"{"status":"downloading","digest":"sha256:aa","total":100,"completed":50}"#)
        .expect("camada a");
    pull.alimentar(r#"{"status":"downloading","digest":"sha256:bb","total":300,"completed":0}"#)
        .expect("camada b");
    assert_eq!(pull.percentual(), Some(12)); // 50 / 400

    pull.alimentar(r#"{"status":"downloading","digest":"sha256:bb","total":300,"completed":300}"#)
        .expect("camada b completa");
    assert_eq!(pull.percentual(), Some(87)); // 350 / 400
}

#[test]
fn pull_detecta_erro_do_servidor() {
    let mut pull = Pull::novo();
    let erro = pull
        .alimentar(r#"{"error":"file does not exist"}"#)
        .expect_err("erro deve propagar");

    assert!(matches!(erro, ErroOllama::PullFalhou { .. }));
    assert_eq!(pull.estado(), EstadoPull::Falhou);
    assert!(pull.retomavel());
    assert!(pull.erro().is_some());
}

#[test]
fn linha_ndjson_malformada_nao_derruba_o_download() {
    let mut pull = Pull::novo();
    assert_eq!(
        pull.alimentar("isto nao e json"),
        Err(ErroOllama::LinhaInvalida)
    );
    // Estado continua baixando: uma linha ruim não invalida o parcial.
    assert_eq!(pull.estado(), EstadoPull::Baixando);
}

// ---------------------------------------------------------------------------
// Resposta do /api/chat
// ---------------------------------------------------------------------------

#[test]
fn resposta_do_modelo_pedido_com_conteudo_e_aceita() {
    let corpo =
        r#"{"model":"llama3.2:3b","message":{"role":"assistant","content":"Ola!"},"done":true}"#;
    let ok = verificar_resposta("llama3.2:3b", 200, corpo).expect("resposta valida");
    assert_eq!(ok.modelo, "llama3.2:3b");
    assert_eq!(ok.conteudo, "Ola!");
}

#[test]
fn resposta_vazia_nao_e_aceite() {
    let corpo = r#"{"model":"llama3.2:3b","message":{"role":"assistant","content":"   "}}"#;
    assert_eq!(
        verificar_resposta("llama3.2:3b", 200, corpo),
        Err(FalhaInferencia::RespostaVazia)
    );
}

#[test]
fn modelo_diferente_do_pedido_e_recusado_sem_trocar_de_modalidade() {
    // O servidor respondeu com outro modelo: aceitar seria trocar a escolha
    // do usuário em silêncio.
    let corpo = r#"{"model":"qwen2.5:7b","message":{"role":"assistant","content":"Ola!"}}"#;
    assert_eq!(
        verificar_resposta("llama3.2:3b", 200, corpo),
        Err(FalhaInferencia::ModeloTrocado)
    );
}

#[test]
fn erro_de_memoria_vira_falha_com_alternativas_explicitas() {
    let corpo = r#"{"error":"model requires more system memory (8.0 GiB) than is available"}"#;
    let falha = verificar_resposta("llama3.2:3b", 500, corpo).expect_err("deve falhar");

    assert_eq!(falha, FalhaInferencia::Memoria);
    assert_eq!(
        alternativas(falha),
        vec![
            Alternativa::ModeloMenor,
            Alternativa::Cpu,
            Alternativa::Online
        ]
    );
}

#[test]
fn modelo_ausente_no_servidor_e_distinto_de_falha_de_memoria() {
    let corpo = r#"{"error":"model 'llama3.2:3b' not found"}"#;
    assert_eq!(
        verificar_resposta("llama3.2:3b", 404, corpo),
        Err(FalhaInferencia::ModeloAusente)
    );
}

#[test]
fn status_nao_200_sem_corpo_json_nao_vira_sucesso() {
    // 200 com HTML de host estático já enganou antes: aqui 200 exige o JSON
    // do Ollama com `model` e `message.content`.
    assert_eq!(
        verificar_resposta("llama3.2:3b", 200, "<html>ok</html>"),
        Err(FalhaInferencia::Servidor)
    );
}

// ---------------------------------------------------------------------------
// Regressões da revisão independente
// ---------------------------------------------------------------------------

#[test]
fn camada_anunciada_sem_completed_entra_no_denominador() {
    // O primeiro evento de cada camada traz so `total`. Fora do denominador,
    // a barra chegava a 100% com 90% do download ainda por vir.
    let mut pull = Pull::novo();
    pull.alimentar(r#"{"status":"pulling aa","digest":"sha256:aa","total":100,"completed":100}"#)
        .expect("camada a");
    pull.alimentar(r#"{"status":"pulling bb","digest":"sha256:bb","total":900}"#)
        .expect("camada b anunciada");
    assert_eq!(pull.percentual(), Some(10));
    assert!(!pull.concluido());
}

#[test]
fn linha_sem_completed_nao_zera_o_progresso_ja_visto() {
    let mut pull = Pull::novo();
    pull.alimentar(r#"{"status":"pulling aa","digest":"sha256:aa","total":100,"completed":40}"#)
        .expect("progresso");
    pull.alimentar(r#"{"status":"verifying","digest":"sha256:aa","total":100}"#)
        .expect("linha sem completed");
    assert_eq!(pull.percentual(), Some(40));
}

#[test]
fn totais_absurdos_nao_estouram_a_soma() {
    let mut pull = Pull::novo();
    let linha = |d: &str| {
        format!(
            r#"{{"status":"pulling","digest":"{d}","total":18446744073709551615,"completed":18446744073709551615}}"#
        )
    };
    pull.alimentar(&linha("sha256:aa")).expect("a");
    pull.alimentar(&linha("sha256:bb")).expect("b");
    let p = pull.percentual().expect("ha total");
    assert_eq!(p, 100);
}

#[test]
fn modelo_presente_com_tag_implicita_nao_e_baixado_de_novo() {
    // `/api/tags` devolve sempre o nome com tag; pedir "llama3" e o mesmo
    // modelo que "llama3:latest".
    let estado = EstadoServidor::Rodando {
        versao: Some("0.5.0".into()),
        modelos: vec!["Llama3:latest".into()],
    };
    let passos = planejar(Sistema::Linux, &estado, "llama3").expect("planejavel");
    assert!(
        !passos.iter().any(|p| matches!(p, Passo::Baixar { .. })),
        "{passos:?}"
    );
}

#[test]
fn tag_diferente_continua_sendo_outro_modelo() {
    let corpo = r#"{"model":"llama3:8b","message":{"role":"assistant","content":"Ola!"}}"#;
    assert_eq!(
        verificar_resposta("llama3", 200, corpo),
        Err(FalhaInferencia::ModeloTrocado)
    );
    let ok = r#"{"model":"llama3:latest","message":{"role":"assistant","content":"Ola!"}}"#;
    assert!(verificar_resposta("llama3", 200, ok).is_ok());
}

#[test]
fn json_de_outro_esquema_com_200_e_servidor_e_nao_resposta_vazia() {
    // Servidor OpenAI-compativel na porta do Ollama: nao e "resposta vazia"
    // (que sugere modelo menor), e servidor fora do esquema.
    let corpo = r#"{"model":"llama3.2:3b","choices":[{"message":{"content":"oi"}}]}"#;
    assert_eq!(
        verificar_resposta("llama3.2:3b", 200, corpo),
        Err(FalhaInferencia::Servidor)
    );
}

#[test]
fn modelo_trocado_vence_resposta_vazia() {
    let corpo = r#"{"model":"outro:1b","message":{"content":"   "}}"#;
    assert_eq!(
        verificar_resposta("llama3.2:3b", 200, corpo),
        Err(FalhaInferencia::ModeloTrocado)
    );
}

#[test]
fn erro_no_corpo_e_classificado_mesmo_com_status_200() {
    let corpo = r#"{"error":"model requires more system memory (9 GiB) than is available"}"#;
    assert_eq!(
        verificar_resposta("llama3.2:3b", 200, corpo),
        Err(FalhaInferencia::Memoria)
    );
}

#[test]
fn linha_em_branco_do_stream_e_ignorada() {
    let mut pull = Pull::novo();
    let corpo = "{\"status\":\"pulling\",\"digest\":\"sha256:aa\",\"total\":10,\"completed\":5}\n\n  \n{\"status\":\"success\"}\n";
    for linha in corpo.split('\n') {
        pull.alimentar(linha).expect("linha em branco nao e erro");
    }
    assert!(pull.concluido());
}

#[test]
fn linha_tardia_depois_de_success_nao_desfaz_o_pull() {
    let mut pull = Pull::novo();
    pull.alimentar(r#"{"status":"success"}"#).expect("success");
    pull.alimentar(r#"{"error":"connection reset"}"#)
        .expect("linha tardia e ignorada");
    pull.alimentar(r#"{"status":"#)
        .expect("pedaco truncado depois de success e ignorado");
    pull.finalizar();
    assert!(pull.concluido());
    assert!(!pull.retomavel());
}

#[test]
fn resposta_em_stream_nao_e_envelope_valido() {
    let corpo = "{\"model\":\"llama3\",\"message\":{\"content\":\"oi\"},\"done\":false}\n{\"model\":\"llama3\",\"done\":true}\n";
    assert_eq!(
        verificar_resposta("llama3", 200, corpo),
        Err(FalhaInferencia::Servidor)
    );
}
