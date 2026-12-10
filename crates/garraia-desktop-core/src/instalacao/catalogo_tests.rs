//! Testes do catálogo de modelos do provedor escolhido (#2089, S06).
//!
//! Sem rede: os envelopes abaixo são os que OpenAI/Anthropic (`data[].id`) e
//! OpenRouter (`data[].pricing` por token) devolvem. O catálogo só pode
//! oferecer o que veio do provedor consultado, não pode inventar capacidade
//! nem preço ausente, e não pode esconder modelo indisponível atrás de busca.

use super::catalogo::*;
use super::provedor_online::Provedor;

const OPENAI: &str = r#"{"data":[{"id":"gpt-5.2"},{"id":"gpt-5.2-mini"}]}"#;

const OPENROUTER: &str = r#"{"data":[
  {"id":"anthropic/claude-sonnet-4.5",
   "architecture":{"input_modalities":["text","image"]},
   "pricing":{"prompt":"0.000003","completion":"0.000015"}},
  {"id":"openai/gpt-5.2",
   "architecture":{"input_modalities":["text"]},
   "pricing":{"prompt":"0.0000025","completion":"0.00001"}}
]}"#;

const ANTHROPIC: &str = r#"{"data":[{"id":"claude-sonnet-4-5"},{"id":"claude-haiku-4-5"}]}"#;

fn ids<'a>(modelos: &'a [&'a ModeloCatalogo]) -> Vec<&'a str> {
    modelos.iter().map(|m| m.id.as_str()).collect()
}

fn todos(modelos: &[ModeloCatalogo]) -> Vec<&str> {
    modelos.iter().map(|m| m.id.as_str()).collect()
}

#[test]
fn openai_devolve_so_os_ids_do_envelope_com_capacidade_minima() {
    let c = interpretar(Provedor::OpenAi, 200, OPENAI).expect("envelope valido");
    assert_eq!(todos(&c), vec!["gpt-5.2", "gpt-5.2-mini"]);
    assert!(
        c.iter()
            .all(|m| m.provedor == Provedor::OpenAi && m.disponivel)
    );
    // Capacidade não anunciada não é inventada: nada de Visão por suposição.
    assert!(c.iter().all(|m| m.capacidades == vec![Capacidade::Texto]));
    // Provedor sem preço no envelope não ganha preço zero.
    assert!(c.iter().all(|m| m.preco.is_none()));
}

#[test]
fn anthropic_usa_o_mesmo_formato_data_id() {
    let c = interpretar(Provedor::Claude, 200, ANTHROPIC).expect("envelope valido");
    assert_eq!(todos(&c), vec!["claude-sonnet-4-5", "claude-haiku-4-5"]);
}

#[test]
fn openrouter_converte_preco_por_token_para_por_milhao() {
    let c = interpretar(Provedor::OpenRouter, 200, OPENROUTER).expect("envelope valido");
    let claude = escolher(&c, "anthropic/claude-sonnet-4.5").expect("existe");
    let preco = claude.preco.expect("preco presente no envelope");
    assert!((preco.entrada_por_milhao - 3.0).abs() < 1e-9);
    assert!((preco.saida_por_milhao - 15.0).abs() < 1e-9);
    assert!(claude.capacidades.contains(&Capacidade::Visao));
}

#[test]
fn preco_ausente_ou_invalido_fica_none_e_nao_zero() {
    for corpo in [
        r#"{"data":[{"id":"x"}]}"#,
        r#"{"data":[{"id":"x","pricing":{"prompt":"a","completion":"b"}}]}"#,
        r#"{"data":[{"id":"x","pricing":{"prompt":"-1","completion":"0"}}]}"#,
    ] {
        let c = interpretar(Provedor::OpenRouter, 200, corpo).expect("envelope valido");
        assert!(c[0].preco.is_none(), "corpo {corpo} nao pode virar preco 0");
    }
}

#[test]
fn envelope_recusado_nao_vira_catalogo_vazio_silencioso() {
    assert!(matches!(
        interpretar(Provedor::OpenAi, 401, r#"{"error":"invalid_api_key"}"#),
        Err(ErroCatalogo::Resposta(401))
    ));
    assert!(matches!(
        interpretar(Provedor::OpenAi, 200, "nao e json"),
        Err(ErroCatalogo::EnvelopeInvalido)
    ));
    // Envelope válido sem nenhum modelo: lista vazia, sem inventar entrada.
    let vazio = interpretar(Provedor::OpenAi, 200, r#"{"data":[]}"#).expect("valido");
    assert!(vazio.is_empty());
}

#[test]
fn busca_ignora_caixa_filtra_indisponivel_e_nao_esconde_resultado() {
    let mut c = interpretar(Provedor::OpenAi, 200, OPENAI).expect("envelope valido");
    c[1].disponivel = false;

    assert_eq!(ids(&buscar(&c, "GPT")), vec!["gpt-5.2"]);
    assert_eq!(ids(&buscar(&c, "mini")), Vec::<&str>::new());
    // Termo vazio oferece só o que está disponível.
    assert_eq!(ids(&buscar(&c, "")), vec!["gpt-5.2"]);
    // Termo sem correspondência devolve vazio, não o catálogo inteiro.
    assert!(buscar(&c, "zzz").is_empty());
}

#[test]
fn escolher_exige_id_exato_do_catalogo_e_recusa_indisponivel() {
    let mut c = interpretar(Provedor::OpenAi, 200, OPENAI).expect("envelope valido");
    assert_eq!(
        escolher(&c, " gpt-5.2 ").expect("trim aceito").id,
        "gpt-5.2"
    );

    c[1].disponivel = false;
    assert!(matches!(
        escolher(&c, "gpt-5.2-mini"),
        Err(ErroCatalogo::Indisponivel(_))
    ));
    assert!(matches!(
        escolher(&c, "gpt-5.2-pro"),
        Err(ErroCatalogo::ForaDoCatalogo(_))
    ));
}

#[test]
fn modelo_escolhido_tem_de_ser_do_mesmo_provedor_consultado() {
    let c = interpretar(Provedor::OpenRouter, 200, OPENROUTER).expect("envelope valido");
    // Entradas herdadas de outro provedor no id continuam sendo da consulta
    // feita (OpenRouter agrega); o que não pode é trocar o rótulo.
    assert!(c.iter().all(|m| m.provedor == Provedor::OpenRouter));
    let escolhido = escolher(&c, "openai/gpt-5.2").expect("existe");
    assert_eq!(escolhido.provedor, Provedor::OpenRouter);
}
