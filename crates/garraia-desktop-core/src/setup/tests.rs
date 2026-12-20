//! Testes unitarios de `setup.rs` (estados, invalidacao, retomada e checkpoint).

use super::*;

/// Pre-voo minimo sem bloqueio obrigatorio, para validar a Preparacao.
fn pre_voo_ok() -> crate::instalacao::PreVoo {
    crate::instalacao::PreVoo::new(vec![crate::instalacao::verificar_espaco(10, 10)])
}

/// Leva uma etapa de nao iniciada a validada. A Preparacao passa pelo caminho
/// do pre-voo e o Teste de Conversa pela evidencia correlacionada — os unicos
/// caminhos que as validam.
fn validar(s: &mut Setup, e: Etapa) {
    s.iniciar(e).unwrap();
    if e == Etapa::Preparacao {
        s.validar_preparacao(&pre_voo_ok()).unwrap();
    } else if e == Etapa::TesteConversa {
        let (ev, ctx) = conversa_ok();
        s.validar_teste_conversa(&ev, &ctx).unwrap();
    } else {
        s.validar(e).unwrap();
    }
}

/// Jornada completa com canal externo validado.
fn pronto() -> Setup {
    let mut s = Setup::novo(Intencao::Instalar);
    for e in Etapa::TODAS {
        validar(&mut s, e);
    }
    s
}

#[test]
fn todas_e_topologica_e_sem_repeticao() {
    for (i, e) in Etapa::TODAS.iter().enumerate() {
        for d in e.dependencias() {
            let pos = Etapa::TODAS.iter().position(|x| x == d).unwrap();
            assert!(pos < i, "{d:?} tem de vir antes de {e:?}");
        }
        assert_eq!(Etapa::TODAS.iter().filter(|x| *x == e).count(), 1);
    }
}

#[test]
fn dependentes_sao_transitivos() {
    assert_eq!(
        Etapa::Destino.dependentes(),
        vec![
            Etapa::Preparacao,
            Etapa::Inteligencia,
            Etapa::Identidade,
            Etapa::Canal,
            Etapa::TesteConversa,
        ]
    );
    assert_eq!(
        Etapa::Inteligencia.dependentes(),
        vec![Etapa::TesteConversa]
    );
    assert!(Etapa::Idioma.dependentes().is_empty());
    assert!(Etapa::TesteConversa.dependentes().is_empty());
}

#[test]
fn novo_comeca_tudo_nao_iniciado_e_incompleto() {
    let s = Setup::novo(Intencao::Atualizar);
    assert_eq!(s.intencao(), Intencao::Atualizar);
    for e in Etapa::TODAS {
        assert_eq!(s.estado(e), EstadoEtapa::NaoIniciado);
    }
    assert_eq!(s.estado_global(), EstadoGlobal::Incompleto);
    assert!(!s.concluido());
}

#[test]
fn etapa_nao_comeca_com_dependencia_pendente() {
    let mut s = Setup::novo(Intencao::Instalar);
    assert_eq!(
        s.iniciar(Etapa::Preparacao),
        Err(ErroTransicao::DependenciasPendentes {
            etapa: Etapa::Preparacao,
            pendentes: vec![Etapa::Destino],
        })
    );
    // Dependencia em curso tambem nao satisfaz.
    s.iniciar(Etapa::Destino).unwrap();
    assert!(s.iniciar(Etapa::Preparacao).is_err());
    s.validar(Etapa::Destino).unwrap();
    s.iniciar(Etapa::Preparacao).unwrap();
    assert_eq!(s.estado(Etapa::Preparacao), EstadoEtapa::EmAndamento);
}

#[test]
fn ciclo_aguardando_acao() {
    let mut s = Setup::novo(Intencao::Instalar);
    validar(&mut s, Etapa::Destino);
    validar(&mut s, Etapa::Preparacao);
    s.iniciar(Etapa::Canal).unwrap();
    s.aguardar_acao(Etapa::Canal).unwrap();
    assert_eq!(s.estado(Etapa::Canal), EstadoEtapa::AguardandoAcao);
    // Nao se espera duas vezes.
    assert!(s.aguardar_acao(Etapa::Canal).is_err());
    s.acao_recebida(Etapa::Canal).unwrap();
    s.aguardar_acao(Etapa::Canal).unwrap();
    // O evento que conclui pode chegar enquanto ainda se espera (QR lido).
    s.validar(Etapa::Canal).unwrap();
    assert_eq!(s.estado(Etapa::Canal), EstadoEtapa::Validado);
}

#[test]
fn falha_e_cancelamento_so_com_operacao_em_curso_e_permitem_recomecar() {
    let mut s = Setup::novo(Intencao::Instalar);
    assert!(s.falhar(Etapa::Destino).is_err());
    assert!(s.cancelar(Etapa::Destino).is_err());
    assert!(s.validar(Etapa::Destino).is_err());

    s.iniciar(Etapa::Destino).unwrap();
    s.falhar(Etapa::Destino).unwrap();
    assert_eq!(s.estado_global(), EstadoGlobal::PrecisaCorrecao);
    s.iniciar(Etapa::Destino).unwrap();
    s.cancelar(Etapa::Destino).unwrap();
    assert_eq!(s.estado(Etapa::Destino), EstadoEtapa::Cancelado);
    // Cancelar nao e falha.
    assert_eq!(s.estado_global(), EstadoGlobal::Incompleto);
    s.iniciar(Etapa::Destino).unwrap();
    s.validar(Etapa::Destino).unwrap();
}

#[test]
fn validada_nao_recomeca_sem_reabrir() {
    let mut s = Setup::novo(Intencao::Instalar);
    validar(&mut s, Etapa::Idioma);
    assert_eq!(
        s.iniciar(Etapa::Idioma),
        Err(ErroTransicao::EstadoInvalido {
            etapa: Etapa::Idioma,
            estado: EstadoEtapa::Validado,
        })
    );
    assert_eq!(s.reabrir(Etapa::Idioma), vec![Etapa::Idioma]);
    s.iniciar(Etapa::Idioma).unwrap();
}

#[test]
fn so_pronto_conclui_e_exige_teste_de_conversa() {
    let mut s = Setup::novo(Intencao::Instalar);
    for e in Etapa::TODAS {
        if e != Etapa::TesteConversa {
            validar(&mut s, e);
        }
    }
    // Provedor e canal validados nao bastam (QR lido / health verde).
    assert_eq!(
        s.concluir(),
        Err(ErroTransicao::NaoPronto {
            estado: EstadoGlobal::Incompleto,
            pendentes: vec![Etapa::TesteConversa],
        })
    );
    assert!(!s.concluido());
    validar(&mut s, Etapa::TesteConversa);
    assert_eq!(s.estado_global(), EstadoGlobal::Pronto);
    s.concluir().unwrap();
    assert!(s.concluido());
}

#[test]
fn falha_bloqueia_conclusao_com_precisa_de_correcao() {
    let mut s = pronto();
    s.reabrir(Etapa::TesteConversa);
    s.iniciar(Etapa::TesteConversa).unwrap();
    s.falhar(Etapa::TesteConversa).unwrap();
    assert_eq!(
        s.concluir(),
        Err(ErroTransicao::NaoPronto {
            estado: EstadoGlobal::PrecisaCorrecao,
            pendentes: vec![Etapa::TesteConversa],
        })
    );
}

#[test]
fn canal_externo_pode_ser_pulado_e_o_resto_nao() {
    let mut s = Setup::novo(Intencao::Instalar);
    for e in Etapa::TODAS {
        if e != Etapa::Canal {
            assert_eq!(s.pular(e), Err(ErroTransicao::NaoOpcional(e)));
        }
    }
    s.pular(Etapa::Canal).unwrap();
    assert_eq!(s.estado(Etapa::Canal), EstadoEtapa::NaoSelecionado);
    for e in Etapa::TODAS {
        if e != Etapa::Canal {
            validar(&mut s, e);
        }
    }
    // Chat do app sozinho: pronto.
    assert_eq!(s.estado_global(), EstadoGlobal::Pronto);
    s.concluir().unwrap();
}

#[test]
fn pular_com_operacao_em_curso_e_recusado() {
    let mut s = Setup::novo(Intencao::Instalar);
    validar(&mut s, Etapa::Destino);
    validar(&mut s, Etapa::Preparacao);
    s.iniciar(Etapa::Canal).unwrap();
    s.aguardar_acao(Etapa::Canal).unwrap();
    assert!(s.pular(Etapa::Canal).is_err());
    s.cancelar(Etapa::Canal).unwrap();
    s.pular(Etapa::Canal).unwrap();
}

#[test]
fn pular_canal_validado_derruba_o_teste() {
    let mut s = pronto();
    s.concluir().unwrap();
    s.pular(Etapa::Canal).unwrap();
    assert_eq!(s.estado(Etapa::TesteConversa), EstadoEtapa::NaoIniciado);
    assert!(!s.concluido());
}

