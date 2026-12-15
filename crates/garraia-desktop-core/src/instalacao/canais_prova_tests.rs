//! Testes do contrato de canais do Setup (#2091, S08): prova de conversa,
//! estado por canal e resumo.
//!
//! O que se prova aqui é que "conectado" não é "conversa aprovada", e que só
//! a prova do próprio canal e do chat vinculado aprova.

use super::canais::*;
use super::canais_tests::{CODIGO, T0, associacao, inicio};

// ---------------------------------------------------------------------------
// Prova de conversa
// ---------------------------------------------------------------------------

fn evento(canal: &str, correlacao: &str, chat: &str, fase: Fase) -> Evento {
    Evento {
        canal: canal.to_owned(),
        correlacao: correlacao.to_owned(),
        chat: chat.to_owned(),
        fase,
    }
}

fn tg(correlacao: &str, chat: &str, fase: Fase) -> Evento {
    evento(TELEGRAM, correlacao, chat, fase)
}

fn prova_fechada(canal: &str, chat: &str) -> Prova {
    let mut prova = Prova::abrir(canal, "t-1", chat).unwrap();
    for fase in [Fase::Recebida, Fase::Processada, Fase::Respondida] {
        prova.registrar(&evento(canal, "t-1", chat, fase)).unwrap();
    }
    prova
}

#[test]
fn prova_sem_canal_correlacao_ou_chat_nao_abre() {
    assert!(Prova::abrir(" ", "t-1", "1001").is_none());
    assert!(Prova::abrir(TELEGRAM, " ", "1001").is_none());
    assert!(Prova::abrir(TELEGRAM, "t-1", "").is_none());
}

#[test]
fn prova_fecha_com_as_tres_etapas_em_ordem() {
    let mut prova = Prova::abrir(TELEGRAM, "t-1", "1001").unwrap();
    prova.registrar(&tg("t-1", "1001", Fase::Recebida)).unwrap();
    assert!(!prova.aprovada(), "recebida nao e resposta");
    // Espaço em volta do id não impede a prova legítima de fechar.
    prova
        .registrar(&tg(" t-1 ", " 1001\n", Fase::Processada))
        .unwrap();
    assert!(!prova.aprovada(), "processada nao e resposta");
    prova
        .registrar(&tg("t-1", "1001", Fase::Respondida))
        .unwrap();
    assert!(prova.aprovada());
}

#[test]
fn evento_de_outra_conversa_nao_entra_na_prova() {
    let mut prova = Prova::abrir(TELEGRAM, "t-1", "1001").unwrap();
    assert_eq!(
        prova.registrar(&evento(WHATSAPP, "t-1", "1001", Fase::Recebida)),
        Err(Recusa::OutroCanal)
    );
    assert_eq!(
        prova.registrar(&tg("t-2", "1001", Fase::Recebida)),
        Err(Recusa::OutraCorrelacao)
    );
    assert_eq!(
        prova.registrar(&tg("t-1", "2002", Fase::Recebida)),
        Err(Recusa::OutroChat)
    );
    prova.registrar(&tg("t-1", "1001", Fase::Recebida)).unwrap();
    prova
        .registrar(&tg("t-1", "1001", Fase::Processada))
        .unwrap();
    // A resposta foi para outro chat: a conversa de teste não fechou.
    assert_eq!(
        prova.registrar(&tg("t-1", "2002", Fase::Respondida)),
        Err(Recusa::OutroChat)
    );
    assert!(!prova.aprovada());
}

#[test]
fn resposta_sem_recebimento_e_fora_de_ordem() {
    let mut prova = Prova::abrir(TELEGRAM, "t-1", "1001").unwrap();
    assert_eq!(
        prova.registrar(&tg("t-1", "1001", Fase::Respondida)),
        Err(Recusa::ForaDeOrdem)
    );
    prova.registrar(&tg("t-1", "1001", Fase::Recebida)).unwrap();
    assert_eq!(
        prova.registrar(&tg("t-1", "1001", Fase::Respondida)),
        Err(Recusa::ForaDeOrdem)
    );
    assert_eq!(
        prova.registrar(&tg("t-1", "1001", Fase::Recebida)),
        Err(Recusa::Duplicado)
    );
    assert!(!prova.aprovada());
}

#[test]
fn evento_depois_da_prova_fechada_e_duplicado() {
    let mut prova = prova_fechada(TELEGRAM, "1001");
    assert_eq!(
        prova.registrar(&tg("t-1", "1001", Fase::Respondida)),
        Err(Recusa::Duplicado)
    );
    assert!(prova.aprovada());
}

// ---------------------------------------------------------------------------
// Estado e resumo
// ---------------------------------------------------------------------------

