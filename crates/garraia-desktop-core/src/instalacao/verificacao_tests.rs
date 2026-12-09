use super::verificacao::{
    Acao, Aceite, Campo, Canal, CanalAprovado, Componente, ConfigCanal, Entrega, ErroTeste,
    EscolhaCanal, EstadoComponente, EstadoTeste, Evento, Fase, IdentificadorTeste, Limite, Motivo,
    PreVoo, Prova, Relatorio, Vinculo,
};

fn identificador() -> IdentificadorTeste {
    IdentificadorTeste::novo("setup-abc123").expect("identificador valido")
}

fn vinculo() -> Vinculo {
    Vinculo::novo(
        "0.6.0",
        "instalacao-1",
        7,
        "modelo-a",
        "conta-a",
        Canal::Telegram,
        "chat-42",
        &"ab".repeat(32),
    )
    .expect("vinculo valido")
}

fn evento(fase: Fase, observado: &Vinculo, instante_ms: u64) -> Evento {
    Evento::novo(
        fase,
        identificador(),
        "corr-1",
        observado.clone(),
        instante_ms,
    )
}

fn prova_completa() -> Prova {
    let v = vinculo();
    let mut p = Prova::nova(identificador(), v.clone(), 1_000);
    p.registrar(evento(Fase::Recebimento, &v, 1_100)).unwrap();
    p.registrar(evento(Fase::Processamento, &v, 1_300)).unwrap();
    p.registrar(evento(Fase::Resposta, &v, 1_600)).unwrap();
    p
}

#[test]
fn identificador_precisa_de_tamanho_minimo() {
    assert_eq!(
        IdentificadorTeste::novo("abc123").unwrap_err(),
        ErroTeste::IdentificadorInvalido
    );
}

#[test]
fn identificador_aceita_limite_de_sessenta_e_quatro() {
    assert!(IdentificadorTeste::novo(&"a".repeat(64)).is_ok());
    assert_eq!(
        IdentificadorTeste::novo(&"a".repeat(65)).unwrap_err(),
        ErroTeste::IdentificadorInvalido
    );
}

#[test]
fn identificador_recusa_caractere_fora_do_alfabeto() {
    assert_eq!(
        IdentificadorTeste::novo("setup abc123").unwrap_err(),
        ErroTeste::IdentificadorInvalido
    );
}

#[test]
fn vinculo_recusa_campo_vazio() {
    assert_eq!(
        Vinculo::novo(
            "0.6.0",
            "",
            7,
            "modelo-a",
            "conta-a",
            Canal::App,
            "chat-1",
            &"ab".repeat(32)
        )
        .unwrap_err(),
        ErroTeste::VinculoInvalido
    );
}

#[test]
fn vinculo_recusa_prompt_em_texto_puro() {
    assert_eq!(
        Vinculo::novo(
            "0.6.0",
            "i1",
            1,
            "m",
            "c",
            Canal::App,
            "chat-1",
            "prompt secreto do usuario"
        )
        .unwrap_err(),
        ErroTeste::PromptInvalido
    );
}

#[test]
fn prova_completa_na_ordem_conclui() {
    let p = prova_completa();
    assert!(p.concluida());
    assert_eq!(
        p.fases(),
        &[Fase::Recebimento, Fase::Processamento, Fase::Resposta]
    );
}

#[test]
fn prova_recusa_processamento_antes_do_recebimento() {
    let v = vinculo();
    let mut p = Prova::nova(identificador(), v.clone(), 1_000);
    assert_eq!(
        p.registrar(evento(Fase::Processamento, &v, 1_100))
            .unwrap_err(),
        ErroTeste::ForaDeOrdem
    );
}

#[test]
fn prova_recusa_resposta_sem_processamento() {
    let v = vinculo();
    let mut p = Prova::nova(identificador(), v.clone(), 1_000);
    p.registrar(evento(Fase::Recebimento, &v, 1_100)).unwrap();
    assert_eq!(
        p.registrar(evento(Fase::Resposta, &v, 1_200)).unwrap_err(),
        ErroTeste::ForaDeOrdem
    );
}

#[test]
fn prova_recusa_duplicata() {
    let v = vinculo();
    let mut p = Prova::nova(identificador(), v.clone(), 1_000);
    p.registrar(evento(Fase::Recebimento, &v, 1_100)).unwrap();
    assert_eq!(
        p.registrar(evento(Fase::Recebimento, &v, 1_150))
            .unwrap_err(),
        ErroTeste::Duplicado
    );
}