#[test]
fn escolher_canal_depois_de_pular_derruba_o_teste() {
    let mut s = Setup::novo(Intencao::Instalar);
    s.pular(Etapa::Canal).unwrap();
    for e in Etapa::TODAS {
        if e != Etapa::Canal {
            validar(&mut s, e);
        }
    }
    s.concluir().unwrap();
    s.iniciar(Etapa::Canal).unwrap();
    assert_eq!(s.estado(Etapa::TesteConversa), EstadoEtapa::NaoIniciado);
    assert!(!s.concluido());
}

#[test]
fn mudanca_invalida_so_a_evidencia_dependente() {
    let casos: [(Mudanca, &[Etapa]); 7] = [
        (
            Mudanca::Diretorio,
            &[
                Etapa::Destino,
                Etapa::Preparacao,
                Etapa::Inteligencia,
                Etapa::Identidade,
                Etapa::Canal,
                Etapa::TesteConversa,
            ],
        ),
        (
            Mudanca::Provedor,
            &[Etapa::Inteligencia, Etapa::TesteConversa],
        ),
        (
            Mudanca::Modelo,
            &[Etapa::Inteligencia, Etapa::TesteConversa],
        ),
        (
            Mudanca::CredencialDoProvedor,
            &[Etapa::Inteligencia, Etapa::TesteConversa],
        ),
        (
            Mudanca::Identidade,
            &[Etapa::Identidade, Etapa::TesteConversa],
        ),
        (Mudanca::Canal, &[Etapa::Canal, Etapa::TesteConversa]),
        (
            Mudanca::CredencialDoCanal,
            &[Etapa::Canal, Etapa::TesteConversa],
        ),
    ];
    for (mudanca, esperadas) in casos {
        let mut s = pronto();
        s.concluir().unwrap();
        let reabertas = s.invalidar(mudanca);
        assert_eq!(reabertas, esperadas, "{mudanca:?}");
        assert!(!s.concluido(), "{mudanca:?} tem de derrubar o concluido");
        for e in Etapa::TODAS {
            let esperado = if esperadas.contains(&e) {
                EstadoEtapa::NaoIniciado
            } else {
                EstadoEtapa::Validado
            };
            assert_eq!(s.estado(e), esperado, "{mudanca:?} / {e:?}");
        }
    }
}

#[test]
fn mudanca_a_montante_preserva_canal_pulado() {
    let mut s = Setup::novo(Intencao::Instalar);
    s.pular(Etapa::Canal).unwrap();
    for e in Etapa::TODAS {
        if e != Etapa::Canal {
            validar(&mut s, e);
        }
    }
    s.invalidar(Mudanca::Diretorio);
    assert_eq!(s.estado(Etapa::Canal), EstadoEtapa::NaoSelecionado);
    assert_eq!(s.estado(Etapa::Preparacao), EstadoEtapa::NaoIniciado);
}

#[test]
fn reabrir_derruba_operacao_dependente_em_curso() {
    let mut s = Setup::novo(Intencao::Instalar);
    validar(&mut s, Etapa::Destino);
    validar(&mut s, Etapa::Preparacao);
    s.iniciar(Etapa::Inteligencia).unwrap();
    s.aguardar_acao(Etapa::Inteligencia).unwrap();
    let reabertas = s.invalidar(Mudanca::Diretorio);
    assert!(reabertas.contains(&Etapa::Inteligencia));
    assert_eq!(s.estado(Etapa::Inteligencia), EstadoEtapa::NaoIniciado);
}

#[test]
fn checkpoint_roundtrip_preserva_estado() {
    let mut s = pronto();
    s.concluir().unwrap();
    let cp = s.checkpoint();
    assert_eq!(cp.versao, VERSAO_CHECKPOINT);
    let json = serde_json::to_string(&cp).unwrap();
    let volta: CheckpointSetup = serde_json::from_str(&json).unwrap();
    assert_eq!(Setup::retomar(volta).unwrap(), s);
}

#[test]
fn checkpoint_so_tem_campos_conhecidos_e_recusa_extra() {
    let json = serde_json::to_value(pronto().checkpoint()).unwrap();
    let mut chaves: Vec<_> = json.as_object().unwrap().keys().cloned().collect();
    chaves.sort();
    assert_eq!(
        chaves,
        [
            "concluido",
            "etapas",
            "id_boot",
            "intencao",
            "modo_inicio",
            "versao",
            "versao_programa"
        ]
    );

    let mut com_segredo = json.clone();
    com_segredo["api_key"] = serde_json::json!("sk-nao-pode");
    assert!(serde_json::from_value::<CheckpointSetup>(com_segredo).is_err());

    // Estado desconhecido tambem e recusado.
    let mut estado_novo = json;
    estado_novo["etapas"]["canal"] = serde_json::json!("talvez");
    assert!(serde_json::from_value::<CheckpointSetup>(estado_novo).is_err());
}

#[test]
fn retomar_recusa_outra_versao() {
    let mut cp = pronto().checkpoint();
    cp.versao = VERSAO_CHECKPOINT + 1;
    assert!(matches!(
        Setup::retomar(cp),
        Err(ErroCheckpoint::VersaoIncompativel { .. })
    ));
}

#[test]
fn retomar_depois_de_crash_em_cada_ponto_da_jornada() {
    // Para cada etapa, um crash com ela em andamento ou esperando acao:
    // a retomada a devolve a nao iniciada e preserva o que ja foi feito.
    for (i, etapa) in Etapa::TODAS.iter().copied().enumerate() {
        for aguardando in [false, true] {
            let mut s = Setup::novo(Intencao::Instalar);
            for anterior in &Etapa::TODAS[..i] {
                validar(&mut s, *anterior);
            }
            s.iniciar(etapa).unwrap();
            if aguardando {
                s.aguardar_acao(etapa).unwrap();
            }
            let r = Setup::retomar(s.checkpoint()).unwrap();
            assert_eq!(r.estado(etapa), EstadoEtapa::NaoIniciado, "{etapa:?}");
            for anterior in &Etapa::TODAS[..i] {
                assert_eq!(r.estado(*anterior), EstadoEtapa::Validado);
            }
            assert!(!r.concluido());
            // E da para seguir de onde parou.
            let mut r = r;
            r.iniciar(etapa).unwrap();
        }
    }
}

#[test]
fn retomar_nao_confia_em_checkpoint_inconsistente() {
    let mut cp = Setup::novo(Intencao::Reparar).checkpoint();
    // Editado a mao: teste validado e concluido, sem nada antes.
    cp.etapas
        .insert(Etapa::TesteConversa, EstadoEtapa::Validado);
    cp.etapas
        .insert(Etapa::Identidade, EstadoEtapa::NaoSelecionado);
    cp.etapas.remove(&Etapa::Idioma);
    cp.concluido = true;
    let r = Setup::retomar(cp).unwrap();
    assert_eq!(r.estado(Etapa::TesteConversa), EstadoEtapa::NaoIniciado);
    assert_eq!(r.estado(Etapa::Identidade), EstadoEtapa::NaoIniciado);
    assert_eq!(r.estado(Etapa::Idioma), EstadoEtapa::NaoIniciado);
    assert!(!r.concluido());
    assert_eq!(r.intencao(), Intencao::Reparar);
}

#[test]
fn retomar_mantem_canal_pulado_mesmo_com_dependencia_reaberta() {
    let mut cp = Setup::novo(Intencao::Instalar).checkpoint();
    cp.etapas.insert(Etapa::Canal, EstadoEtapa::NaoSelecionado);
    let r = Setup::retomar(cp).unwrap();
    assert_eq!(r.estado(Etapa::Canal), EstadoEtapa::NaoSelecionado);
}

#[test]
fn gravar_e_ler_checkpoint_no_disco() {
    let dir = tempfile::tempdir().unwrap();
    assert!(ler_checkpoint(dir.path()).unwrap().is_none());

    let mut s = Setup::novo(Intencao::Instalar);
    validar(&mut s, Etapa::Idioma);
    gravar_checkpoint(dir.path(), &s.checkpoint()).unwrap();
    let lido = ler_checkpoint(dir.path()).unwrap().unwrap();
    assert_eq!(Setup::retomar(lido).unwrap(), s);

    // Sobrescreve; nenhum temporario fica para tras.
    validar(&mut s, Etapa::Destino);
    gravar_checkpoint(dir.path(), &s.checkpoint()).unwrap();
    let lido = ler_checkpoint(dir.path()).unwrap().unwrap();
    assert_eq!(lido.etapas[&Etapa::Destino], EstadoEtapa::Validado);
    let nomes: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(nomes, [ARQUIVO_CHECKPOINT]);
}

#[test]
fn ler_checkpoint_corrompido_ou_de_outra_versao_e_erro() {
    let dir = tempfile::tempdir().unwrap();
    let arq = arquivo_checkpoint(dir.path());
    std::fs::write(&arq, b"{\"versao\":1,").unwrap();
    assert!(matches!(
        ler_checkpoint(dir.path()),
        Err(ErroCheckpoint::Formato(_))
    ));

    let mut cp = Setup::novo(Intencao::Instalar).checkpoint();
    cp.versao = 99;
    std::fs::write(&arq, serde_json::to_vec(&cp).unwrap()).unwrap();
    assert!(matches!(
        ler_checkpoint(dir.path()),
        Err(ErroCheckpoint::VersaoIncompativel { encontrada: 99 })
    ));
}