#[test]
fn conectado_nao_e_conversa_aprovada() {
    let mut canal = Situacao::escolhido(WHATSAPP);
    assert_eq!(canal.estado(), Estado::Pendente);
    assert!(canal.conectar("1001"));
    assert_eq!(canal.estado(), Estado::Conectado);

    let mut incompleta = Prova::abrir(WHATSAPP, "t-1", "1001").unwrap();
    incompleta
        .registrar(&evento(WHATSAPP, "t-1", "1001", Fase::Recebida))
        .unwrap();
    assert!(!canal.aprovar(&incompleta));
    assert_eq!(canal.estado(), Estado::Conectado);

    assert!(canal.aprovar(&prova_fechada(WHATSAPP, "1001")));
    assert_eq!(canal.estado(), Estado::ConversaAprovada);
}

#[test]
fn prova_de_outro_canal_ou_chat_nao_aprova() {
    // A conversa que fechou no Telegram não prova nada sobre o WhatsApp.
    let mut whatsapp = Situacao::escolhido(WHATSAPP);
    assert!(whatsapp.conectar("1001"));
    assert!(!whatsapp.aprovar(&prova_fechada(TELEGRAM, "1001")));
    assert_eq!(whatsapp.estado(), Estado::Conectado);

    // Nem a conversa de outro chat do mesmo canal.
    assert!(!whatsapp.aprovar(&prova_fechada(WHATSAPP, "2002")));
    assert_eq!(whatsapp.estado(), Estado::Conectado);
}

#[test]
fn prova_nao_aprova_canal_sem_vinculo() {
    let mut pendente = Situacao::escolhido(WHATSAPP);
    assert!(!pendente.aprovar(&prova_fechada(WHATSAPP, "1001")));
    assert_eq!(pendente.estado(), Estado::Pendente);
    // A prova apresentada antes do vínculo não fica guardada para depois.
    assert!(pendente.conectar("1001"));
    assert_eq!(pendente.estado(), Estado::Conectado);

    let mut pulado = Situacao::pulado(WHATSAPP);
    assert!(!pulado.conectar("1001"), "canal pulado nao conecta");
    assert!(!pulado.aprovar(&prova_fechada(WHATSAPP, "1001")));
    assert_eq!(pulado.estado(), Estado::NaoConfigurado);

    let mut sem_chat = Situacao::escolhido(WHATSAPP);
    assert!(!sem_chat.conectar("  "), "vinculo sem chat nao existe");
    assert_eq!(sem_chat.estado(), Estado::Pendente);
}

#[test]
fn telegram_so_conecta_com_dono_associado() {
    let mut associacao = associacao();
    let mut telegram = Situacao::escolhido(TELEGRAM);
    assert!(!telegram.conectar_dono(&associacao), "bot nao iniciado");
    assert_eq!(telegram.estado(), Estado::Pendente);

    associacao
        .registrar_start(&inicio(CODIGO, 1001), T0)
        .unwrap();
    assert!(telegram.conectar_dono(&associacao));
    assert_eq!(telegram.estado(), Estado::Conectado);
    // O vínculo é o chat do dono: só a conversa dele aprova.
    assert!(!telegram.aprovar(&prova_fechada(TELEGRAM, "2002")));
    assert!(telegram.aprovar(&prova_fechada(TELEGRAM, "1001")));
}

#[test]
fn telegram_nao_conecta_sem_passar_pela_associacao() {
    // Um chat qualquer não vira vínculo do Telegram, e o dono do Telegram não
    // vira vínculo de outro canal.
    let mut telegram = Situacao::escolhido(TELEGRAM);
    assert!(!telegram.conectar("1001"));
    assert_eq!(telegram.estado(), Estado::Pendente);

    let mut associacao = associacao();
    associacao
        .registrar_start(&inicio(CODIGO, 1001), T0)
        .unwrap();
    let mut whatsapp = Situacao::escolhido(WHATSAPP);
    assert!(!whatsapp.conectar_dono(&associacao));
    assert_eq!(whatsapp.estado(), Estado::Pendente);
}

#[test]
fn refazer_o_teste_preserva_o_vinculo_e_desconectar_derruba_tudo() {
    let mut canal = Situacao::escolhido(WHATSAPP);
    assert!(canal.conectar("1001"));
    assert!(canal.aprovar(&prova_fechada(WHATSAPP, "1001")));

    canal.refazer_teste();
    assert_eq!(canal.estado(), Estado::Conectado);

    assert!(canal.aprovar(&prova_fechada(WHATSAPP, "1001")));
    canal.desconectar();
    assert_eq!(canal.estado(), Estado::Pendente);
    // Reconectar não ressuscita a prova antiga.
    assert!(canal.conectar("1001"));
    assert_eq!(canal.estado(), Estado::Conectado);
}