#[test]
fn prova_recusa_resposta_duplicada() {
    let mut p = prova_completa();
    let v = vinculo();
    assert_eq!(
        p.registrar(evento(Fase::Resposta, &v, 1_700)).unwrap_err(),
        ErroTeste::Duplicado
    );
}

#[test]
fn prova_recusa_correlacao_divergente() {
    let v = vinculo();
    let mut p = Prova::nova(identificador(), v.clone(), 1_000);
    p.registrar(evento(Fase::Recebimento, &v, 1_100)).unwrap();
    let mut e = evento(Fase::Processamento, &v, 1_200);
    e.correlacao = "outra".into();
    assert_eq!(p.registrar(e).unwrap_err(), ErroTeste::CorrelacaoDivergente);
}

#[test]
fn prova_recusa_canal_diferente() {
    let v = vinculo();
    let mut outro = v.clone();
    outro.canal = Canal::WhatsApp;
    let mut p = Prova::nova(identificador(), v, 1_000);
    assert_eq!(
        p.registrar(evento(Fase::Recebimento, &outro, 1_100))
            .unwrap_err(),
        ErroTeste::CanalDivergente
    );
}

#[test]
fn prova_recusa_chat_diferente() {
    let v = vinculo();
    let mut outro = v.clone();
    outro.chat = "chat-99".into();
    let mut p = Prova::nova(identificador(), v, 1_000);
    assert_eq!(
        p.registrar(evento(Fase::Recebimento, &outro, 1_100))
            .unwrap_err(),
        ErroTeste::ChatDivergente
    );
}

#[test]
fn prova_recusa_modelo_diferente() {
    let v = vinculo();
    let mut outro = v.clone();
    outro.modelo = "modelo-b".into();
    let mut p = Prova::nova(identificador(), v, 1_000);
    assert_eq!(
        p.registrar(evento(Fase::Recebimento, &outro, 1_100))
            .unwrap_err(),
        ErroTeste::ModeloDivergente
    );
}

#[test]
fn prova_recusa_conta_diferente() {
    let v = vinculo();
    let mut outro = v.clone();
    outro.conta = "conta-b".into();
    let mut p = Prova::nova(identificador(), v, 1_000);
    assert_eq!(
        p.registrar(evento(Fase::Recebimento, &outro, 1_100))
            .unwrap_err(),
        ErroTeste::ContaDivergente
    );
}

#[test]
fn prova_recusa_runtime_errado() {
    let v = vinculo();
    let mut outro = v.clone();
    outro.instalacao = "instalacao-2".into();
    let mut p = Prova::nova(identificador(), v, 1_000);
    assert_eq!(
        p.registrar(evento(Fase::Recebimento, &outro, 1_100))
            .unwrap_err(),
        ErroTeste::InstalacaoDivergente
    );
}

#[test]
fn prova_recusa_configuracao_mudada_no_meio() {
    let v = vinculo();
    let mut p = Prova::nova(identificador(), v.clone(), 1_000);
    p.registrar(evento(Fase::Recebimento, &v, 1_100)).unwrap();
    let mut outro = v.clone();
    outro.revisao_config = 8;
    assert_eq!(
        p.registrar(evento(Fase::Processamento, &outro, 1_200))
            .unwrap_err(),
        ErroTeste::ConfiguracaoMudou
    );
}

#[test]
fn prova_recusa_versao_diferente() {
    let v = vinculo();
    let mut outro = v.clone();
    outro.versao = "0.5.4".into();
    let mut p = Prova::nova(identificador(), v, 1_000);
    assert_eq!(
        p.registrar(evento(Fase::Recebimento, &outro, 1_100))
            .unwrap_err(),
        ErroTeste::VersaoDivergente
    );
}

#[test]
fn prova_recusa_prompt_diferente() {
    let v = vinculo();
    let mut outro = v.clone();
    outro.prompt_digest = "cd".repeat(32);
    let mut p = Prova::nova(identificador(), v, 1_000);
    assert_eq!(
        p.registrar(evento(Fase::Recebimento, &outro, 1_100))
            .unwrap_err(),
        ErroTeste::PromptDivergente
    );
}

#[test]
fn prova_recusa_evento_fora_do_prazo() {
    let v = vinculo();
    let mut p = Prova::nova(identificador(), v.clone(), 1_000);
    assert_eq!(
        p.registrar(evento(Fase::Recebimento, &v, 1_000 + 180_001))
            .unwrap_err(),
        ErroTeste::Expirado
    );
}