#[test]
fn falha_na_gravacao_preserva_checkpoint_anterior() {
    let dir = tempfile::tempdir().unwrap();
    let s = Setup::novo(Intencao::Instalar);
    gravar_checkpoint(dir.path(), &s.checkpoint()).unwrap();
    // Diretorio inexistente: a gravacao falha sem tocar no checkpoint
    // que ja existe em outro lugar, e sem deixar lixo.
    let ausente = dir.path().join("nao-existe");
    assert!(matches!(
        gravar_checkpoint(&ausente, &s.checkpoint()),
        Err(ErroCheckpoint::Io(_))
    ));
    assert!(ler_checkpoint(dir.path()).unwrap().is_some());
}

#[test]
fn pular_de_novo_nao_derruba_o_concluido() {
    let mut s = Setup::novo(Intencao::Instalar);
    s.pular(Etapa::Canal).unwrap();
    for e in Etapa::TODAS {
        if e != Etapa::Canal {
            validar(&mut s, e);
        }
    }
    s.concluir().unwrap();
    s.pular(Etapa::Canal).unwrap();
    assert!(s.concluido());
    assert_eq!(s.estado(Etapa::TesteConversa), EstadoEtapa::Validado);
}

#[test]
fn retomar_reabre_falha_ou_cancelamento_sem_dependencia() {
    for lido in [EstadoEtapa::Falhou, EstadoEtapa::Cancelado] {
        let mut cp = Setup::novo(Intencao::Instalar).checkpoint();
        cp.etapas.insert(Etapa::Preparacao, lido);
        let mut r = Setup::retomar(cp).unwrap();
        assert_eq!(r.estado(Etapa::Preparacao), EstadoEtapa::NaoIniciado);
        assert_eq!(r.estado_global(), EstadoGlobal::Incompleto);
        validar(&mut r, Etapa::Destino);
        r.iniciar(Etapa::Preparacao).unwrap();
    }
}

#[test]
fn temporario_orfao_nao_trava_a_gravacao() {
    let dir = tempfile::tempdir().unwrap();
    // Orfaos de um processo morto com o mesmo pid ocupam os proximos
    // nomes que esta gravacao tentaria; ela tem de pular para o seguinte.
    let nanos = 42;
    let base = SEQUENCIA_TMP.load(Ordering::Relaxed);
    let orfaos: Vec<_> = (base..base + 4)
        .map(|seq| nome_tmp(dir.path(), ARQUIVO_CHECKPOINT, nanos, seq))
        .collect();
    for o in &orfaos {
        std::fs::write(o, b"lixo").unwrap();
    }
    let s = Setup::novo(Intencao::Instalar);
    gravar_checkpoint_com(dir.path(), &s.checkpoint(), nanos).unwrap();
    assert!(ler_checkpoint(dir.path()).unwrap().is_some());
    // Os orfaos alheios nao sao apagados: nao fomos nos que os criamos.
    for o in &orfaos {
        assert!(o.exists());
    }
}

#[test]
fn arquivo_checkpoint_junta_o_nome() {
    assert_eq!(
        arquivo_checkpoint(Path::new("cfg")),
        Path::new("cfg").join(ARQUIVO_CHECKPOINT)
    );
}

// --- Reconciliacao com o que existe no disco e no processo (#2084 item 3) ---

/// Jornada validada ate `ultima`, com a versao `0.6.0` registrada.
fn ate(ultima: Etapa) -> Setup {
    let mut s = Setup::novo(Intencao::Instalar);
    s.registrar_versao("0.6.0");
    for e in Etapa::TODAS {
        validar(&mut s, e);
        if e == ultima {
            break;
        }
    }
    s
}

/// Observacao que confirma tudo o que o checkpoint da instalacao registra.
fn obs_igual() -> Observacao {
    Observacao {
        versao_programa: Some("0.6.0".to_string()),
        destino_presente: true,
        config_presente: true,
        gateway_rodando: false,
        credencial_provedor: None,
        cofre_ilegivel: false,
        id_boot: None,
        modo_inicio: None,
    }
}

#[test]
fn reconciliar_sem_divergencia_nao_mexe_nem_derruba_o_aceite() {
    let mut s = pronto();
    s.registrar_versao("0.6.0");
    s.concluir().unwrap();
    let antes = s.clone();
    assert!(s.reconciliar(&obs_igual()).is_empty());
    assert_eq!(s, antes);
    assert!(s.concluido());
}

#[test]
fn reconciliar_versao_diferente_reabre_preparacao_e_dependentes() {
    let mut s = ate(Etapa::Identidade);
    let mut obs = obs_igual();
    obs.versao_programa = Some("0.6.1".to_string());
    let d = s.reconciliar(&obs);
    assert_eq!(
        d,
        vec![Divergencia::VersaoDiferente {
            registrada: Some("0.6.0".to_string()),
            encontrada: Some("0.6.1".to_string()),
        }]
    );
    // Destino, Idioma e Identidade continuam validos (identidade e nome/prompt
    // persistidos, independentes da versao); da Preparacao para baixo, nao.
    assert_eq!(s.estado(Etapa::Idioma), EstadoEtapa::Validado);
    assert_eq!(s.estado(Etapa::Destino), EstadoEtapa::Validado);
    assert_eq!(s.estado(Etapa::Identidade), EstadoEtapa::Validado);
    for e in [
        Etapa::Preparacao,
        Etapa::Inteligencia,
        Etapa::Canal,
        Etapa::TesteConversa,
    ] {
        assert_eq!(s.estado(e), EstadoEtapa::NaoIniciado, "{e:?}");
    }
    assert!(!s.concluido());
}

#[test]
fn reconciliar_programa_nao_encontrado_reabre_preparacao() {
    let mut s = ate(Etapa::TesteConversa);
    // Concluido antes; a versao sumiu do destino porque o programa foi
    // removido por fora. O desfecho nao e "instalado".
    s.concluir().unwrap();
    let mut obs = obs_igual();
    obs.versao_programa = None;
    let d = s.reconciliar(&obs);
    assert!(matches!(
        d.as_slice(),
        [Divergencia::VersaoDiferente {
            registrada: Some(_),
            encontrada: None
        }]
    ));
    assert_eq!(s.estado(Etapa::Preparacao), EstadoEtapa::NaoIniciado);
    assert!(!s.concluido());
    assert_eq!(s.estado_global(), EstadoGlobal::Incompleto);
}

#[test]
fn reconciliar_versao_nao_registrada_nao_inventa_divergencia() {
    // Jornada que ainda nao registrou versao (nada de Preparacao validado):
    // qualquer versao observada e aceita sem reabrir nada.
    let mut s = Setup::novo(Intencao::Instalar);
    let mut obs = obs_igual();
    obs.versao_programa = Some("9.9.9".to_string());
    assert!(s.reconciliar(&obs).is_empty());
    assert_eq!(s.estado_global(), EstadoGlobal::Incompleto);
}

#[test]
fn reconciliar_destino_ausente_reabre_a_jornada_inteira() {
    let mut s = ate(Etapa::TesteConversa);
    let mut obs = obs_igual();
    obs.destino_presente = false;
    let d = s.reconciliar(&obs);
    assert_eq!(d, vec![Divergencia::DestinoAusente]);
    // O idioma da interface nao depende do destino; o resto, sim.
    assert_eq!(s.estado(Etapa::Idioma), EstadoEtapa::Validado);
    for e in Etapa::TODAS.iter().filter(|e| **e != Etapa::Idioma) {
        assert_eq!(s.estado(*e), EstadoEtapa::NaoIniciado, "{e:?}");
    }
}

#[test]
fn reconciliar_destino_ausente_em_instalacao_nova_nao_e_divergencia() {
    let mut s = Setup::novo(Intencao::Instalar);
    let mut obs = obs_igual();
    obs.destino_presente = false;
    obs.config_presente = false;
    obs.versao_programa = None;
    assert!(s.reconciliar(&obs).is_empty());
    assert_eq!(s.estado_global(), EstadoGlobal::Incompleto);
}

#[test]
fn reconciliar_config_ausente_so_reabre_com_evidencia_de_destino() {
    let mut s = ate(Etapa::Preparacao);
    let mut obs = obs_igual();
    obs.config_presente = false;
    let d = s.reconciliar(&obs);
    assert_eq!(d, vec![Divergencia::ConfigAusente]);
    assert_eq!(s.estado(Etapa::Destino), EstadoEtapa::NaoIniciado);
    assert_eq!(s.estado(Etapa::Preparacao), EstadoEtapa::NaoIniciado);
}

#[test]
fn reconciliar_processo_em_execucao_relata_sem_reabrir() {
    let mut s = ate(Etapa::Inteligencia);
    let antes = s.clone();
    let mut obs = obs_igual();
    obs.gateway_rodando = true;
    assert_eq!(s.reconciliar(&obs), vec![Divergencia::ProcessoEmExecucao]);
    // O processo vivo nao e evidencia falsa: e a casca que nao pode subir
    // outro supervisor. Nenhuma etapa muda.
    assert_eq!(s, antes);
}

