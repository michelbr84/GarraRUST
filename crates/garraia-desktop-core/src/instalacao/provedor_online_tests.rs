//! Testes do contrato de provedores online (#2089, S06).
//!
//! O HTTP/OAuth é da casca. Aqui prova-se: quais métodos cada provedor pode
//! oferecer, que autenticação ≠ acesso ao modelo ≠ inferência, e que só uma
//! resposta **completa do provedor/modelo escolhidos** valida o passo —
//! primeiro token, `200` ou chave com formato válido não bastam.

use super::provedor_online::*;

// ---------------------------------------------------------------------------
// Métodos oferecidos por provedor
// ---------------------------------------------------------------------------

#[test]
fn chatgpt_usa_o_login_oficial_e_nao_api_key() {
    assert_eq!(metodos(Provedor::ChatGpt), vec![Metodo::NavegadorOficial]);
}

#[test]
fn claude_so_oferece_api_enquanto_login_oficial_nao_existir() {
    // Claude.ai dentro do Garra permanece indisponível; nada de cookie do
    // Claude Code.
    assert_eq!(metodos(Provedor::Claude), vec![Metodo::ChaveApi]);
    assert_eq!(
        garantir_metodo(Provedor::Claude, Metodo::NavegadorOficial),
        Err(ErroProvedor::MetodoNaoSuportado)
    );
}

#[test]
fn openrouter_oferece_chave_e_navegador_pkce() {
    assert_eq!(
        metodos(Provedor::OpenRouter),
        vec![Metodo::ChaveApi, Metodo::NavegadorOficial]
    );
}

#[test]
fn openai_por_api_e_distinto_do_login_chatgpt() {
    assert_eq!(metodos(Provedor::OpenAi), vec![Metodo::ChaveApi]);
}

// ---------------------------------------------------------------------------
// Prova de resposta
// ---------------------------------------------------------------------------

fn escolha(provedor: Provedor, modelo: &str) -> Escolha {
    Escolha {
        provedor,
        modelo: modelo.to_owned(),
    }
}

#[test]
fn resposta_completa_do_modelo_escolhido_valida() {
    let corpo = r#"{"model":"gpt-4.1-mini","choices":[{"message":{"role":"assistant","content":"Ola!"},"finish_reason":"stop"}]}"#;
    let ok = verificar_resposta(
        &escolha(Provedor::OpenAi, "gpt-4.1-mini"),
        Provedor::OpenAi,
        "gpt-4.1-mini",
        200,
        corpo,
    )
    .expect("resposta valida");
    assert_eq!(ok.modelo, "gpt-4.1-mini");
    assert_eq!(ok.conteudo, "Ola!");
}

#[test]
fn fallback_oculto_para_outro_provedor_ou_modelo_e_recusado() {
    let corpo = r#"{"model":"gpt-4o-mini","choices":[{"message":{"content":"Ola!"},"finish_reason":"stop"}]}"#;
    assert_eq!(
        verificar_resposta(
            &escolha(Provedor::OpenAi, "gpt-4.1-mini"),
            Provedor::OpenAi,
            "gpt-4o-mini",
            200,
            corpo
        ),
        Err(FalhaProvedor::FallbackOculto)
    );

    assert_eq!(
        verificar_resposta(
            &escolha(Provedor::Claude, "claude-sonnet-4-5"),
            Provedor::OpenAi,
            "claude-sonnet-4-5",
            200,
            corpo
        ),
        Err(FalhaProvedor::FallbackOculto)
    );
}

#[test]
fn stream_truncado_nao_conta_como_resposta() {
    // `finish_reason: length` = resposta cortada por limite; aceitar seria
    // validar com conteúdo incompleto.
    let corpo = r#"{"model":"gpt-4.1-mini","choices":[{"message":{"content":"Ola"},"finish_reason":"length"}]}"#;
    assert_eq!(
        verificar_resposta(
            &escolha(Provedor::OpenAi, "gpt-4.1-mini"),
            Provedor::OpenAi,
            "gpt-4.1-mini",
            200,
            corpo
        ),
        Err(FalhaProvedor::StreamInterrompido)
    );
}