#[test]
fn prova_recusa_resposta_tardia() {
    let v = vinculo();
    let mut p = Prova::nova(identificador(), v.clone(), 1_000);
    p.registrar(evento(Fase::Recebimento, &v, 1_100)).unwrap();
    p.registrar(evento(Fase::Processamento, &v, 1_200)).unwrap();
    assert_eq!(
        p.registrar(evento(Fase::Resposta, &v, 1_000 + 180_001))
            .unwrap_err(),
        ErroTeste::Expirado
    );
}

#[test]
fn prova_aceita_evento_no_limite_do_prazo() {
    let v = vinculo();
    let mut p = Prova::nova(identificador(), v.clone(), 1_000);
    assert_eq!(
        p.registrar(evento(Fase::Recebimento, &v, 1_000 + 180_000)),
        Ok(())
    );
}

#[test]
fn prova_recusa_evento_anterior_ao_inicio() {
    let v = vinculo();
    let mut p = Prova::nova(identificador(), v.clone(), 1_000);
    assert_eq!(
        p.registrar(evento(Fase::Recebimento, &v, 999)).unwrap_err(),
        ErroTeste::Expirado
    );
}

#[test]
fn prova_recusa_instante_que_anda_para_tras() {
    let v = vinculo();
    let mut p = Prova::nova(identificador(), v.clone(), 1_000);
    p.registrar(evento(Fase::Recebimento, &v, 5_000)).unwrap();
    assert_eq!(
        p.registrar(evento(Fase::Processamento, &v, 2_000))
            .unwrap_err(),
        ErroTeste::ForaDeOrdem
    );
    assert!(!p.concluida());
    // O evento recusado nao avanca a prova: o mesmo instante segue valido.
    p.registrar(evento(Fase::Processamento, &v, 5_000)).unwrap();
    p.registrar(evento(Fase::Resposta, &v, 5_001)).unwrap();
    assert!(p.concluida());
}

#[test]
fn fase_ja_registrada_sai_como_duplicada() {
    let v = vinculo();
    let mut p = Prova::nova(identificador(), v.clone(), 1_000);
    p.registrar(evento(Fase::Recebimento, &v, 1_100)).unwrap();
    p.registrar(evento(Fase::Processamento, &v, 1_200)).unwrap();
    assert_eq!(
        p.registrar(evento(Fase::Recebimento, &v, 1_300))
            .unwrap_err(),
        ErroTeste::Duplicado
    );
}

#[test]
fn aceite_recusa_recibo_longo_ou_fora_do_alfabeto() {
    for recibo in ["a".repeat(129), "rec 1".to_string(), "rec/1".to_string()] {
        let aceite = Aceite::novo(prova_completa(), Entrega::Recibo(recibo.clone()));
        assert_eq!(
            aceite.avaliar().unwrap_err(),
            ErroTeste::ReciboInvalido,
            "{recibo}"
        );
    }
    let no_limite = Aceite::novo(prova_completa(), Entrega::Recibo("a".repeat(128)));
    assert!(no_limite.avaliar().is_ok());
}

#[test]
fn aceite_exige_prova_completa() {
    let v = vinculo();
    let p = Prova::nova(identificador(), v, 1_000);
    let aceite = Aceite::novo(p, Entrega::Recibo("rec-1".into()));
    assert_eq!(aceite.avaliar().unwrap_err(), ErroTeste::ProvaIncompleta);
}

#[test]
fn aceite_aceita_recibo_tecnico() {
    let aceite = Aceite::novo(prova_completa(), Entrega::Recibo("rec-1".into()));
    assert!(aceite.avaliar().is_ok());
}

#[test]
fn aceite_aceita_confirmacao_do_usuario_e_registra_limite() {
    let aceite = Aceite::novo(prova_completa(), Entrega::ConfirmadaPeloUsuario);
    assert!(aceite.avaliar().is_ok());
    assert_eq!(aceite.limite(), Some(Limite::SemReciboDeVisualizacao));
}

#[test]
fn aceite_recusa_recibo_vazio() {
    let aceite = Aceite::novo(prova_completa(), Entrega::Recibo(String::new()));
    assert_eq!(aceite.avaliar().unwrap_err(), ErroTeste::ReciboInvalido);
}

#[test]
fn aceite_recusa_entrega_falha() {
    let aceite = Aceite::novo(prova_completa(), Entrega::Falhou);
    assert_eq!(aceite.avaliar().unwrap_err(), ErroTeste::EntregaFalhou);
}

#[test]
fn aceite_recusa_entrega_ausente() {
    let aceite = Aceite::novo(prova_completa(), Entrega::Ausente);
    assert_eq!(aceite.avaliar().unwrap_err(), ErroTeste::SemProvaDeEntrega);
}