#[test]
fn reconciliar_relata_na_ordem_versao_destino_config_processo() {
    let mut s = ate(Etapa::Inteligencia);
    let obs = Observacao {
        versao_programa: Some("9.0.0".to_string()),
        destino_presente: false,
        config_presente: false,
        gateway_rodando: true,
        credencial_provedor: None,
        cofre_ilegivel: false,
        id_boot: None,
        modo_inicio: None,
    };
    let d = s.reconciliar(&obs);
    // Destino ausente ja cobre config ausente: nao repetir a mesma causa.
    assert_eq!(
        d,
        vec![
            Divergencia::VersaoDiferente {
                registrada: Some("0.6.0".to_string()),
                encontrada: Some("9.0.0".to_string()),
            },
            Divergencia::DestinoAusente,
            Divergencia::ProcessoEmExecucao,
        ]
    );
}

// --- Reinicio: checkpoint x estado real da credencial no cofre (#2087) ---

/// Jornada concluida da versao `0.6.0`, como fica no checkpoint antes do
/// reinicio.
fn concluida() -> Setup {
    let mut s = ate(Etapa::TesteConversa);
    s.concluir().unwrap();
    s
}

#[test]
fn reconciliar_credencial_configurada_preserva_inteligencia_e_o_aceite() {
    // Reinicio com o cofre intacto: a autenticacao sobrevive, nada reabre e o
    // aceite do checkpoint continua valendo — e o criterio de "reinicio
    // preserva autenticacao e conversa".
    let mut s = concluida();
    let antes = s.clone();
    let mut obs = obs_igual();
    obs.credencial_provedor = Some(EstadoCredencial::Configurado);
    assert!(s.reconciliar(&obs).is_empty());
    assert_eq!(s, antes);
    assert_eq!(s.estado_global(), EstadoGlobal::Pronto);
    assert!(s.concluido());
}

#[test]
fn reconciliar_credencial_perdida_reabre_inteligencia_e_o_teste_de_conversa() {
    // O checkpoint afirma Inteligencia validada, mas o cofre nao tem mais a
    // credencial (outro usuario do SO, cofre recriado). Sem isso a tela diria
    // "pronto" e a conversa falharia na hora.
    for estado in [EstadoCredencial::NaoConfigurado, EstadoCredencial::Ausente] {
        let mut s = concluida();
        let mut obs = obs_igual();
        obs.credencial_provedor = Some(estado);
        let d = s.reconciliar(&obs);
        assert_eq!(
            d,
            vec![Divergencia::CredencialPerdida { estado }],
            "{estado}"
        );
        assert_eq!(s.estado(Etapa::Inteligencia), EstadoEtapa::NaoIniciado);
        assert_eq!(s.estado(Etapa::TesteConversa), EstadoEtapa::NaoIniciado);
        // O que nao depende da credencial continua valido.
        assert_eq!(s.estado(Etapa::Preparacao), EstadoEtapa::Validado);
        assert_eq!(s.estado(Etapa::Identidade), EstadoEtapa::Validado);
        assert!(!s.concluido());
        assert_eq!(s.estado_global(), EstadoGlobal::Incompleto);
    }
}

#[test]
fn reconciliar_credencial_expirada_reabre_inteligencia_para_reautenticar() {
    let mut s = concluida();
    let mut obs = obs_igual();
    obs.credencial_provedor = Some(EstadoCredencial::Expirado);
    let d = s.reconciliar(&obs);
    assert_eq!(
        d,
        vec![Divergencia::CredencialPerdida {
            estado: EstadoCredencial::Expirado
        }]
    );
    assert_eq!(s.estado(Etapa::Inteligencia), EstadoEtapa::NaoIniciado);
    assert!(!s.concluido());
}

#[test]
fn reconciliar_cofre_bloqueado_relata_sem_reabrir_a_evidencia() {
    // Cofre trancado nao prova perda: o valor continua la e o desbloqueio
    // guiado resolve. Reabrir a etapa faria o usuario recadastrar a chave sem
    // necessidade.
    let mut s = concluida();
    let antes = s.clone();
    let mut obs = obs_igual();
    obs.credencial_provedor = Some(EstadoCredencial::Bloqueado);
    assert_eq!(s.reconciliar(&obs), vec![Divergencia::CredencialBloqueada]);
    assert_eq!(s, antes);
    assert!(s.concluido());
}

#[test]
fn reconciliar_cofre_ilegivel_relata_sem_reabrir_a_evidencia() {
    // Cofre que recusou a leitura (indisponivel ou sem permissao) nao prova
    // perda: o valor pode estar la, fora do alcance deste processo. Sem essa
    // distincao o preparo cairia no silencio de "nao observado" e o
    // checkpoint diria "pronto" sem que a conversa fosse possivel.
    let mut s = concluida();
    let antes = s.clone();
    let mut obs = obs_igual();
    obs.credencial_provedor = None;
    obs.cofre_ilegivel = true;
    assert_eq!(s.reconciliar(&obs), vec![Divergencia::CofreIlegivel]);
    assert_eq!(s, antes);
    assert!(s.concluido());
}

#[test]
fn reconciliar_cofre_ilegivel_sem_evidencia_a_perder_nao_relata() {
    // Instalacao nova (Inteligencia nao iniciada) nao tem credencial a
    // conferir: cofre ilegivel ali e esperado e nao vira aviso.
    let mut s = Setup::novo(Intencao::Instalar);
    let mut obs = obs_igual();
    obs.cofre_ilegivel = true;
    assert!(s.reconciliar(&obs).is_empty());
}

#[test]
fn reconciliar_sem_credencial_observada_nao_inventa_divergencia() {
    // Ausencia de observacao nao e evidencia de perda: a casca pode nao ter
    // consultado o cofre nesta execucao.
    let mut s = concluida();
    assert!(s.reconciliar(&obs_igual()).is_empty());
    assert_eq!(s.estado(Etapa::Inteligencia), EstadoEtapa::Validado);
}

#[test]
fn alvo_da_credencial_do_provedor_so_para_online_por_chave() {
    use crate::instalacao::provedor_online::{Metodo, Provedor};
    // Online por chave: alvo `provedor_api` com o mesmo nome do config.yml.
    for (provedor, nome) in [
        (Provedor::OpenRouter, "openrouter"),
        (Provedor::OpenAi, "openai"),
        (Provedor::Claude, "claude"),
    ] {
        let backend = Backend::Online {
            provedor,
            autenticacao: Metodo::ChaveApi,
            modelo: "m".to_string(),
        };
        let alvo = alvo_da_credencial_do_provedor(&backend).expect("online por chave tem alvo");
        assert_eq!(alvo.chave(), format!("provedor_api::{nome}"));
    }
    // Navegador oficial, Cloud e local nao guardam chave nesse alvo.
    let navegador = Backend::Online {
        provedor: Provedor::ChatGpt,
        autenticacao: Metodo::NavegadorOficial,
        modelo: "m".to_string(),
    };
    assert!(alvo_da_credencial_do_provedor(&navegador).is_none());
    assert!(alvo_da_credencial_do_provedor(&Backend::GarraCloud).is_none());
    assert!(
        alvo_da_credencial_do_provedor(&Backend::Local {
            modelo: "m".to_string()
        })
        .is_none()
    );
}

#[test]
fn reconciliar_credencial_nao_divergencia_sem_evidencia_de_inteligencia() {
    let mut s = Setup::novo(Intencao::Instalar);
    let mut obs = obs_igual();
    obs.credencial_provedor = Some(EstadoCredencial::NaoConfigurado);
    assert!(s.reconciliar(&obs).is_empty());
}

#[test]
fn registrar_versao_nova_reabre_preparacao_uma_vez() {
    let mut s = ate(Etapa::TesteConversa);
    assert_eq!(
        s.registrar_versao("0.6.1"),
        vec![
            Etapa::Preparacao,
            Etapa::Inteligencia,
            Etapa::Canal,
            Etapa::TesteConversa,
        ]
    );
    // Identidade e nome/prompt persistidos: a troca de versao nao a reabre.
    assert_eq!(s.estado(Etapa::Identidade), EstadoEtapa::Validado);
    assert_eq!(s.estado(Etapa::Destino), EstadoEtapa::Validado);
    // Repetir a mesma versao nao reabre nada.
    validar(&mut s, Etapa::Preparacao);
    assert!(s.registrar_versao("0.6.1").is_empty());
    assert_eq!(s.estado(Etapa::Preparacao), EstadoEtapa::Validado);
}

#[test]
fn versao_registrada_sobrevive_ao_checkpoint() {
    let s = ate(Etapa::Preparacao);
    assert_eq!(s.checkpoint().versao_programa.as_deref(), Some("0.6.0"));
    let volta = Setup::retomar(s.checkpoint()).unwrap();
    assert_eq!(volta, s);
    // E a reconciliacao depois da retomada ainda ve a versao registrada.
    let mut volta = volta;
    let mut obs = obs_igual();
    obs.versao_programa = Some("0.6.2".to_string());
    assert_eq!(
        volta.reconciliar(&obs),
        vec![Divergencia::VersaoDiferente {
            registrada: Some("0.6.0".to_string()),
            encontrada: Some("0.6.2".to_string()),
        }]
    );
}

