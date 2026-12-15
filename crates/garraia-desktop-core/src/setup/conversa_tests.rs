//! Testes do aceite do teste de conversa do Setup (#2092, S09 do plano 0368).
//!
//! O que estes testes provam e o que a casca **nao** pode decidir sozinha:
//! mensagem enviada, `getMe` ok ou QR lido nao valem como conclusao. So vale a
//! evidencia de que a resposta do modelo voltou ao chat certo, correlacionada
//! com o identificador unico do teste, e ainda descrevendo a configuracao
//! atual (versao, instalacao, backend, canal e revisao da configuracao).

use super::conversa::*;
use crate::instalacao::canais::{Evento, Fase, Prova, TELEGRAM};
use crate::setup::escolhas::{Backend, Canal};

fn backend_online() -> Backend {
    Backend::online("openai/gpt-4o-mini").expect("modelo valido")
}

fn ctx() -> Contexto {
    Contexto {
        canal: Canal::Telegram,
        chat: "chat-42".to_string(),
        backend: backend_online(),
        versao_programa: "0.6.0".to_string(),
        instalacao: "inst-1".to_string(),
        revisao_config: "rev-a".to_string(),
        agora: 1_000,
    }
}

fn evidencia(desfecho: Desfecho) -> EvidenciaConversa {
    EvidenciaConversa {
        id_teste: "garra-setup-0000000000000001".to_string(),
        canal: Canal::Telegram,
        chat: "chat-42".to_string(),
        backend: backend_online(),
        versao_programa: "0.6.0".to_string(),
        instalacao: "inst-1".to_string(),
        revisao_config: "rev-a".to_string(),
        coletada_em: 990,
        desfecho,
    }
}

#[test]
fn entrega_correlacionada_no_chat_certo_valida() {
    let ev = evidencia(Desfecho::Entregue {
        eco_do_id: Some("garra-setup-0000000000000001".to_string()),
        resposta_vazia: false,
    });
    assert_eq!(verificar(&ev, &ctx()), Ok(()));
}

#[test]
fn status_online_sem_resposta_nao_valida() {
    // QR lido / getMe ok / status online: nenhuma resposta chegou.
    let ev = evidencia(Desfecho::SemResposta);
    assert_eq!(
        verificar(&ev, &ctx()),
        Err(Recusa::NaoEntregue(Desfecho::SemResposta))
    );
}

#[test]
fn resposta_que_nao_ecoa_o_id_do_teste_nao_valida() {
    let ev = evidencia(Desfecho::RespostaSemCorrelacao);
    assert_eq!(
        verificar(&ev, &ctx()),
        Err(Recusa::NaoEntregue(Desfecho::RespostaSemCorrelacao))
    );
}

#[test]
fn entrega_com_eco_de_outro_id_nao_valida() {
    let ev = evidencia(Desfecho::Entregue {
        eco_do_id: Some("garra-setup-00000000000000ff".to_string()),
        resposta_vazia: false,
    });
    assert_eq!(
        verificar(&ev, &ctx()),
        Err(Recusa::NaoEntregue(Desfecho::Entregue {
            eco_do_id: Some("garra-setup-00000000000000ff".to_string()),
            resposta_vazia: false,
        }))
    );
}

#[test]
fn entrega_com_resposta_vazia_nao_valida() {
    let ev = evidencia(Desfecho::Entregue {
        eco_do_id: Some("garra-setup-0000000000000001".to_string()),
        resposta_vazia: true,
    });
    assert!(matches!(
        verificar(&ev, &ctx()),
        Err(Recusa::NaoEntregue(_))
    ));
}

#[test]
fn demanda_de_entrega_em_outro_chat_nao_valida() {
    let mut ev = evidencia(Desfecho::Entregue {
        eco_do_id: Some("garra-setup-0000000000000001".to_string()),
        resposta_vazia: false,
    });
    ev.chat = "chat-99".to_string();
    assert_eq!(
        verificar(&ev, &ctx()),
        Err(Recusa::ChatDiferente {
            esperado: "chat-42".to_string(),
            recebido: "chat-99".to_string(),
        })
    );
}

