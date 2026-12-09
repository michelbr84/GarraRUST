//! Testes da requisição de prova do modelo escolhido (#2089, S06).
//!
//! A casca executa o HTTP; aqui prova-se que a requisição leva o **endpoint,
//! os cabeçalhos e o corpo do provedor certo**, que a chave não vaza para o
//! corpo/log e que a resposta da Anthropic (formato próprio) é classificada
//! com o mesmo rigor da OpenAI: só resposta completa do modelo escolhido conta.

use super::provedor_online::{Escolha, FalhaProvedor, Provedor};
use super::provedor_requisicao::*;

fn escolha(provedor: Provedor, modelo: &str) -> Escolha {
    Escolha {
        provedor,
        modelo: modelo.to_owned(),
    }
}

// ---------------------------------------------------------------------------
// Endpoint, cabeçalhos e corpo por provedor
// ---------------------------------------------------------------------------

#[test]
fn openai_usa_chat_completions_com_bearer() {
    let r = requisicao_de_teste(&escolha(Provedor::OpenAi, "gpt-4.1-mini"), "sk-teste")
        .expect("openai por api aceita chave");
    assert_eq!(r.url, "https://api.openai.com/v1/chat/completions");
    assert_eq!(r.cabecalho("authorization"), Some("Bearer sk-teste"));
    assert!(r.corpo.contains("\"model\":\"gpt-4.1-mini\""));
    assert!(r.corpo.contains("\"stream\":false"));
}

#[test]
fn openrouter_usa_o_endpoint_dele_e_nao_o_da_openai() {
    let r = requisicao_de_teste(
        &escolha(Provedor::OpenRouter, "openai/gpt-4.1-mini"),
        "sk-or-1",
    )
    .expect("openrouter por chave aceita");
    assert_eq!(r.url, "https://openrouter.ai/api/v1/chat/completions");
    assert_eq!(r.cabecalho("authorization"), Some("Bearer sk-or-1"));
}

#[test]
fn claude_usa_messages_com_x_api_key_e_versao() {
    let r = requisicao_de_teste(&escolha(Provedor::Claude, "claude-sonnet-4-5"), "sk-ant-1")
        .expect("claude por api aceita");
    assert_eq!(r.url, "https://api.anthropic.com/v1/messages");
    assert_eq!(r.cabecalho("x-api-key"), Some("sk-ant-1"));
    assert_eq!(r.cabecalho("anthropic-version"), Some("2023-06-01"));
    // Anthropic exige max_tokens no corpo.
    assert!(r.corpo.contains("\"max_tokens\":"));
    assert!(!r.corpo.contains("\"stream\":false"));
}

#[test]
fn chatgpt_login_nao_vira_chave_de_api() {
    let erro = requisicao_de_teste(&escolha(Provedor::ChatGpt, "gpt-5.1"), "sk-teste");
    assert_eq!(erro.err(), Some(ErroRequisicao::ExigeLoginNoNavegador));
}

// ---------------------------------------------------------------------------
// Segredo e recusa antes de gastar chamada
// ---------------------------------------------------------------------------

#[test]
fn chave_nao_aparece_no_corpo_nem_no_debug() {
    let r = requisicao_de_teste(&escolha(Provedor::OpenAi, "gpt-4.1-mini"), "sk-segredo-123")
        .expect("aceita");
    assert!(!r.corpo.contains("sk-segredo-123"));
    let depuracao = format!("{r:?}");
    assert!(
        !depuracao.contains("sk-segredo-123"),
        "Debug da requisicao vazou a chave: {depuracao}"
    );
}

#[test]
fn chave_vazia_recusa_antes_da_chamada() {
    let erro = requisicao_de_teste(&escolha(Provedor::OpenAi, "gpt-4.1-mini"), "   ");
    assert_eq!(erro.err(), Some(ErroRequisicao::SemChave));
}

// ---------------------------------------------------------------------------
// Resposta da Anthropic (formato próprio) classificada com rigor
// ---------------------------------------------------------------------------

fn anthropic_ok(conteudo: &str) -> String {
    format!(
        r#"{{"model":"claude-sonnet-4-5","content":[{{"type":"text","text":"{conteudo}"}}],"stop_reason":"end_turn"}}"#
    )
}

#[test]
fn anthropic_resposta_completa_valida() {
    let corpo = anthropic_ok("ok");
    let ok = verificar_resposta_anthropic(
        &escolha(Provedor::Claude, "claude-sonnet-4-5"),
        "claude-sonnet-4-5",
        200,
        &corpo,
    )
    .expect("resposta completa valida");
    assert_eq!(ok.provedor, Provedor::Claude);
    assert_eq!(ok.modelo, "claude-sonnet-4-5");
    assert_eq!(ok.conteudo, "ok");
}

#[test]
fn anthropic_max_tokens_e_stream_interrompido() {
    let corpo = r#"{"model":"claude-sonnet-4-5","content":[{"type":"text","text":"Ola"}],"stop_reason":"max_tokens"}"#;
    assert_eq!(
        verificar_resposta_anthropic(
            &escolha(Provedor::Claude, "claude-sonnet-4-5"),
            "claude-sonnet-4-5",
            200,
            corpo
        ),
        Err(FalhaProvedor::StreamInterrompido)
    );
}

#[test]
fn anthropic_modelo_diferente_e_fallback_oculto() {
    let corpo = anthropic_ok("ok");
    assert_eq!(
        verificar_resposta_anthropic(
            &escolha(Provedor::Claude, "claude-sonnet-4-5"),
            "claude-haiku-4-5",
            200,
            &corpo
        ),
        Err(FalhaProvedor::FallbackOculto)
    );
}

#[test]
fn anthropic_erros_http_classificados() {
    let corpo = anthropic_ok("ok");
    let e = |status| {
        verificar_resposta_anthropic(
            &escolha(Provedor::Claude, "claude-sonnet-4-5"),
            "claude-sonnet-4-5",
            status,
            &corpo,
        )
    };
    assert_eq!(e(401), Err(FalhaProvedor::Autenticacao));
    assert_eq!(e(403), Err(FalhaProvedor::Autenticacao));
    assert_eq!(e(404), Err(FalhaProvedor::SemAcessoAoModelo));
    assert_eq!(e(429), Err(FalhaProvedor::Cota));
    assert_eq!(e(500), Err(FalhaProvedor::Servidor));
}

#[test]
fn anthropic_200_sem_texto_nao_valida() {
    let corpo = r#"{"model":"claude-sonnet-4-5","content":[],"stop_reason":"end_turn"}"#;
    assert_eq!(
        verificar_resposta_anthropic(
            &escolha(Provedor::Claude, "claude-sonnet-4-5"),
            "claude-sonnet-4-5",
            200,
            corpo
        ),
        Err(FalhaProvedor::RespostaVazia)
    );
}