// ---------------------------------------------------------------------------
// Heranca da atualizacao (#2085, S02): atualizar nao repete o onboarding
// ---------------------------------------------------------------------------

/// Escolhas de uma instalacao ja configurada e o que existe no disco.
fn escolhas_de_instalacao(intencao: Intencao) -> Escolhas {
    let destino = Destino::novo(
        caminho_absoluto("/opt/garra"),
        caminho_absoluto("/home/ana/.config/garra"),
        caminho_absoluto("/home/ana/.local/share/garra/modelos"),
    )
    .expect("destino de teste valido no SO corrente");
    Escolhas::nova(intencao, destino)
}

/// Caminho absoluto valido no SO do teste: as regras de caminho sao do SO e a
/// suite roda tambem no Windows, onde `/opt/garra` nao e absoluto (falta o
/// volume). Sem isso a fixture de heranca reprovava so no Windows.
fn caminho_absoluto(caminho: &str) -> String {
    if cfg!(windows) {
        format!("C:\\{}", caminho.trim_start_matches('/').replace('/', "\\"))
    } else {
        caminho.to_string()
    }
}

#[test]
fn fixture_de_instalacao_usa_caminhos_absolutos_no_so_corrente() {
    // Guarda contra regressao: literal POSIX volta a quebrar a suite no
    // Windows com CaminhoRelativo { campo: Programa }.
    let e = escolhas_de_instalacao(Intencao::Atualizar);
    assert!(e.destino.programa.is_absolute(), "{:?}", e.destino.programa);
    assert!(e.destino.dados.is_absolute(), "{:?}", e.destino.dados);
    assert!(e.destino.modelos.is_absolute(), "{:?}", e.destino.modelos);
}

fn obs_instalada() -> Observacao {
    Observacao {
        versao_programa: Some("0.5.4".to_string()),
        destino_presente: true,
        config_presente: true,
        gateway_rodando: false,
        credencial_provedor: None,
        cofre_ilegivel: false,
        id_boot: None,
        modo_inicio: None,
    }
}

#[test]
fn atualizar_herda_so_o_que_o_disco_e_o_arquivo_provam() {
    let mut s = Setup::novo(Intencao::Atualizar);
    let herdadas = s
        .herdar_atualizacao(
            &escolhas_de_instalacao(Intencao::Atualizar),
            &obs_instalada(),
        )
        .expect("instalacao existente herda");

    // Idioma, destino e identidade sao declaracoes persistidas; preparacao
    // (versao nova), inteligencia, canal e conversa continuam exigindo prova.
    assert_eq!(
        herdadas,
        vec![Etapa::Idioma, Etapa::Destino, Etapa::Identidade]
    );
    assert_eq!(s.estado(Etapa::Idioma), EstadoEtapa::Validado);
    assert_eq!(s.estado(Etapa::Destino), EstadoEtapa::Validado);
    assert_eq!(s.estado(Etapa::Identidade), EstadoEtapa::Validado);
    for pendente in [
        Etapa::Preparacao,
        Etapa::Inteligencia,
        Etapa::Canal,
        Etapa::TesteConversa,
    ] {
        assert_eq!(
            s.estado(pendente),
            EstadoEtapa::NaoIniciado,
            "{pendente:?} nao pode ser herdada"
        );
    }
    assert!(!s.concluido());
    assert_eq!(s.estado_global(), EstadoGlobal::Incompleto);
}

#[test]
fn herdar_libera_a_preparacao_mas_nao_conclui_a_jornada() {
    let mut s = Setup::novo(Intencao::Atualizar);
    s.herdar_atualizacao(
        &escolhas_de_instalacao(Intencao::Atualizar),
        &obs_instalada(),
    )
    .unwrap();

    // As dependencias do destino ja estao satisfeitas: a preparacao pode
    // comecar sem refazer idioma/destino/identidade.
    s.iniciar(Etapa::Preparacao).expect("destino herdado");
    // Mas o aceite final continua exigindo as etapas nao provadas.
    assert_eq!(
        s.pendentes_para_concluir(),
        vec![
            Etapa::Preparacao,
            Etapa::Inteligencia,
            Etapa::Canal,
            Etapa::TesteConversa
        ]
    );
    assert!(s.concluir().is_err());
}

#[test]
fn instalar_do_zero_nao_herda_nada() {
    let mut s = Setup::novo(Intencao::Instalar);
    let erro = s
        .herdar_atualizacao(
            &escolhas_de_instalacao(Intencao::Instalar),
            &obs_instalada(),
        )
        .expect_err("instalacao nova nao herda");
    assert_eq!(
        erro,
        ErroHeranca::NaoEhAtualizacao {
            intencao: Intencao::Instalar
        }
    );
    for e in Etapa::TODAS {
        assert_eq!(s.estado(e), EstadoEtapa::NaoIniciado);
    }
}

#[test]
fn sem_destino_no_disco_nao_ha_o_que_herdar() {
    let mut s = Setup::novo(Intencao::Atualizar);
    let mut obs = obs_instalada();
    obs.destino_presente = false;
    assert_eq!(
        s.herdar_atualizacao(&escolhas_de_instalacao(Intencao::Atualizar), &obs)
            .expect_err("sem raiz nao herda"),
        ErroHeranca::SemInstalacao
    );
    for e in Etapa::TODAS {
        assert_eq!(s.estado(e), EstadoEtapa::NaoIniciado);
    }
}

#[test]
fn sem_configuracao_efetiva_nao_ha_o_que_herdar() {
    let mut s = Setup::novo(Intencao::Atualizar);
    let mut obs = obs_instalada();
    obs.config_presente = false;
    assert_eq!(
        s.herdar_atualizacao(&escolhas_de_instalacao(Intencao::Atualizar), &obs)
            .expect_err("sem config nao herda"),
        ErroHeranca::SemInstalacao
    );
}

#[test]
fn escolhas_de_outra_intencao_sao_recusadas() {
    let mut s = Setup::novo(Intencao::Atualizar);
    let erro = s
        .herdar_atualizacao(
            &escolhas_de_instalacao(Intencao::Instalar),
            &obs_instalada(),
        )
        .expect_err("intencao divergente");
    assert_eq!(
        erro,
        ErroHeranca::EscolhasDeOutraIntencao {
            escolhas: Intencao::Instalar,
            setup: Intencao::Atualizar,
        }
    );
    for e in Etapa::TODAS {
        assert_eq!(s.estado(e), EstadoEtapa::NaoIniciado);
    }
}

#[test]
fn escolhas_invalidas_nao_herdam_nada() {
    let mut s = Setup::novo(Intencao::Atualizar);
    let mut escolhas = escolhas_de_instalacao(Intencao::Atualizar);
    escolhas.destino.modelos = escolhas.destino.programa.clone();
    let erro = s
        .herdar_atualizacao(&escolhas, &obs_instalada())
        .expect_err("destino invalido");
    assert!(matches!(erro, ErroHeranca::EscolhasInvalidas(_)));
    for e in Etapa::TODAS {
        assert_eq!(s.estado(e), EstadoEtapa::NaoIniciado);
    }
}

#[test]
fn herdar_de_novo_nao_devolve_etapa_ja_herdada() {
    let mut s = Setup::novo(Intencao::Atualizar);
    let escolhas = escolhas_de_instalacao(Intencao::Atualizar);
    s.herdar_atualizacao(&escolhas, &obs_instalada()).unwrap();
    assert!(
        s.herdar_atualizacao(&escolhas, &obs_instalada())
            .unwrap()
            .is_empty()
    );
}

#[test]
fn herdar_nao_pisa_em_etapa_em_curso() {
    // Se a casca ja comecou a preparacao, uma heranca tardia nao pode
    // rebaixar nem "validar" a etapa por cima do pre-voo.
    let mut s = Setup::novo(Intencao::Atualizar);
    let escolhas = escolhas_de_instalacao(Intencao::Atualizar);
    s.herdar_atualizacao(&escolhas, &obs_instalada()).unwrap();
    s.iniciar(Etapa::Preparacao).unwrap();
    let herdadas = s.herdar_atualizacao(&escolhas, &obs_instalada()).unwrap();
    assert!(herdadas.is_empty());
    assert_eq!(s.estado(Etapa::Preparacao), EstadoEtapa::EmAndamento);
}

#[test]
fn identidade_herdada_sobrevive_ao_retomar_do_checkpoint() {
    // S02: o que a instalacao anterior prova e declaracao persistida mais
    // presenca no disco — nao depende da preparacao DESTA versao. Um
    // checkpoint salvo logo apos herdar nao pode reabrir idioma/destino/
    // identidade ao retomar: se dependessem da preparacao (nao iniciada),
    // `retomar` os consideraria corrompidos e a heranca seria perdida.
    let mut s = Setup::novo(Intencao::Atualizar);
    s.herdar_atualizacao(
        &escolhas_de_instalacao(Intencao::Atualizar),
        &obs_instalada(),
    )
    .unwrap();
    let cp = s.checkpoint();
    let r = Setup::retomar(cp).expect("checkpoint compativel");
    for etapa in [Etapa::Idioma, Etapa::Destino, Etapa::Identidade] {
        assert_eq!(
            r.estado(etapa),
            EstadoEtapa::Validado,
            "{etapa:?} herdada nao pode ser reaberta por retomar"
        );
    }
    // E a preparacao continua exigindo prova propria.
    assert_eq!(r.estado(Etapa::Preparacao), EstadoEtapa::NaoIniciado);
}