#[test]
fn conteudo_vazio_nao_valida() {
    let corpo = r#"{"model":"gpt-4.1-mini","choices":[{"message":{"content":"  "},"finish_reason":"stop"}]}"#;
    assert_eq!(
        verificar_resposta(
            &escolha(Provedor::OpenAi, "gpt-4.1-mini"),
            Provedor::OpenAi,
            "gpt-4.1-mini",
            200,
            corpo
        ),
        Err(FalhaProvedor::RespostaVazia)
    );
}

#[test]
fn status_mapeiam_autenticacao_acesso_cota_e_servidor() {
    let e = escolha(Provedor::OpenAi, "gpt-4.1-mini");
    assert_eq!(
        verificar_resposta(&e, Provedor::OpenAi, "gpt-4.1-mini", 401, "{}"),
        Err(FalhaProvedor::Autenticacao)
    );
    assert_eq!(
        verificar_resposta(&e, Provedor::OpenAi, "gpt-4.1-mini", 404, "{}"),
        Err(FalhaProvedor::SemAcessoAoModelo)
    );
    assert_eq!(
        verificar_resposta(&e, Provedor::OpenAi, "gpt-4.1-mini", 429, "{}"),
        Err(FalhaProvedor::Cota)
    );
    assert_eq!(
        verificar_resposta(&e, Provedor::OpenAi, "gpt-4.1-mini", 502, "{}"),
        Err(FalhaProvedor::Servidor)
    );
}

#[test]
fn html_com_200_nao_valida() {
    let e = escolha(Provedor::OpenRouter, "meta/llama-3.1-8b");
    assert_eq!(
        verificar_resposta(
            &e,
            Provedor::OpenRouter,
            "meta/llama-3.1-8b",
            200,
            "<html>ok</html>"
        ),
        Err(FalhaProvedor::Servidor)
    );
}

// ---------------------------------------------------------------------------
// Estados: autenticado ≠ acesso ≠ inferência; invalidação por evento
// ---------------------------------------------------------------------------

#[test]
fn chave_salva_nao_e_acesso_nem_inferencia() {
    let mut v = Validacao::para(escolha(Provedor::OpenAi, "gpt-4.1-mini"));
    v.registrar_credencial(Provedor::OpenAi);
    assert!(!v.pode_concluir());
    v.registrar_acesso(Provedor::OpenAi, "gpt-4.1-mini");
    assert!(!v.pode_concluir());
}

#[test]
fn inferencia_completa_conclui_e_troca_de_conta_invalida() {
    let mut v = Validacao::para(escolha(Provedor::OpenAi, "gpt-4.1-mini"));
    v.registrar_credencial(Provedor::OpenAi);
    v.registrar_acesso(Provedor::OpenAi, "gpt-4.1-mini");
    v.registrar_inferencia(Provedor::OpenAi, "gpt-4.1-mini");
    assert!(v.pode_concluir());

    v.invalidar_por(Evento::TrocaDeConta);
    assert!(!v.pode_concluir());

    // Revalidar exige o caminho de novo — a credencial antiga não sustenta.
    assert_eq!(v.etapa(), Etapa::Vazia);
}

#[test]
fn expiracao_e_consentimento_incompleto_invalidam() {
    for evento in [Evento::Expiracao, Evento::ConsentimentoIncompleto] {
        let mut v = Validacao::para(escolha(Provedor::OpenRouter, "meta/llama-3.1-8b"));
        v.registrar_credencial(Provedor::OpenRouter);
        v.registrar_acesso(Provedor::OpenRouter, "meta/llama-3.1-8b");
        v.registrar_inferencia(Provedor::OpenRouter, "meta/llama-3.1-8b");
        assert!(v.pode_concluir());
        v.invalidar_por(evento);
        assert!(!v.pode_concluir(), "evento {evento:?} deve invalidar");
    }
}

#[test]
fn acesso_de_outro_modelo_nao_autoriza_o_modelo_escolhido() {
    let mut v = Validacao::para(escolha(Provedor::OpenAi, "gpt-4.1-mini"));
    v.registrar_credencial(Provedor::OpenAi);
    v.registrar_acesso(Provedor::OpenAi, "gpt-4o-mini");
    assert!(!v.pode_concluir());
    v.registrar_inferencia(Provedor::OpenAi, "gpt-4o-mini");
    assert!(
        !v.pode_concluir(),
        "modelo diferente do escolhido nao valida"
    );
}