#[test]
fn canal_diferente_do_escolhido_nao_valida() {
    let mut ev = evidencia(Desfecho::Entregue {
        eco_do_id: Some("garra-setup-0000000000000001".to_string()),
        resposta_vazia: false,
    });
    ev.canal = Canal::Whatsapp;
    assert_eq!(
        verificar(&ev, &ctx()),
        Err(Recusa::CanalDiferente {
            esperado: Canal::Telegram,
            recebido: Canal::Whatsapp,
        })
    );
}

#[test]
fn backend_diferente_do_escolhido_nao_valida() {
    let mut ev = evidencia(Desfecho::Entregue {
        eco_do_id: Some("garra-setup-0000000000000001".to_string()),
        resposta_vazia: false,
    });
    ev.backend = Backend::local("qwen2.5:3b").expect("modelo valido");
    assert_eq!(
        verificar(&ev, &ctx()),
        Err(Recusa::InteligenciaDiferente {
            esperado: backend_online(),
            recebido: Backend::local("qwen2.5:3b").expect("modelo valido"),
        })
    );
}

#[test]
fn troca_de_modelo_invalida_a_evidencia() {
    let mut ev = evidencia(Desfecho::Entregue {
        eco_do_id: Some("garra-setup-0000000000000001".to_string()),
        resposta_vazia: false,
    });
    ev.backend = Backend::online("openai/gpt-4.1").expect("modelo valido");
    assert!(matches!(
        verificar(&ev, &ctx()),
        Err(Recusa::InteligenciaDiferente { .. })
    ));
}

#[test]
fn versao_instalacao_e_configuracao_precisam_bater() {
    let base = evidencia(Desfecho::Entregue {
        eco_do_id: Some("garra-setup-0000000000000001".to_string()),
        resposta_vazia: false,
    });

    let mut outra_versao = base.clone();
    outra_versao.versao_programa = "0.5.9".to_string();
    assert_eq!(
        verificar(&outra_versao, &ctx()),
        Err(Recusa::VersaoDiferente {
            esperado: "0.6.0".to_string(),
            recebido: "0.5.9".to_string(),
        })
    );

    let mut outra_instalacao = base.clone();
    outra_instalacao.instalacao = "inst-2".to_string();
    assert_eq!(
        verificar(&outra_instalacao, &ctx()),
        Err(Recusa::InstalacaoDiferente {
            esperado: "inst-1".to_string(),
            recebido: "inst-2".to_string(),
        })
    );

    let mut config_movida = base;
    config_movida.revisao_config = "rev-b".to_string();
    assert_eq!(
        verificar(&config_movida, &ctx()),
        Err(Recusa::ConfiguracaoMovida {
            esperado: "rev-a".to_string(),
            recebido: "rev-b".to_string(),
        })
    );
}

#[test]
fn evidencia_expirada_nao_valida() {
    let mut ev = evidencia(Desfecho::Entregue {
        eco_do_id: Some("garra-setup-0000000000000001".to_string()),
        resposta_vazia: false,
    });
    ev.coletada_em = 1_000 - VALIDADE_SEGUNDOS - 1;
    assert_eq!(
        verificar(&ev, &ctx()),
        Err(Recusa::Expirada {
            idade: VALIDADE_SEGUNDOS + 1,
        })
    );
}

#[test]
fn evidencia_dentro_da_validade_ainda_vale() {
    let mut ev = evidencia(Desfecho::Entregue {
        eco_do_id: Some("garra-setup-0000000000000001".to_string()),
        resposta_vazia: false,
    });
    ev.coletada_em = 1_000 - VALIDADE_SEGUNDOS;
    assert_eq!(verificar(&ev, &ctx()), Ok(()));
}