/// Preparacao aberta (Destino validado, Preparacao em andamento).
fn em_preparacao() -> Setup {
    let mut s = Setup::novo(Intencao::Instalar);
    validar(&mut s, Etapa::Destino);
    s.iniciar(Etapa::Preparacao).unwrap();
    s
}

#[test]
fn preparacao_com_bloqueio_obrigatorio_nao_valida() {
    use crate::instalacao::{PreVoo, verificar_espaco};
    let mut s = em_preparacao();
    let pre_voo = PreVoo::new(vec![verificar_espaco(10, 5)]);
    let erro = s.validar_preparacao(&pre_voo).unwrap_err();
    assert!(
        matches!(erro, ErroTransicao::PreVooBloqueado { .. }),
        "esperava PreVooBloqueado, veio {erro:?}"
    );
    // A etapa continua em andamento: recusar nao valida nem muda o estado.
    assert_eq!(s.estado(Etapa::Preparacao), EstadoEtapa::EmAndamento);
}

#[test]
fn preparacao_sem_bloqueio_valida_e_libera_dependentes() {
    use crate::instalacao::{PreVoo, verificar_espaco, verificar_portas};
    let mut s = em_preparacao();
    // Espaco suficiente (obrigatorio ok) + porta ocupada (opcional, so alerta).
    let pre_voo = PreVoo::new(vec![
        verificar_espaco(10, 10),
        verificar_portas(&[8080], &[8080]),
    ]);
    s.validar_preparacao(&pre_voo).unwrap();
    assert_eq!(s.estado(Etapa::Preparacao), EstadoEtapa::Validado);
    assert!(s.dependencias_pendentes(Etapa::Inteligencia).is_empty());
}

#[test]
fn validar_preparacao_fora_da_etapa_e_recusada() {
    use crate::instalacao::{PreVoo, verificar_espaco};
    let mut s = em_preparacao();
    let pre_voo = PreVoo::new(vec![verificar_espaco(10, 10)]);
    // Preparacao ja validada nao aceita nova validacao.
    s.validar_preparacao(&pre_voo).unwrap();
    let erro = s.validar_preparacao(&pre_voo).unwrap_err();
    assert_eq!(
        erro,
        ErroTransicao::EstadoInvalido {
            etapa: Etapa::Preparacao,
            estado: EstadoEtapa::Validado,
        }
    );
    assert_eq!(s.estado(Etapa::Preparacao), EstadoEtapa::Validado);
}

#[test]
fn pre_voo_vazio_nao_e_evidencia_de_preparacao() {
    use crate::instalacao::PreVoo;
    let mut s = em_preparacao();
    let erro = s.validar_preparacao(&PreVoo::new(Vec::new())).unwrap_err();
    assert!(
        matches!(erro, ErroTransicao::PreVooIncompleto { .. }),
        "pre-voo sem verificacao nao pode valer como evidencia, veio {erro:?}"
    );
    assert_eq!(s.estado(Etapa::Preparacao), EstadoEtapa::EmAndamento);
}

// ── Preparo da jornada de atualizacao (#2085, S02) ─────────────────────────

/// Checkpoint de uma jornada de atualizacao que ja validou idioma, destino,
/// preparacao, inteligencia e identidade com o binario 0.5.4 (a instalacao
/// anterior).
fn checkpoint_da_instalacao_anterior() -> CheckpointSetup {
    let mut s = Setup::novo(Intencao::Atualizar);
    s.registrar_versao("0.5.4");
    for e in [
        Etapa::Idioma,
        Etapa::Destino,
        Etapa::Preparacao,
        Etapa::Inteligencia,
        Etapa::Identidade,
    ] {
        validar(&mut s, e);
    }
    s.checkpoint()
}

#[test]
fn preparo_de_atualizacao_herda_o_que_a_instalacao_anterior_prova() {
    let escolhas = escolhas_de_instalacao(Intencao::Atualizar);
    let preparo = preparar_atualizacao(&escolhas, None, &obs_instalada()).unwrap();

    // Idioma, destino e identidade sao declaracoes persistidas (a identidade
    // mora no arquivo de escolhas e depende so de Destino). Preparacao,
    // Inteligencia, Canal e TesteConversa continuam exigindo prova do binario
    // novo.
    assert_eq!(
        preparo.herdadas,
        vec![Etapa::Idioma, Etapa::Destino, Etapa::Identidade]
    );
    assert_eq!(
        preparo.setup.estado(Etapa::Identidade),
        EstadoEtapa::Validado
    );
    assert!(preparo.divergencias.is_empty());
    assert_eq!(preparo.setup.intencao(), Intencao::Atualizar);
    for pendente in [
        Etapa::Preparacao,
        Etapa::Inteligencia,
        Etapa::Canal,
        Etapa::TesteConversa,
    ] {
        assert_eq!(preparo.setup.estado(pendente), EstadoEtapa::NaoIniciado);
    }
    // A versao observada ficou registrada para a proxima reconciliacao.
    assert_eq!(preparo.setup.versao_programa(), Some("0.5.4"));
    assert_eq!(
        preparo.setup.checkpoint().versao_programa.as_deref(),
        Some("0.5.4")
    );
}

#[test]
fn preparo_de_instalacao_nova_nao_herda_nem_exige_disco() {
    let escolhas = escolhas_de_instalacao(Intencao::Instalar);
    let obs = Observacao::default();
    let preparo = preparar_atualizacao(&escolhas, None, &obs).unwrap();

    assert!(preparo.herdadas.is_empty());
    assert!(preparo.divergencias.is_empty());
    for e in Etapa::TODAS {
        assert_eq!(preparo.setup.estado(e), EstadoEtapa::NaoIniciado, "{e:?}");
    }
    assert_eq!(preparo.setup.versao_programa(), None);
}

#[test]
fn preparo_sem_instalacao_recusa_sem_devolver_jornada() {
    let escolhas = escolhas_de_instalacao(Intencao::Atualizar);
    let mut obs = obs_instalada();
    obs.destino_presente = false;
    let erro = preparar_atualizacao(&escolhas, None, &obs).unwrap_err();
    assert!(
        matches!(erro, ErroPreparo::Heranca(ErroHeranca::SemInstalacao)),
        "esperava SemInstalacao, veio {erro:?}"
    );

    // Configuracao ausente tambem e instalacao incompleta, nao "quase": nao
    // herda destino sem o arquivo que prova a instalacao.
    let mut obs = obs_instalada();
    obs.config_presente = false;
    let erro = preparar_atualizacao(&escolhas, None, &obs).unwrap_err();
    assert!(matches!(
        erro,
        ErroPreparo::Heranca(ErroHeranca::SemInstalacao)
    ));
}

#[test]
fn preparo_recusa_checkpoint_de_outra_intencao() {
    let escolhas = escolhas_de_instalacao(Intencao::Atualizar);
    let outro = Setup::novo(Intencao::Instalar).checkpoint();
    let erro = preparar_atualizacao(&escolhas, Some(outro), &obs_instalada()).unwrap_err();
    match erro {
        ErroPreparo::CheckpointDeOutraIntencao {
            checkpoint,
            escolhas: e,
        } => {
            assert_eq!(checkpoint, Intencao::Instalar);
            assert_eq!(e, Intencao::Atualizar);
        }
        outro => panic!("esperava CheckpointDeOutraIntencao, veio {outro:?}"),
    }
}

#[test]
fn preparo_recusa_escolhas_invalidas() {
    let mut escolhas = escolhas_de_instalacao(Intencao::Atualizar);
    escolhas.versao = 99;
    let erro = preparar_atualizacao(&escolhas, None, &obs_instalada()).unwrap_err();
    assert!(
        matches!(erro, ErroPreparo::EscolhasInvalidas(_)),
        "veio {erro:?}"
    );
}