#[test]
fn trocar_o_chat_vinculado_derruba_a_prova() {
    let mut canal = Situacao::escolhido(WHATSAPP);
    assert!(canal.conectar("1001"));
    assert!(canal.aprovar(&prova_fechada(WHATSAPP, "1001")));
    // Repetir o mesmo vínculo não invalida nada.
    assert!(canal.conectar("1001"));
    assert_eq!(canal.estado(), Estado::ConversaAprovada);
    // Outro chat, outra conversa a provar.
    assert!(canal.conectar("2002"));
    assert_eq!(canal.estado(), Estado::Conectado);
}

#[test]
fn resumo_distingue_pulado_pendente_e_aprovado() {
    let so_local = Resumo::de(&[Situacao::pulado(TELEGRAM), Situacao::pulado(WHATSAPP)]);
    assert!(so_local.so_chat_local());
    assert!(!so_local.tem_pendencia(), "pulado nao e pendencia");

    let mut whatsapp = Situacao::escolhido(WHATSAPP);
    assert!(whatsapp.conectar("1001"));
    let resumo = Resumo::de(&[Situacao::pulado(TELEGRAM), whatsapp.clone()]);
    assert_eq!(resumo.estado(WHATSAPP), Estado::Conectado);
    assert_eq!(resumo.estado(TELEGRAM), Estado::NaoConfigurado);
    assert!(!resumo.so_chat_local());
    assert!(resumo.tem_pendencia(), "conectado sem conversa e pendencia");

    assert!(whatsapp.aprovar(&prova_fechada(WHATSAPP, "1001")));
    let resumo = Resumo::de(&[Situacao::escolhido(TELEGRAM), whatsapp.clone()]);
    assert!(
        resumo.tem_pendencia(),
        "o Telegram escolhido segue pendente"
    );
    let resumo = Resumo::de(&[Situacao::pulado(TELEGRAM), whatsapp]);
    assert!(!resumo.tem_pendencia());
}

#[test]
fn resumo_conta_o_canal_extra_do_picker() {
    // Só o canal extra foi escolhido: não é "só chat local", e ele pendente
    // segura a conclusão.
    let resumo = Resumo::de(&[
        Situacao::pulado(WHATSAPP),
        Situacao::pulado(WHATSAPP),
        Situacao::escolhido("discord"),
    ]);
    assert_eq!(resumo.estado("discord"), Estado::Pendente);
    assert!(!resumo.so_chat_local());
    assert!(resumo.tem_pendencia());
    assert_eq!(resumo.estado("slack"), Estado::NaoConfigurado);
}

// ---------------------------------------------------------------------------
// Executor
// ---------------------------------------------------------------------------

#[test]
fn garra_cloud_nao_sobe_ponte_local() {
    assert!(inicia_ponte_local(Executor::Local));
    assert!(!inicia_ponte_local(Executor::Nuvem));
}

// ---------------------------------------------------------------------------
// Vínculo persistido (#2092, item 1 da revisão da #2199)
// ---------------------------------------------------------------------------

#[test]
fn de_vinculo_reconstroi_o_chat_do_pareamento() {
    let sit = Situacao::de_vinculo(WHATSAPP, "5531999998888").expect("pareamento vale");
    assert_eq!(sit.canal(), WHATSAPP);
    assert_eq!(sit.chat_vinculado(), Some("5531999998888"));
    assert_eq!(sit.estado(), Estado::Conectado);
}

#[test]
fn de_vinculo_aceita_o_dono_do_telegram() {
    // O vínculo do Telegram é o dono verificado; o arquivo persistido não
    // passa pela tela nem pelo `conectar` (que é só do WhatsApp).
    let sit = Situacao::de_vinculo(TELEGRAM, "123456789").expect("dono persistido vale");
    assert_eq!(sit.canal(), TELEGRAM);
    assert_eq!(sit.chat_vinculado(), Some("123456789"));
    assert_eq!(sit.estado(), Estado::Conectado);
}

#[test]
fn de_vinculo_recusa_canal_desconhecido_ou_chat_vazio() {
    for canal in ["", " ", "discord", "chat_local"] {
        assert!(
            Situacao::de_vinculo(canal, "5531999998888").is_none(),
            "{canal:?} nao tem vinculo"
        );
    }
    for chat in ["", "   "] {
        assert!(
            Situacao::de_vinculo(WHATSAPP, chat).is_none(),
            "chat vazio nao e vinculo"
        );
    }
}