#[test]
fn canal_nenhum_nao_produz_aceite() {
    let mut contexto = ctx();
    contexto.canal = Canal::Nenhum;
    let mut ev = evidencia(Desfecho::Entregue {
        eco_do_id: Some("garra-setup-0000000000000001".to_string()),
        resposta_vazia: false,
    });
    ev.canal = Canal::Nenhum;
    assert_eq!(verificar(&ev, &contexto), Err(Recusa::SemCanal));
}

#[test]
fn id_de_teste_precisa_do_prefixo_e_de_hex() {
    assert!(id_valido("garra-setup-0123456789abcdef"));
    assert!(!id_valido("garra-setup-"));
    assert!(!id_valido("garra-setup-zzzzzzzzzzzzzzzz"));
    assert!(!id_valido("ides-0123456789abcdef"));
}

#[test]
fn registro_consum_e_uma_vez_so() {
    let mut registro = RegistroConvites::novo();
    let convite = registro
        .emitir("garra-setup-0123456789abcdef", 100)
        .expect("id valido");
    assert_eq!(
        registro.consumir(&convite.id, 110),
        Ok("garra-setup-0123456789abcdef".to_string())
    );
    // Resposta duplicada/tardia do mesmo identificador nao vale de novo.
    assert_eq!(registro.consumir(&convite.id, 111), Err(Recusa::JaUsado));
}

#[test]
fn registro_recusa_id_desconhecido_e_convite_vencido() {
    let mut registro = RegistroConvites::novo();
    assert_eq!(
        registro.consumir("garra-setup-aaaaaaaaaaaaaaaa", 5),
        Err(Recusa::Desconhecido)
    );

    let convite = registro
        .emitir("garra-setup-bbbbbbbbbbbbbbbb", 100)
        .expect("id valido");
    assert_eq!(
        registro.consumir(&convite.id, 100 + VALIDADE_SEGUNDOS + 1),
        Err(Recusa::ConviteVencido)
    );
}

#[test]
fn registro_recusa_id_fora_do_formato_ao_emitir() {
    let mut registro = RegistroConvites::novo();
    assert_eq!(registro.emitir("sem-prefixo", 100), Err(Recusa::IdInvalido));
    assert!(
        registro
            .emitir("garra-setup-cccccccccccccccc", 100)
            .expect("id valido")
            .id
            .starts_with(PREFIXO_ID)
    );
}

#[test]
fn prova_de_transporte_incompleta_nao_vira_entrega() {
    // A prova de ordem do canal (canais::Prova) responde "voltou pelo canal
    // certo"; sem a fase Respondida nao ha entrega, mesmo com eco presente.
    let mut prova =
        Prova::abrir(TELEGRAM, "garra-setup-0000000000000001", "chat-42").expect("prova aberta");
    let evento = |fase| Evento {
        canal: TELEGRAM.to_string(),
        correlacao: "garra-setup-0000000000000001".to_string(),
        chat: "chat-42".to_string(),
        fase,
    };
    prova.registrar(&evento(Fase::Recebida)).expect("recebida");
    assert_eq!(
        desfecho_de_prova(&prova, Some("garra-setup-0000000000000001"), false),
        Desfecho::SemResposta
    );

    prova
        .registrar(&evento(Fase::Processada))
        .expect("processada");
    prova
        .registrar(&evento(Fase::Respondida))
        .expect("respondida");
    let ev = EvidenciaConversa {
        desfecho: desfecho_de_prova(&prova, Some("garra-setup-0000000000000001"), false),
        ..evidencia(Desfecho::SemResposta)
    };
    assert_eq!(verificar(&ev, &ctx()), Ok(()));
}

#[test]
fn prova_aprovada_sem_eco_do_id_nao_vira_entrega() {
    let mut prova =
        Prova::abrir(TELEGRAM, "garra-setup-0000000000000001", "chat-42").expect("prova aberta");
    for fase in [Fase::Recebida, Fase::Processada, Fase::Respondida] {
        prova
            .registrar(&Evento {
                canal: TELEGRAM.to_string(),
                correlacao: "garra-setup-0000000000000001".to_string(),
                chat: "chat-42".to_string(),
                fase,
            })
            .expect("evento em ordem");
    }
    assert_eq!(
        desfecho_de_prova(&prova, None, false),
        Desfecho::RespostaSemCorrelacao
    );
}