#[test]
fn preparo_retoma_e_reconcilia_antes_de_registrar_a_versao_nova() {
    // A instalacao anterior provou idioma/destino/preparacao/inteligencia com
    // 0.5.4; o binario novo e 0.6.0. O preparo retoma, relata a divergencia de
    // versao, reabre Preparacao (e dependentes) e so entao registra 0.6.0 — o
    // checkpoint final descreve o binario que vai executar a jornada.
    let escolhas = escolhas_de_instalacao(Intencao::Atualizar);
    let mut obs = obs_instalada();
    obs.versao_programa = Some("0.6.0".to_string());
    let preparo =
        preparar_atualizacao(&escolhas, Some(checkpoint_da_instalacao_anterior()), &obs).unwrap();

    assert_eq!(
        preparo.divergencias,
        vec![Divergencia::VersaoDiferente {
            registrada: Some("0.5.4".to_string()),
            encontrada: Some("0.6.0".to_string()),
        }]
    );
    assert_eq!(preparo.setup.versao_programa(), Some("0.6.0"));
    // Destino, idioma e identidade nao dependem do binario: continuam valendo
    // (identidade e nome/prompt persistidos).
    assert_eq!(preparo.setup.estado(Etapa::Idioma), EstadoEtapa::Validado);
    assert_eq!(preparo.setup.estado(Etapa::Destino), EstadoEtapa::Validado);
    assert_eq!(
        preparo.setup.estado(Etapa::Identidade),
        EstadoEtapa::Validado
    );
    // Tudo o que foi provado com o binario anterior, abaixo de Preparacao,
    // reabre: o 0.6.0 nao herdou a evidencia de execucao do 0.5.4.
    for reaberta in [
        Etapa::Preparacao,
        Etapa::Inteligencia,
        Etapa::Canal,
        Etapa::TesteConversa,
    ] {
        assert_eq!(
            preparo.setup.estado(reaberta),
            EstadoEtapa::NaoIniciado,
            "{reaberta:?}"
        );
    }
    assert!(preparo.herdadas.is_empty(), "nada a herdar: ja constava");
}

#[test]
fn preparo_sem_versao_observada_nao_inventa_registro() {
    // Sem versao provada no disco, o registro da instalacao anterior fica
    // como esta: a divergencia aparece e Preparacao reabre, mas o checkpoint
    // nao passa a afirmar uma versao que nao foi lida.
    let escolhas = escolhas_de_instalacao(Intencao::Atualizar);
    let mut obs = obs_instalada();
    obs.versao_programa = None;
    let preparo =
        preparar_atualizacao(&escolhas, Some(checkpoint_da_instalacao_anterior()), &obs).unwrap();
    assert_eq!(
        preparo.divergencias,
        vec![Divergencia::VersaoDiferente {
            registrada: Some("0.5.4".to_string()),
            encontrada: None,
        }]
    );
    assert_eq!(preparo.setup.versao_programa(), Some("0.5.4"));
}

#[test]
fn preparo_e_idempotente_quando_a_jornada_ja_foi_preparada() {
    let escolhas = escolhas_de_instalacao(Intencao::Atualizar);
    let primeiro = preparar_atualizacao(&escolhas, None, &obs_instalada()).unwrap();
    let segundo = preparar_atualizacao(
        &escolhas,
        Some(primeiro.setup.checkpoint()),
        &obs_instalada(),
    )
    .unwrap();
    assert!(segundo.herdadas.is_empty());
    assert!(segundo.divergencias.is_empty());
    assert_eq!(segundo.setup, primeiro.setup);
}

#[test]
fn validar_generico_nao_valida_preparacao() {
    // O caminho generico nao aceita Preparacao: sem o pre-voo, `validar` nao
    // tem como saber se o sistema foi realmente preparado. Quem valida essa
    // etapa e `validar_preparacao`, com as verificacoes coletadas.
    let mut s = em_preparacao();
    let erro = s.validar(Etapa::Preparacao).unwrap_err();
    assert!(
        matches!(erro, ErroTransicao::PreparacaoExigePreVoo { .. }),
        "caminho generico nao pode validar Preparacao, veio {erro:?}"
    );
    assert_eq!(s.estado(Etapa::Preparacao), EstadoEtapa::EmAndamento);
}

#[test]
fn validar_generico_segue_valendo_nas_demais_etapas() {
    // A recusa e so da Preparacao; as outras etapas continuam usando o caminho
    // generico sem exigir pre-voo.
    let mut s = Setup::novo(Intencao::Instalar);
    validar(&mut s, Etapa::Destino);
    validar(&mut s, Etapa::Preparacao);
    s.iniciar(Etapa::Inteligencia).unwrap();
    s.validar(Etapa::Inteligencia).unwrap();
    assert_eq!(s.estado(Etapa::Inteligencia), EstadoEtapa::Validado);
}

/// Evidencia correlacionada com a configuracao pedida, para o teste de
/// conversa (S09). `agora` fica dentro da validade.
pub(crate) fn conversa_ok() -> (conversa::EvidenciaConversa, conversa::Contexto) {
    let backend = Backend::online("modelo-x").unwrap();
    let canal = Canal::Telegram;
    let chat = "chat-123".to_string();
    let id = "garra-setup-0123456789abcdef".to_string();
    let ev = conversa::EvidenciaConversa {
        id_teste: id.clone(),
        canal,
        chat: chat.clone(),
        backend: backend.clone(),
        versao_programa: "0.6.0".to_string(),
        instalacao: "inst-1".to_string(),
        revisao_config: "rev-1".to_string(),
        coletada_em: 1_000,
        desfecho: conversa::Desfecho::Entregue {
            eco_do_id: Some(id),
            resposta_vazia: false,
        },
    };
    let ctx = conversa::Contexto {
        canal,
        chat,
        backend,
        versao_programa: "0.6.0".to_string(),
        instalacao: "inst-1".to_string(),
        revisao_config: "rev-1".to_string(),
        agora: 1_010,
    };
    (ev, ctx)
}

/// Jornada com todas as etapas anteriores ao teste de conversa validadas.
fn ate_teste_de_conversa() -> Setup {
    let mut s = Setup::novo(Intencao::Instalar);
    for e in Etapa::TODAS {
        if e != Etapa::TesteConversa {
            validar(&mut s, e);
        }
    }
    s.iniciar(Etapa::TesteConversa).unwrap();
    s
}

#[test]
fn teste_de_conversa_nao_valida_pelo_caminho_generico() {
    // QR lido / getMe ok / canal online nao chegam nem a esta chamada: o
    // caminho generico nao pode gravar o aceite sem evidencia correlacionada.
    let mut s = ate_teste_de_conversa();
    assert_eq!(
        s.validar(Etapa::TesteConversa),
        Err(ErroTransicao::ConversaExigeEvidencia {
            etapa: Etapa::TesteConversa,
        })
    );
    assert_eq!(s.estado(Etapa::TesteConversa), EstadoEtapa::EmAndamento);
    assert!(!s.concluido());
    assert_eq!(
        s.concluir(),
        Err(ErroTransicao::NaoPronto {
            estado: EstadoGlobal::Incompleto,
            pendentes: vec![Etapa::TesteConversa],
        })
    );
}

#[test]
fn evidencia_de_outro_chat_nao_valida_o_teste_de_conversa() {
    let mut s = ate_teste_de_conversa();
    let (mut ev, ctx) = conversa_ok();
    ev.chat = "chat-de-outra-pessoa".to_string();
    assert_eq!(
        s.validar_teste_conversa(&ev, &ctx),
        Err(ErroTransicao::ConversaNaoProvada {
            etapa: Etapa::TesteConversa,
            recusa: conversa::Recusa::ChatDiferente {
                esperado: "chat-123".to_string(),
                recebido: "chat-de-outra-pessoa".to_string(),
            },
        })
    );
    assert_eq!(s.estado(Etapa::TesteConversa), EstadoEtapa::EmAndamento);
    assert!(!s.concluido());
}

#[test]
fn evidencia_correlacionada_valida_o_teste_e_permite_concluir() {
    let mut s = ate_teste_de_conversa();
    let (ev, ctx) = conversa_ok();
    s.validar_teste_conversa(&ev, &ctx).unwrap();
    assert_eq!(s.estado(Etapa::TesteConversa), EstadoEtapa::Validado);
    s.concluir().unwrap();
    assert!(s.concluido());
}

#[test]
fn reteste_com_evidencia_nova_atualiza_etapa_ja_validada() {
    // Reabrir o teste na tela (diagnostico, troca de modelo) coleta uma
    // evidencia nova; a etapa ja validada aceita a prova fresca em vez de
    // responder EstadoInvalido e travar o fluxo (#2092, revisao da #2199).
    let mut s = ate_teste_de_conversa();
    let (ev, ctx) = conversa_ok();
    s.validar_teste_conversa(&ev, &ctx).unwrap();
    assert_eq!(s.estado(Etapa::TesteConversa), EstadoEtapa::Validado);

    let (mut ev2, mut ctx2) = conversa_ok();
    ev2.id_teste = "garra-setup-0123456789abcdef0123".to_string();
    ev2.desfecho = conversa::Desfecho::Entregue {
        eco_do_id: Some(ev2.id_teste.clone()),
        resposta_vazia: false,
    };
    ev2.coletada_em += 30;
    ctx2.agora += 30;
    s.validar_teste_conversa(&ev2, &ctx2).unwrap();
    assert_eq!(s.estado(Etapa::TesteConversa), EstadoEtapa::Validado);
    assert!(!s.concluido());

    // Prova que falha nao derruba a validacao anterior nem mente sobre ela.
    let (mut ev3, mut ctx3) = conversa_ok();
    ev3.chat = "chat-de-outra-pessoa".to_string();
    ctx3.agora += 60;
    assert_eq!(
        s.validar_teste_conversa(&ev3, &ctx3),
        Err(ErroTransicao::ConversaNaoProvada {
            etapa: Etapa::TesteConversa,
            recusa: conversa::Recusa::ChatDiferente {
                esperado: "chat-123".to_string(),
                recebido: "chat-de-outra-pessoa".to_string(),
            },
        })
    );
    assert_eq!(s.estado(Etapa::TesteConversa), EstadoEtapa::Validado);
}

