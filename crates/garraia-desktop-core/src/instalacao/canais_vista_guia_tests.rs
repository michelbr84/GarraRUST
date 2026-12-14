//! Payload da associação do Telegram para a tela do Setup (#2091, S08).
//!
//! O contrato em [`super::canais`] já decide *se* associou (`pulsar`); este
//! módulo prova *o que* a tela recebe: códigos estáveis, o link do `/start` só
//! enquanto a espera vale, o prazo e as tentativas restantes, e o motivo
//! estável quando o código morre. Nada aqui promove a conversa a aprovada.

use super::canais::{Associacao, Bot, Dono, ErroAssociacao, Inicio, ResultadoDaPulsacao, pulsar};
use super::canais_vista::{codigo_de_erro_associacao, guia_da_associacao};

const BOT_ID: i64 = 4242;
const CODIGO: &str = "k7Qp2x9Zasese-teste_01";
const T0: u64 = 1_000;

fn bot() -> Bot {
    Bot {
        id: BOT_ID,
        usuario: "garra_teste_bot".to_owned(),
    }
}

fn associacao() -> Associacao {
    Associacao::aguardar(bot(), CODIGO, T0).unwrap()
}

fn inicio(update_id: i64, codigo: &str, usuario_id: i64) -> Inicio {
    Inicio {
        update_id,
        codigo: codigo.to_owned(),
        usuario_id,
        chat_id: usuario_id,
        chat_privado: true,
        remetente_e_bot: false,
    }
}

#[test]
fn espera_aberta_mostra_o_link_do_start_com_o_codigo_e_o_prazo() {
    let assoc = associacao();
    let guia = guia_da_associacao(&assoc, ResultadoDaPulsacao::Aguardando, T0 + 5);

    assert_eq!(guia.estado, "aguardando");
    assert_eq!(
        guia.link.as_deref(),
        Some("https://t.me/garra_teste_bot?start=k7Qp2x9Zasese-teste_01")
    );
    assert_eq!(guia.expira_em, Some(T0 + 600));
    assert_eq!(guia.tentativas_restantes, Some(5));
    assert_eq!(guia.motivo, None);
}

#[test]
fn associado_deixa_de_oferecer_o_link_e_nao_promove_a_conversa_aprovada() {
    let mut assoc = associacao();
    let certo = inicio(11, CODIGO, 7001);
    let resultado = pulsar(&mut assoc, std::slice::from_ref(&certo), T0 + 5);
    assert_eq!(
        resultado,
        ResultadoDaPulsacao::Associado(Dono {
            usuario_id: 7001,
            chat_id: 7001
        })
    );

    let guia = guia_da_associacao(&assoc, resultado, T0 + 5);
    assert_eq!(guia.estado, "associado");
    // O código já cumpriu o papel: a tela não deve reabrir o link nem
    // continuar contando prazo.
    assert!(guia.link.is_none());
    assert!(guia.expira_em.is_none());
    assert!(guia.tentativas_restantes.is_none());
    assert_eq!(guia.motivo, None);

    // Associar o bot ao dono é "conectado"; "conversa aprovada" é o S09 e
    // exige a resposta real — a vista não antecipa esse estado.
    let json = serde_json::to_string(&guia).unwrap();
    assert!(!json.contains("conversa_aprovada"));
    assert!(!json.contains("aprovada"));
}

#[test]
fn codigo_expirado_encerra_a_espera_com_motivo_estavel_sem_link() {
    let assoc = associacao();
    let guia = guia_da_associacao(
        &assoc,
        ResultadoDaPulsacao::Encerrada(ErroAssociacao::Expirado),
        T0 + 601,
    );

    assert_eq!(guia.estado, "encerrada");
    assert_eq!(guia.motivo, Some("expirado"));
    assert!(guia.link.is_none());
}

#[test]
fn tentativas_esgotadas_encerram_com_motivo_proprio() {
    let assoc = associacao();
    let guia = guia_da_associacao(
        &assoc,
        ResultadoDaPulsacao::Encerrada(ErroAssociacao::Esgotado),
        T0 + 5,
    );
    assert_eq!(guia.estado, "encerrada");
    assert_eq!(guia.motivo, Some("esgotado"));
}

#[test]
fn resultado_aguardando_com_prazo_vencido_nao_reabre_o_link_morto() {
    // Uma tela que ainda segura o resultado antigo não pode oferecer um
    // código que já expirou: o relógio desta rodada manda.
    let assoc = associacao();
    let guia = guia_da_associacao(&assoc, ResultadoDaPulsacao::Aguardando, T0 + 600);
    assert_eq!(guia.estado, "encerrada");
    assert_eq!(guia.motivo, Some("expirado"));
    assert!(guia.link.is_none());
}

#[test]
fn dono_ja_associado_nunca_reaparece_como_aguardando() {
    // Se a associação já tem dono, o código não vale mais para mais ninguém.
    let mut assoc = associacao();
    assoc
        .registrar_start(&inicio(11, CODIGO, 7001), T0 + 1)
        .unwrap();
    let guia = guia_da_associacao(&assoc, ResultadoDaPulsacao::Aguardando, T0 + 2);
    assert_eq!(guia.estado, "associado");
    assert!(guia.link.is_none());
}