#[test]
fn revalidar_detecta_cada_campo_alterado() {
    let aceite = Aceite::novo(prova_completa(), Entrega::Recibo("rec-1".into()));
    let mut atual = vinculo();
    assert!(aceite.revalidar(&atual).is_ok());

    type Caso = (Campo, Box<dyn Fn(&mut Vinculo)>);
    let casos: Vec<Caso> = vec![
        (Campo::Versao, Box::new(|v| v.versao = "0.6.1".into())),
        (
            Campo::Instalacao,
            Box::new(|v| v.instalacao = "outra".into()),
        ),
        (Campo::Configuracao, Box::new(|v| v.revisao_config += 1)),
        (Campo::Modelo, Box::new(|v| v.modelo = "outro".into())),
        (Campo::Conta, Box::new(|v| v.conta = "outra".into())),
        (Campo::Canal, Box::new(|v| v.canal = Canal::App)),
        (Campo::Chat, Box::new(|v| v.chat = "chat-43".into())),
        (
            Campo::Prompt,
            Box::new(|v| v.prompt_digest = "ef".repeat(32)),
        ),
    ];
    for (campo, muda) in casos {
        atual = vinculo();
        muda(&mut atual);
        assert_eq!(
            aceite.revalidar(&atual).unwrap_err(),
            ErroTeste::EvidenciaExpirada(campo)
        );
    }
}

#[test]
fn canal_externo_pulado_fica_nao_configurado() {
    let escolha = EscolhaCanal {
        canal: Canal::WhatsApp,
        configuracao: ConfigCanal::Pulado,
    };
    assert_eq!(
        super::verificacao::avaliar_canal(&escolha, None).unwrap_err(),
        ErroTeste::CanalNaoConfigurado
    );
}

#[test]
fn canal_externo_configurado_exige_aceite() {
    let escolha = EscolhaCanal {
        canal: Canal::Telegram,
        configuracao: ConfigCanal::Configurado,
    };
    assert_eq!(
        super::verificacao::avaliar_canal(&escolha, None).unwrap_err(),
        ErroTeste::TesteAusente
    );
}

#[test]
fn canal_externo_recusa_aceite_de_outro_canal() {
    let v = vinculo();
    let mut outro = v.clone();
    outro.canal = Canal::WhatsApp;
    outro.chat = "chat-wa".into();
    let mut p = Prova::nova(identificador(), outro.clone(), 1_000);
    p.registrar(evento(Fase::Recebimento, &outro, 1_100))
        .unwrap();
    p.registrar(evento(Fase::Processamento, &outro, 1_200))
        .unwrap();
    p.registrar(evento(Fase::Resposta, &outro, 1_300)).unwrap();
    let aceite = Aceite::novo(p, Entrega::Recibo("rec-wa".into()));
    let escolha = EscolhaCanal {
        canal: Canal::Telegram,
        configuracao: ConfigCanal::Configurado,
    };
    assert_eq!(
        super::verificacao::avaliar_canal(&escolha, Some(&aceite)).unwrap_err(),
        ErroTeste::CanalDivergente
    );
}

#[test]
fn canal_configurado_com_aceite_valido_aprova() {
    let escolha = EscolhaCanal {
        canal: Canal::Telegram,
        configuracao: ConfigCanal::Configurado,
    };
    let aceite = Aceite::novo(prova_completa(), Entrega::Recibo("rec-1".into()));
    let aprovado: CanalAprovado =
        super::verificacao::avaliar_canal(&escolha, Some(&aceite)).unwrap();
    assert_eq!(aprovado.canal(), Canal::Telegram);
}

#[test]
fn pre_voo_completo_prossegue_e_faltando_bloqueia() {
    let mut pre = PreVoo::novo();
    assert!(!pre.pode_prosseguir());
    assert_eq!(pre.faltando().len(), Componente::TODOS.len());
    for c in Componente::TODOS {
        pre.registrar(c, EstadoComponente::Ok, Motivo::Nenhum);
    }
    assert!(pre.pode_prosseguir());
    assert!(pre.bloqueios().is_empty());
}

#[test]
fn pre_voo_com_falha_bloqueia_com_acao() {
    let mut pre = PreVoo::novo();
    for c in Componente::TODOS {
        pre.registrar(c, EstadoComponente::Ok, Motivo::Nenhum);
    }
    pre.registrar(
        Componente::Cofre,
        EstadoComponente::Falha,
        Motivo::CofreIndisponivel,
    );
    assert!(!pre.pode_prosseguir());
    let b = pre.bloqueios();
    assert_eq!(b.len(), 1);
    assert_eq!(b[0].acao(), Acao::LiberarCofre);
}