#[cfg(unix)]
#[test]
fn documento_gravado_nasce_legivel_so_pelo_dono() {
    use std::os::unix::fs::PermissionsExt;
    // Checkpoint, escolhas, selo, vinculo e evidencia passam pela mesma
    // gravacao atomica; vinculo e evidencia guardam o telefone do dono.
    let dir = std::env::temp_dir().join(format!(
        "garra-setup-modo-0600-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&dir).expect("dir de teste");
    super::gravar_bytes_atomico(&dir, "doc.json", b"{}", 1).expect("gravar");
    let modo = std::fs::metadata(dir.join("doc.json"))
        .expect("metadata")
        .permissions()
        .mode();
    assert_eq!(modo & 0o777, 0o600, "modo {modo:o}");
    std::fs::remove_dir_all(&dir).ok();
}

// --- Reinicio do SO: identidade de boot x reinicio do app (#2087, S04-q) ---

/// Checkpoint como fica no disco depois de uma execucao concluida, com a
/// identidade do boot em que foi gravado.
fn checkpoint_em_boot(id_boot: Option<&str>, modo: Option<ModoInicio>) -> CheckpointSetup {
    let mut s = concluida();
    s.registrar_inicio(id_boot.map(str::to_string), modo);
    s.checkpoint()
}

#[test]
fn reinicio_do_so_relata_sem_reabrir_nem_derrubar_o_aceite() {
    // Reiniciar o computador nao invalida o que foi validado: o cofre e o
    // destinos continuam la. A divergencia existe para a tela explicar que a
    // sessao e nova — e, no modo servico do sistema, que o cofre do usuario
    // pode chegar trancado — em vez de tratar tudo como reinicio do app.
    let mut s = Setup::retomar(checkpoint_em_boot(
        Some("unixboot:100"),
        Some(ModoInicio::SessaoUsuario),
    ))
    .unwrap();
    let antes = s.clone();
    let mut obs = obs_igual();
    obs.id_boot = Some("unixboot:200".to_string());
    obs.modo_inicio = Some(ModoInicio::ServicoSistema);
    obs.credencial_provedor = Some(EstadoCredencial::Configurado);
    assert_eq!(
        s.reconciliar(&obs),
        vec![Divergencia::ReinicioDoSistema {
            modo_inicio: Some(ModoInicio::ServicoSistema),
        }]
    );
    assert_eq!(s, antes, "reinicio do SO nao reabre etapa alguma");
    assert!(s.concluido(), "o aceite anterior continua valendo");
}

#[test]
fn boot_igual_nao_e_reinicio_do_so() {
    // Reinicio do app no mesmo boot: a identidade bate, nada e relatado.
    let mut s = Setup::retomar(checkpoint_em_boot(Some("unixboot:100"), None)).unwrap();
    let antes = s.clone();
    let mut obs = obs_igual();
    obs.id_boot = Some("unixboot:100".to_string());
    obs.modo_inicio = Some(ModoInicio::SessaoUsuario);
    assert!(s.reconciliar(&obs).is_empty());
    assert_eq!(s, antes);
}

#[test]
fn reinicio_sem_prova_nao_e_relatado() {
    // Sem identidade nos dois lados nao ha prova de reinicio: checkpoint
    // antigo (campo ausente) ou leitura indisponivel nao viram afirmacao.
    for (gravado, agora) in [
        (None, Some("unixboot:200")),
        (Some("unixboot:100"), None),
        (None, None),
    ] {
        let mut s = Setup::retomar(checkpoint_em_boot(gravado, None)).unwrap();
        let antes = s.clone();
        let mut obs = obs_igual();
        obs.id_boot = agora.map(str::to_string);
        assert!(
            s.reconciliar(&obs).is_empty(),
            "gravado={gravado:?} agora={agora:?}"
        );
        assert_eq!(s, antes);
    }
}

#[test]
fn retomada_preserva_identidade_de_boot_e_modo_no_checkpoint() {
    let cp = checkpoint_em_boot(Some("unixboot:100"), Some(ModoInicio::ServicoSistema));
    let s = Setup::retomar(cp.clone()).unwrap();
    assert_eq!(s.checkpoint(), cp);
    // Checkpoint anterior a S04-q (sem os campos) continua legivel e retoma
    // sem inventar identidade.
    let json = serde_json::to_value(cp).unwrap();
    let mut antigo = json;
    antigo.as_object_mut().unwrap().remove("id_boot");
    antigo.as_object_mut().unwrap().remove("modo_inicio");
    let lido: CheckpointSetup = serde_json::from_value(antigo).unwrap();
    assert!(lido.id_boot.is_none());
    assert!(lido.modo_inicio.is_none());
    assert_eq!(
        Setup::retomar(lido).unwrap().estado_global(),
        EstadoGlobal::Pronto
    );
}

#[test]
fn registrar_inicio_nao_mexe_nas_etapas_nem_no_aceite() {
    let mut s = concluida();
    let antes = s.checkpoint();
    s.registrar_inicio(
        Some("unixboot:100".to_string()),
        Some(ModoInicio::SessaoUsuario),
    );
    let depois = s.checkpoint();
    // Etapas e aceite intactos: so a identidade de inicio muda.
    assert_eq!(depois.etapas, antes.etapas);
    assert_eq!(depois.concluido, antes.concluido);
    assert_eq!(s.estado_global(), EstadoGlobal::Pronto);
    assert_eq!(depois.id_boot.as_deref(), Some("unixboot:100"));
    // Observacao sem identidade nao apaga a que ja foi registrada: leitura
    // indisponivel nao e prova de que o boot mudou.
    s.registrar_inicio(None, None);
    assert_eq!(s.checkpoint().id_boot.as_deref(), Some("unixboot:100"));
    assert_eq!(s.checkpoint().modo_inicio, Some(ModoInicio::SessaoUsuario));
}

#[test]
fn preparar_atualizacao_grava_o_boot_observado_no_checkpoint() {
    // O proximo preparo tem de carregar a identidade desta execucao; sem
    // isso o reinicio do SO nunca seria detectavel.
    let escolhas = escolhas_de_instalacao(Intencao::Atualizar);
    let obs = Observacao {
        id_boot: Some("unixboot:300".to_string()),
        modo_inicio: Some(ModoInicio::SessaoUsuario),
        credencial_provedor: Some(EstadoCredencial::Configurado),
        ..obs_igual()
    };
    let preparo =
        preparar_atualizacao(&escolhas, Some(checkpoint_da_instalacao_anterior()), &obs).unwrap();
    let cp = preparo.setup.checkpoint();
    assert_eq!(cp.id_boot.as_deref(), Some("unixboot:300"));
    assert_eq!(cp.modo_inicio, Some(ModoInicio::SessaoUsuario));
}

#[test]
fn modo_de_inicio_sai_da_fatia_de_cgroup_sem_adivinhar() {
    // Servico do sistema (systemd) roda em system.slice; sessao do usuario
    // em user.slice. Forma desconhecida vira None — nunca um palpite.
    assert_eq!(
        modo_de_inicio_de_cgroup("0::/system.slice/garraia.service"),
        Some(ModoInicio::ServicoSistema)
    );
    assert_eq!(
        modo_de_inicio_de_cgroup("0::/user.slice/user-1000.slice/session-2.scope"),
        Some(ModoInicio::SessaoUsuario)
    );
    assert_eq!(modo_de_inicio_de_cgroup("0::/"), None);
    assert_eq!(modo_de_inicio_de_cgroup(""), None);
}

#[cfg(target_os = "linux")]
#[test]
fn minuto_do_boot_arredonda_e_nao_estoura_com_relogio_ajustado() {
    // 2h05m de uptime -> instante do boot em minutos inteiros.
    assert_eq!(minuto_do_boot(10_000.0, 2_500.0), 125);
    // Meio minuto arredonda para cima: dois boots do mesmo minuto nao podem
    // colidir por truncamento.
    assert_eq!(minuto_do_boot(1_000.0, 969.0), 1);
    // Uptime maior que o relogio (ajuste de NTP) vira 0, nunca underflow.
    assert_eq!(minuto_do_boot(5.0, 9_999.0), 0);
}

#[cfg(target_os = "linux")]
#[test]
fn identidade_do_boot_e_estavel_e_nao_carrega_segredo() {
    // Duas leituras na mesma execucao descrevem o mesmo boot; o valor e um
    // rotulo curto, nunca caminho ou segredo.
    let a = identidade_do_boot().expect("Linux expõe /proc/uptime");
    let b = identidade_do_boot().expect("Linux expõe /proc/uptime");
    assert_eq!(a, b);
    assert!(a.starts_with("unixboot:"), "{a}");
    assert!(a.len() <= 32, "{a}");
    assert!(
        a["unixboot:".len()..].chars().all(|c| c.is_ascii_digit()),
        "{a}"
    );
}