#[test]
fn codigos_de_erro_sao_estaveis_e_snake_case() {
    assert_eq!(
        codigo_de_erro_associacao(ErroAssociacao::CodigoFraco),
        "codigo_fraco"
    );
    assert_eq!(
        codigo_de_erro_associacao(ErroAssociacao::CodigoDivergente),
        "codigo_divergente"
    );
    assert_eq!(
        codigo_de_erro_associacao(ErroAssociacao::ChatNaoPrivado),
        "chat_nao_privado"
    );
    assert_eq!(
        codigo_de_erro_associacao(ErroAssociacao::RemetenteBot),
        "remetente_bot"
    );
    assert_eq!(
        codigo_de_erro_associacao(ErroAssociacao::JaAssociado),
        "ja_associado"
    );
    assert_eq!(
        codigo_de_erro_associacao(ErroAssociacao::Expirado),
        "expirado"
    );
    assert_eq!(
        codigo_de_erro_associacao(ErroAssociacao::Esgotado),
        "esgotado"
    );
}

#[test]
fn json_omite_campos_ausentes_e_usa_nomes_estaveis() {
    let assoc = associacao();
    let json = serde_json::to_value(guia_da_associacao(
        &assoc,
        ResultadoDaPulsacao::Encerrada(ErroAssociacao::Expirado),
        T0 + 601,
    ))
    .unwrap();
    assert_eq!(json["estado"], "encerrada");
    assert_eq!(json["motivo"], "expirado");
    assert!(json.get("link").is_none());
    assert!(json.get("expira_em").is_none());
    assert!(json.get("tentativas_restantes").is_none());

    let json = serde_json::to_value(guia_da_associacao(
        &assoc,
        ResultadoDaPulsacao::Aguardando,
        T0 + 5,
    ))
    .unwrap();
    assert_eq!(json["estado"], "aguardando");
    assert_eq!(json["expira_em"], T0 + 600);
    assert_eq!(json["tentativas_restantes"], 5);
    assert!(json.get("motivo").is_none());
}

/// Regressão da revisão do #2238: prazo e dono eram conferidos na associação
/// viva, mas o teto de tentativas não. Com um `Aguardando` antigo na mão, a
/// tela recebia espera aberta, `tentativas_restantes: 0` e o link de um código
/// que `registrar_start` já recusa sem comparar.
#[test]
fn resultado_aguardando_com_tentativas_esgotadas_nao_reabre_o_link_morto() {
    let mut assoc = associacao();
    for update_id in 0..5 {
        let _ = assoc.registrar_start(&inicio(update_id, "codigo-errado-0123456", 7001), T0 + 1);
    }
    assert_eq!(assoc.tentativas_restantes(), 0);
    assert!(assoc.dono().is_none());

    let guia = guia_da_associacao(&assoc, ResultadoDaPulsacao::Aguardando, T0 + 2);
    assert_eq!(guia.estado, "encerrada");
    assert_eq!(guia.motivo, Some("esgotado"));
    assert!(guia.link.is_none());
    assert_eq!(guia.tentativas_restantes, None);
}

#[test]
fn resultado_associado_antigo_nunca_traz_o_link() {
    // O resultado diz "associado" e a associação em mãos ainda não tem dono
    // (a tela segurou o resultado de outra rodada): o estado é o do
    // resultado, e o link com o código não acompanha.
    let assoc = associacao();
    let guia = guia_da_associacao(
        &assoc,
        ResultadoDaPulsacao::Associado(Dono {
            usuario_id: 7001,
            chat_id: 7001,
        }),
        T0 + 5,
    );
    assert_eq!(guia.estado, "associado");
    assert!(guia.link.is_none());
    assert_eq!(guia.expira_em, None);
    assert_eq!(guia.tentativas_restantes, None);
}

#[test]
fn debug_do_guia_nao_imprime_o_codigo_do_link() {
    // `Associacao` e `Inicio` redigem o código no `Debug`; o guia carrega o
    // mesmo código dentro do link e não pode ser a camada que o imprime.
    let assoc = associacao();
    let guia = guia_da_associacao(&assoc, ResultadoDaPulsacao::Aguardando, T0 + 5);
    assert!(guia.link.as_deref().is_some_and(|l| l.contains(CODIGO)));
    let texto = format!("{guia:?}");
    assert!(!texto.contains(CODIGO), "codigo no Debug: {texto}");
    assert!(texto.contains("aguardando"), "{texto}");
    assert!(texto.contains("<redigido>"), "{texto}");
    // Sem link não há o que redigir.
    let fim = guia_da_associacao(
        &assoc,
        ResultadoDaPulsacao::Encerrada(ErroAssociacao::Expirado),
        T0 + 5,
    );
    assert!(format!("{fim:?}").contains("link: None"));
}