fn pre_voo_ok() -> PreVoo {
    let mut pre = PreVoo::novo();
    for c in Componente::TODOS {
        pre.registrar(c, EstadoComponente::Ok, Motivo::Nenhum);
    }
    pre
}

fn escolha_telegram() -> EscolhaCanal {
    EscolhaCanal {
        canal: Canal::Telegram,
        configuracao: ConfigCanal::Configurado,
    }
}

#[test]
fn relatorio_exporta_sem_dados_privados() {
    // A prova carrega identificador, chat, conta e instalacao; o relatorio
    // derivado dela nao pode carregar nenhum.
    let aceite = Aceite::novo(prova_completa(), Entrega::ConfirmadaPeloUsuario);
    let atual = vinculo();
    let rel = Relatorio::novo(pre_voo_ok(), escolha_telegram(), Some((&aceite, &atual)));
    let texto = rel.exportar();
    assert!(texto.contains("aprovado_pelo_usuario"));
    assert!(texto.contains("sem_recibo_de_visualizacao"));
    for privado in [
        "setup-abc123",
        "corr-1",
        "chat-42",
        "conta-a",
        "instalacao-1",
        "modelo-a",
        &"ab".repeat(32),
    ] {
        assert!(!texto.contains(privado), "relatorio vazou {privado}");
    }
}

#[test]
fn relatorio_marca_teste_nao_feito() {
    let rel = Relatorio::novo(
        PreVoo::novo(),
        EscolhaCanal {
            canal: Canal::App,
            configuracao: ConfigCanal::Configurado,
        },
        None,
    );
    assert_eq!(rel.teste(), EstadoTeste::NaoFeito);
    assert!(rel.exportar().contains("nao_feito"));
}

#[test]
fn relatorio_aprovado_tecnico_exige_recibo() {
    let aceite = Aceite::novo(prova_completa(), Entrega::Recibo("msg-1".into()));
    let atual = vinculo();
    let rel = Relatorio::novo(pre_voo_ok(), escolha_telegram(), Some((&aceite, &atual)));
    assert_eq!(rel.teste(), EstadoTeste::AprovadoTecnico);
    assert_eq!(rel.limite(), None);
}

#[test]
fn relatorio_nao_aprova_prova_incompleta() {
    let v = vinculo();
    let mut p = Prova::nova(identificador(), v.clone(), 1_000);
    p.registrar(evento(Fase::Recebimento, &v, 1_100)).unwrap();
    let aceite = Aceite::novo(p, Entrega::Recibo("msg-1".into()));
    let rel = Relatorio::novo(pre_voo_ok(), escolha_telegram(), Some((&aceite, &v)));
    assert_eq!(rel.teste(), EstadoTeste::Falhou);
    assert!(rel.exportar().contains("\"teste\":\"falhou\""));
}

#[test]
fn relatorio_nao_aprova_entrega_ausente() {
    let aceite = Aceite::novo(prova_completa(), Entrega::Ausente);
    let atual = vinculo();
    let rel = Relatorio::novo(pre_voo_ok(), escolha_telegram(), Some((&aceite, &atual)));
    assert_eq!(rel.teste(), EstadoTeste::Falhou);
}

#[test]
fn relatorio_nao_aprova_aceite_de_outro_canal() {
    let aceite = Aceite::novo(prova_completa(), Entrega::Recibo("msg-1".into()));
    let atual = vinculo();
    let escolha = EscolhaCanal {
        canal: Canal::App,
        configuracao: ConfigCanal::Configurado,
    };
    let rel = Relatorio::novo(pre_voo_ok(), escolha, Some((&aceite, &atual)));
    assert_eq!(rel.teste(), EstadoTeste::Falhou);
}

#[test]
fn relatorio_marca_evidencia_expirada() {
    let aceite = Aceite::novo(prova_completa(), Entrega::Recibo("msg-1".into()));
    let mudou = Vinculo::novo(
        "0.6.0",
        "instalacao-1",
        8,
        "modelo-a",
        "conta-a",
        Canal::Telegram,
        "chat-42",
        &"ab".repeat(32),
    )
    .expect("vinculo valido");
    let rel = Relatorio::novo(pre_voo_ok(), escolha_telegram(), Some((&aceite, &mudou)));
    assert_eq!(rel.teste(), EstadoTeste::Expirado);
    assert_eq!(rel.limite(), None);
}