#[test]
fn evidencia_serializada_nao_carrega_texto_da_conversa() {
    // Diagnostico exportavel: so identificadores opacos e metadados. Nada de
    // token, conteudo da mensagem ou identificador pessoal.
    let ev = evidencia(Desfecho::Entregue {
        eco_do_id: Some("garra-setup-0000000000000001".to_string()),
        resposta_vazia: false,
    });
    let json = serde_json::to_value(&ev).expect("serializa");
    let objetos = json.as_object().expect("objeto");
    let mut chaves: Vec<&str> = objetos.keys().map(|k| k.as_str()).collect();
    chaves.sort_unstable();
    assert_eq!(
        chaves,
        vec![
            "backend",
            "canal",
            "chat",
            "coletada_em",
            "desfecho",
            "id_teste",
            "instalacao",
            "revisao_config",
            "versao_programa",
        ]
    );
    let bruto = json.to_string();
    assert!(!bruto.contains("token"));
    assert!(!bruto.contains("mensagem"));
}

// ---- #2092 / #2199 item 1: o chat autorizado vem do vinculo do canal ------
//
// A revisao da #2199 apontou a circularidade: `contexto_para_teste` recebia o
// chat da mesma webview que mandava a evidencia, entao `ChatDiferente` nunca
// disparava no caminho ligado. Aqui o contexto e derivado da `Situacao` do
// canal (`instalacao::canais`), que so tem vinculo depois do pareamento real.

use crate::instalacao::canais::{Situacao, WHATSAPP};
use crate::setup::Intencao;
use crate::setup::escolhas::{Destino, Escolhas};

fn destino() -> Destino {
    let raiz = std::env::temp_dir().join(format!("garra-vinculo-{}", std::process::id()));
    Destino::novo(raiz.join("prog"), raiz.join("dados"), raiz.join("modelos"))
        .expect("destino de teste valido")
}

fn escolhas_com(canal: Canal) -> Escolhas {
    let mut e = Escolhas::nova(Intencao::Instalar, destino());
    e.canal = canal;
    e
}

fn situacao_whatsapp_conectada(numero: &str) -> Situacao {
    let mut sit = Situacao::escolhido(WHATSAPP);
    assert!(sit.conectar(numero), "vinculo do numero tem de valer");
    sit
}

#[test]
fn chat_autorizado_vem_do_vinculo_do_canal() {
    let sit = situacao_whatsapp_conectada("5531999998888");
    let ctx = contexto_para_teste_do_vinculo(
        &escolhas_com(Canal::Whatsapp),
        &sit,
        "inst-1",
        "0.6.0",
        1_000,
    )
    .expect("vinculo fechado vale como fonte do chat");
    assert_eq!(ctx.chat, "5531999998888");
    assert_eq!(ctx.canal, Canal::Whatsapp);
    assert_eq!(ctx.versao_programa, "0.6.0");
}

#[test]
fn canal_escolhido_sem_vinculo_nao_produz_contexto() {
    let sit = Situacao::escolhido(WHATSAPP);
    assert_eq!(
        contexto_para_teste_do_vinculo(
            &escolhas_com(Canal::Whatsapp),
            &sit,
            "inst-1",
            "0.6.0",
            1_000
        ),
        Err(Recusa::SemVinculo)
    );
}

#[test]
fn vinculo_de_outro_canal_nao_produz_contexto() {
    let sit = situacao_whatsapp_conectada("5531999998888");
    assert_eq!(
        contexto_para_teste_do_vinculo(
            &escolhas_com(Canal::Telegram),
            &sit,
            "inst-1",
            "0.6.0",
            1_000
        ),
        Err(Recusa::VinculoDeOutroCanal {
            esperado: Canal::Telegram,
            recebido: WHATSAPP.to_string(),
        })
    );
}

