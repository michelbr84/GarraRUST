//! Testes do assistente visual (#2086, S03): trilha de etapas, textos em
//! EN/PT-BR/ES/FR e preservacao das escolhas ao navegar.

use super::*;

/// Caminho absoluto valido no SO do teste: as regras de caminho sao do SO e
/// o CI roda tambem no Windows (`/opt/garra` nao e absoluto la).
fn abs(caminho: &str) -> String {
    if cfg!(windows) {
        format!("C:\\{}", caminho.trim_start_matches('/').replace('/', "\\"))
    } else {
        caminho.to_string()
    }
}

fn escolhas() -> Escolhas {
    Escolhas::nova(
        Intencao::Instalar,
        Destino::novo(
            abs("/opt/garra"),
            abs("/home/u/.garra"),
            abs("/home/u/.garra/modelos"),
        )
        .expect("destino de teste valido"),
    )
}

fn setup_instalar() -> Setup {
    Setup::novo(Intencao::Instalar)
}

fn validar(s: &mut Setup, e: Etapa) {
    s.iniciar(e).unwrap();
    if e == Etapa::Preparacao {
        // Preparacao so se valida com o pre-voo coletado.
        let pre_voo =
            crate::instalacao::PreVoo::new(vec![crate::instalacao::verificar_espaco(10, 10)]);
        s.validar_preparacao(&pre_voo).unwrap();
    } else if e == Etapa::TesteConversa {
        // Teste de Conversa so se valida com a evidencia correlacionada.
        let (ev, ctx) = super::tests::conversa_ok();
        s.validar_teste_conversa(&ev, &ctx).unwrap();
    } else {
        s.validar(e).unwrap();
    }
}

#[test]
fn textos_cobrem_os_quatro_idiomas_sem_campo_vazio() {
    for idioma in Idioma::TODOS {
        let t = idioma.textos();
        assert!(!t.app.trim().is_empty(), "{idioma:?}: nome do app vazio");
        for (e, titulo) in Etapa::TODAS.iter().zip(t.passo.iter()) {
            assert!(
                !titulo.trim().is_empty(),
                "{idioma:?}: titulo de {e:?} vazio"
            );
        }
        for rotulo in [t.voltar, t.avancar, t.aplicar, t.resumo, t.concluir] {
            assert!(!rotulo.trim().is_empty(), "{idioma:?}: rotulo vazio");
        }
    }
}

#[test]
fn titulos_nao_sao_a_mesma_string_colada_entre_idiomas() {
    // Um catalogo copiado de outro idioma publicaria portugues para quem
    // escolheu frances. Cada idioma tem de diferir do ingles nos rotulos de
    // interface (nomes proprios como "Garra" nao contam).
    let en = Idioma::En.textos();
    for idioma in [Idioma::PtBr, Idioma::Es, Idioma::Fr] {
        let t = idioma.textos();
        assert_ne!(t.voltar, en.voltar, "{idioma:?}: 'voltar' igual ao ingles");
        assert_ne!(
            t.avancar, en.avancar,
            "{idioma:?}: 'avancar' igual ao ingles"
        );
        assert_ne!(
            t.passo[0], en.passo[0],
            "{idioma:?}: titulo da etapa de idioma igual ao ingles"
        );
    }
}

#[test]
fn os_quatro_idiomas_diferem_entre_si_nos_rotulos() {
    let mut vistos: Vec<(&'static str, Idioma)> = Vec::new();
    for idioma in Idioma::TODOS {
        let r = idioma.textos().avancar;
        if let Some((_, antes)) = vistos.iter().find(|(x, _)| *x == r) {
            panic!("{idioma:?} e {antes:?} usam o mesmo rotulo de avancar: {r}");
        }
        vistos.push((r, idioma));
    }
}

#[test]
fn o_relatorio_de_ui_ficaria_sem_texto_na_etapa_de_canal() {
    // A etapa de canal e opcional: a trilha mostra-la como "nao se aplica"
    // precisa de um rotulo proprio, nao do titulo da etapa.
    for idioma in Idioma::TODOS {
        let t = idioma.textos();
        assert!(!t.nao_se_aplica.trim().is_empty(), "{idioma:?}: sem rotulo");
    }
}

#[test]
fn trilha_inicial_comeca_no_idioma_e_termina_no_teste() {
    let a = Assistente::novo(Idioma::PtBr, escolhas(), setup_instalar());
    assert_eq!(a.atual(), Some(Etapa::Idioma));
    assert_eq!(a.indice(), 0);
    assert_eq!(a.etapas().first(), Some(&Etapa::Idioma));
    assert_eq!(a.etapas().last(), Some(&Etapa::TesteConversa));
}

#[test]
fn avancar_para_o_fim_e_voltar_ao_inicio_respeitam_limites() {
    let mut a = Assistente::novo(Idioma::En, escolhas(), setup_instalar());
    assert_eq!(a.voltar(), None, "nao ha etapa antes do idioma");
    let n = a.etapas().len();
    for _ in 1..n {
        assert!(a.avancar().is_some());
    }
    assert_eq!(a.atual(), Some(Etapa::TesteConversa));
    assert_eq!(a.avancar(), None, "nao ha etapa depois do teste");
}

#[test]
fn novo_posiciona_o_cursor_na_primeira_etapa_pendente() {
    let mut s = setup_instalar();
    validar(&mut s, Etapa::Idioma);
    validar(&mut s, Etapa::Destino);
    let a = Assistente::novo(Idioma::PtBr, escolhas(), s);
    assert_eq!(a.atual(), Some(Etapa::Preparacao));
}

#[test]
fn canal_pulado_some_da_trilha_mas_pode_ser_reaberto() {
    let mut s = setup_instalar();
    validar(&mut s, Etapa::Idioma);
    validar(&mut s, Etapa::Destino);
    validar(&mut s, Etapa::Preparacao);
    validar(&mut s, Etapa::Inteligencia);
    validar(&mut s, Etapa::Identidade);
    s.pular(Etapa::Canal).unwrap();

    let a = Assistente::novo(Idioma::Es, escolhas(), s.clone());
    assert!(
        !a.etapas().contains(&Etapa::Canal),
        "canal deliberadamente pulado nao aparece na trilha"
    );
    assert_eq!(a.atual(), Some(Etapa::TesteConversa));

    // O MESMO setup, com o canal pulado: a trilha completa o devolve a tela.
    let a = Assistente::novo_com_trilha_completa(Idioma::Es, escolhas(), s);
    assert_eq!(a.setup().estado(Etapa::Canal), EstadoEtapa::NaoSelecionado);
    assert!(a.etapas().contains(&Etapa::Canal));
}

#[test]
fn idioma_da_tela_e_das_escolhas_nunca_divergem() {
    // `escolhas()` nasce em PT-BR; o idioma pedido na construcao e o da tela
    // e tem de ser o que as escolhas carregam (e o que a casca vai gravar).
    let mut a = Assistente::novo(Idioma::Fr, escolhas(), setup_instalar());
    assert_eq!(a.idioma(), Idioma::Fr);
    assert_eq!(a.escolhas().idioma, Idioma::Fr);

    a.definir_idioma(Idioma::Es);
    assert_eq!(a.escolhas().idioma, Idioma::Es);

    // Escolhas novas trazem o idioma delas: rotulos e escolhas mudam juntos,
    // em vez de a tela ficar num idioma e o arquivo gravado em outro.
    let mut novas = escolhas();
    novas.idioma = Idioma::En;
    a.atualizar_escolhas(novas);
    assert_eq!(a.escolhas().idioma, Idioma::En);
    assert_eq!(a.idioma(), Idioma::En);
    assert_eq!(a.rotulo(Etapa::Idioma), Idioma::En.textos().passo[0]);

    let a = Assistente::novo_com_trilha_completa(Idioma::Es, escolhas(), setup_instalar());
    assert_eq!(a.escolhas().idioma, Idioma::Es);
}

fn setup_tudo_validado() -> Setup {
    let mut s = setup_instalar();
    for e in Etapa::TODAS {
        validar(&mut s, e);
    }
    s
}

#[test]
fn credencial_do_provedor_removida_reabre_inteligencia_e_teste() {
    let mut com_credencial = escolhas();
    com_credencial.credencial_provedor = true;
    let mut a = Assistente::novo(Idioma::PtBr, com_credencial, setup_tudo_validado());
    assert!(a.resumo().completo());

    let reabertas = a.atualizar_escolhas(escolhas());
    assert!(reabertas.contains(&Etapa::Inteligencia), "{reabertas:?}");
    assert!(reabertas.contains(&Etapa::TesteConversa), "{reabertas:?}");
    assert!(
        !a.resumo().completo(),
        "sem credencial do provedor a tela nao pode oferecer concluir"
    );
}

#[test]
fn credencial_do_canal_removida_reabre_canal_e_teste() {
    let mut com_credencial = escolhas();
    com_credencial.credencial_canal = true;
    let mut a = Assistente::novo(Idioma::PtBr, com_credencial, setup_tudo_validado());

    let reabertas = a.atualizar_escolhas(escolhas());
    assert!(reabertas.contains(&Etapa::Canal), "{reabertas:?}");
    assert!(reabertas.contains(&Etapa::TesteConversa), "{reabertas:?}");
    assert!(!reabertas.contains(&Etapa::Inteligencia), "{reabertas:?}");
}

#[test]
fn navegar_nao_perde_as_escolhas_ja_preenchidas() {
    let mut e = escolhas();
    e.identidade = Identidade::nova("Nina", Some("seja breve")).unwrap();
    // O idioma da tela e o das escolhas (fonte unica); o que este teste
    // observa e a navegacao.
    e.idioma = Idioma::Fr;
    let mut a = Assistente::novo(Idioma::Fr, e.clone(), setup_instalar());
    a.avancar();
    a.avancar();
    a.voltar();
    assert_eq!(
        a.escolhas(),
        &e,
        "voltar/avancar nao pode descartar escolhas"
    );
}

#[test]
fn trocar_de_idioma_troca_os_rotulos_sem_mexer_nas_escolhas() {
    let mut e = escolhas();
    e.identidade = Identidade::nova("Nina", None).unwrap();
    let mut a = Assistente::novo(Idioma::En, e.clone(), setup_instalar());
    a.definir_idioma(Idioma::Es);
    assert_eq!(a.idioma(), Idioma::Es);
    assert_eq!(a.rotulo(Etapa::Idioma), Idioma::Es.textos().passo[0]);
    assert_eq!(a.escolhas().identidade, e.identidade);
}

#[test]
fn rotulo_de_etapa_usa_o_idioma_atual_e_nunca_o_titulo_de_outra() {
    for idioma in Idioma::TODOS {
        let a = Assistente::novo(idioma, escolhas(), setup_instalar());
        for (i, etapa) in Etapa::TODAS.iter().enumerate() {
            assert_eq!(a.rotulo(*etapa), idioma.textos().passo[i]);
        }
    }
}

#[test]
fn resumo_separa_concluidas_de_pendentes_pelo_estado_real() {
    let mut s = setup_instalar();
    validar(&mut s, Etapa::Idioma);
    validar(&mut s, Etapa::Destino);
    let a = Assistente::novo(Idioma::PtBr, escolhas(), s);
    let r = a.resumo();
    assert_eq!(r.concluidas, vec![Etapa::Idioma, Etapa::Destino]);
    assert!(r.pendentes.contains(&Etapa::Preparacao));
    assert!(
        r.pendentes.contains(&Etapa::TesteConversa),
        "teste de conversa pendente tem de aparecer antes de concluir"
    );
    assert_eq!(r.concluidas.len() + r.pendentes.len(), a.etapas().len());
}

#[test]
fn atualizar_escolhas_invalida_dependentes_e_reposiciona_sem_sumir() {
    let mut s = setup_instalar();
    validar(&mut s, Etapa::Idioma);
    validar(&mut s, Etapa::Destino);
    validar(&mut s, Etapa::Preparacao);
    validar(&mut s, Etapa::Inteligencia);
    validar(&mut s, Etapa::Identidade);
    s.pular(Etapa::Canal).unwrap();
    validar(&mut s, Etapa::TesteConversa);
    let mut a = Assistente::novo(Idioma::PtBr, escolhas(), s);
    assert!(a.resumo().pendentes.is_empty());

    let mut novas = escolhas();
    novas.identidade = Identidade::nova("Nina", None).unwrap();
    let reabertas = a.atualizar_escolhas(novas.clone());
    assert!(
        reabertas.contains(&Etapa::Identidade),
        "mudar a identidade reabre a propria etapa"
    );
    assert!(
        reabertas.contains(&Etapa::TesteConversa),
        "mudar o nome derruba a evidencia do teste de conversa"
    );
    assert_eq!(a.escolhas(), &novas);
    assert_eq!(a.atual(), Some(Etapa::Identidade));
}

#[test]
fn atualizar_escolhas_sem_estado_anterior_nao_reabre_nada() {
    // Nada foi validado ainda: mudar uma escolha nao pode inventar etapas
    // "reabertas" nem perder o cursor.
    let mut a = Assistente::novo(Idioma::PtBr, escolhas(), setup_instalar());
    let mut novas = escolhas();
    novas.canal = Canal::Telegram;
    let reabertas = a.atualizar_escolhas(novas);
    assert!(reabertas.is_empty(), "sem evidencia nao ha o que reabrir");
    assert_eq!(a.atual(), Some(Etapa::Idioma));
}

#[test]
fn concluido_so_aparece_quando_o_core_conclui_de_verdade() {
    let a = Assistente::novo(Idioma::PtBr, escolhas(), setup_instalar());
    assert!(!a.concluido());
    let mut s = setup_instalar();
    for e in Etapa::TODAS {
        validar(&mut s, e);
    }
    s.concluir().unwrap();
    let a = Assistente::novo(Idioma::PtBr, escolhas(), s);
    assert!(a.concluido());
    assert!(a.resumo().pendentes.is_empty());
}