#[test]
fn sem_canal_escolhido_nao_produz_contexto() {
    let sit = situacao_whatsapp_conectada("5531999998888");
    assert_eq!(
        contexto_para_teste_do_vinculo(
            &escolhas_com(Canal::Nenhum),
            &sit,
            "inst-1",
            "0.6.0",
            1_000
        ),
        Err(Recusa::SemCanal)
    );
}

#[test]
fn resposta_em_outro_chat_do_vinculo_e_recusada() {
    // `ChatDiferente` alcancavel no caminho ligado: o contexto vem do vinculo,
    // nao do chamador, e a evidencia que responde em outro chat nao conclui.
    let sit = situacao_whatsapp_conectada("5531999998888");
    let ctx = contexto_para_teste_do_vinculo(
        &escolhas_com(Canal::Whatsapp),
        &sit,
        "inst-1",
        "0.6.0",
        1_000,
    )
    .expect("vinculo vale");
    let mut ev = evidencia(Desfecho::Entregue {
        eco_do_id: Some("garra-setup-0000000000000001".to_string()),
        resposta_vazia: false,
    });
    ev.canal = Canal::Whatsapp;
    ev.chat = "5531000000000".to_string();
    assert_eq!(
        verificar(&ev, &ctx),
        Err(Recusa::ChatDiferente {
            esperado: "5531999998888".to_string(),
            recebido: "5531000000000".to_string(),
        })
    );
}

// ---------------------------------------------------------------------------
// Contexto a partir do vinculo PERSISTIDO (#2092, item 1 da revisao da #2199)
// ---------------------------------------------------------------------------

fn vinculo_gravado(canal: Canal, chat: &str) -> crate::setup::VinculoGravado {
    crate::setup::VinculoGravado::novo(canal, chat).expect("vinculo de teste valido")
}

#[test]
fn contexto_do_vinculo_persistido_usa_o_chat_do_pareamento() {
    let v = vinculo_gravado(Canal::Whatsapp, "5531999998888");
    let ctx = contexto_para_teste_do_vinculo_gravado(
        &escolhas_com(Canal::Whatsapp),
        &v,
        "inst-1",
        "0.6.0",
        1_000,
    )
    .expect("vinculo persistido vale como fonte do chat");
    assert_eq!(ctx.chat, "5531999998888");
    assert_eq!(ctx.canal, Canal::Whatsapp);
}

#[test]
fn contexto_do_vinculo_persistido_de_ambos_usa_o_canal_do_vinculo() {
    // `Ambos` nao tem vinculo proprio: quem diz o canal e o arquivo.
    let v = vinculo_gravado(Canal::Whatsapp, "5531999998888");
    let ctx = contexto_para_teste_do_vinculo_gravado(
        &escolhas_com(Canal::Ambos),
        &v,
        "inst-1",
        "0.6.0",
        1_000,
    )
    .expect("vinculo de um dos canais de Ambos vale");
    assert_eq!(ctx.canal, Canal::Whatsapp);
    assert_eq!(ctx.chat, "5531999998888");
}

#[test]
fn vinculo_persistido_de_outro_canal_nao_produz_contexto() {
    let v = vinculo_gravado(Canal::Whatsapp, "5531999998888");
    assert_eq!(
        contexto_para_teste_do_vinculo_gravado(
            &escolhas_com(Canal::Telegram),
            &v,
            "inst-1",
            "0.6.0",
            1_000
        ),
        Err(Recusa::VinculoDeOutroCanal {
            esperado: Canal::Telegram,
            recebido: "whatsapp".to_string(),
        })
    );
}

#[test]
fn vinculo_persistido_de_canal_pulado_nao_produz_contexto() {
    let v = vinculo_gravado(Canal::Whatsapp, "5531999998888");
    assert_eq!(
        contexto_para_teste_do_vinculo_gravado(
            &escolhas_com(Canal::Nenhum),
            &v,
            "inst-1",
            "0.6.0",
            1_000
        ),
        Err(Recusa::SemCanal)
    );
}
