//! Testes da execução da prova do modelo escolhido (#2089, S06).
//!
//! O HTTP real é do transporte (casca); aqui prova-se o encadeamento que a
//! issue exige: recusas acontecem **antes** de qualquer requisição, a resposta
//! é classificada com o rigor do provedor certo e a validação só conclui
//! depois de autenticação, acesso e inferência completas do modelo escolhido.
//!
//! Transporte falso, sem rede: nenhum teste aqui gasta chamada de provedor.

use std::cell::RefCell;

use super::provedor_online::{Escolha, Etapa, FalhaProvedor, Provedor, Validacao};
use super::provedor_prova::*;
use super::provedor_requisicao::{ErroRequisicao, Requisicao};

fn escolha(provedor: Provedor, modelo: &str) -> Escolha {
    Escolha {
        provedor,
        modelo: modelo.to_owned(),
    }
}

/// Transporte falso: devolve a resposta programada e conta as chamadas.
struct TransporteFalso {
    resposta: Result<RespostaBruta, String>,
    chamadas: RefCell<Vec<(String, Option<String>, String)>>,
}

impl TransporteFalso {
    fn com(status: u16, corpo: &str) -> Self {
        Self {
            resposta: Ok(RespostaBruta {
                status,
                corpo: corpo.to_owned(),
            }),
            chamadas: RefCell::new(Vec::new()),
        }
    }

    fn sem_rede() -> Self {
        Self {
            resposta: Err("connection refused".to_owned()),
            chamadas: RefCell::new(Vec::new()),
        }
    }

    fn com_erro(mensagem: &str) -> Self {
        Self {
            resposta: Err(mensagem.to_owned()),
            chamadas: RefCell::new(Vec::new()),
        }
    }

    fn chamou_algo(&self) -> bool {
        !self.chamadas.borrow().is_empty()
    }
}

impl TransporteHttp for TransporteFalso {
    fn enviar(&self, requisicao: &Requisicao) -> Result<RespostaBruta, String> {
        self.chamadas.borrow_mut().push((
            requisicao.url.to_owned(),
            requisicao.cabecalho("authorization").map(str::to_owned),
            requisicao.corpo.clone(),
        ));
        self.resposta.clone()
    }
}

fn corpo_openai(modelo: &str, conteudo: &str, finish: &str) -> String {
    serde_json::json!({
        "model": modelo,
        "choices": [{
            "message": { "role": "assistant", "content": conteudo },
            "finish_reason": finish
        }]
    })
    .to_string()
}

fn corpo_anthropic(modelo: &str, texto: &str, stop: &str) -> String {
    serde_json::json!({
        "model": modelo,
        "content": [{ "type": "text", "text": texto }],
        "stop_reason": stop
    })
    .to_string()
}

// ---------------------------------------------------------------------------
// Recusas antes de gastar requisição
// ---------------------------------------------------------------------------

#[test]
fn chave_vazia_recusa_sem_chamar_o_transporte() {
    let transporte = TransporteFalso::com(200, "{}");
    let mut validacao = Validacao::para(escolha(Provedor::OpenAi, "gpt-4.1-mini"));

    let erro = executar_prova(
        &escolha(Provedor::OpenAi, "gpt-4.1-mini"),
        "   ",
        &transporte,
        &mut validacao,
    )
    .expect_err("sem chave não há prova");

    assert_eq!(
        erro,
        ErroProva::Requisicao(ErroRequisicao::SemChave),
        "o erro preserva a recusa de contrato"
    );
    assert!(!transporte.chamou_algo(), "nada foi enviado");
    assert_eq!(validacao.etapa(), Etapa::Vazia);
}

#[test]
fn chatgpt_recusa_chave_de_api_sem_chamar_o_transporte() {
    let transporte = TransporteFalso::com(200, "{}");
    let mut validacao = Validacao::para(escolha(Provedor::ChatGpt, "gpt-5-codex"));

    let erro = executar_prova(
        &escolha(Provedor::ChatGpt, "gpt-5-codex"),
        "sk-teste",
        &transporte,
        &mut validacao,
    )
    .expect_err("ChatGPT só pelo login oficial");

    assert_eq!(
        erro,
        ErroProva::Requisicao(ErroRequisicao::ExigeLoginNoNavegador)
    );
    assert!(!transporte.chamou_algo());
    assert_eq!(validacao.etapa(), Etapa::Vazia);
}

// ---------------------------------------------------------------------------
// Caminho de sucesso: as três etapas para o mesmo provedor/modelo
// ---------------------------------------------------------------------------

#[test]
fn openai_com_resposta_completa_conclui_a_validacao() {
    let transporte = TransporteFalso::com(200, &corpo_openai("gpt-4.1-mini", "pong", "stop"));
    let escolha = escolha(Provedor::OpenAi, "gpt-4.1-mini");
    let mut validacao = Validacao::para(escolha.clone());

    let resposta =
        executar_prova(&escolha, "sk-teste", &transporte, &mut validacao).expect("prova válida");

    assert_eq!(resposta.provedor, Provedor::OpenAi);
    assert_eq!(resposta.modelo, "gpt-4.1-mini");
    assert_eq!(resposta.conteudo, "pong");
    assert!(validacao.pode_concluir(), "credencial, acesso e inferência");
    assert_eq!(validacao.etapa(), Etapa::Inferencia);
}

#[test]
fn anthropic_com_stop_end_turn_conclui_a_validacao() {
    let transporte = TransporteFalso::com(
        200,
        &corpo_anthropic("claude-sonnet-4-5", "pong", "end_turn"),
    );
    let escolha = escolha(Provedor::Claude, "claude-sonnet-4-5");
    let mut validacao = Validacao::para(escolha.clone());

    let resposta = executar_prova(&escolha, "sk-ant-teste", &transporte, &mut validacao)
        .expect("prova válida");

    assert_eq!(resposta.provedor, Provedor::Claude);
    assert_eq!(resposta.modelo, "claude-sonnet-4-5");
    assert_eq!(resposta.conteudo, "pong");
    assert!(validacao.pode_concluir());
}

#[test]
fn openrouter_usa_o_envelope_da_openai_e_conclui() {
    let transporte =
        TransporteFalso::com(200, &corpo_openai("openai/gpt-4.1-mini", "pong", "stop"));
    let escolha = escolha(Provedor::OpenRouter, "openai/gpt-4.1-mini");
    let mut validacao = Validacao::para(escolha.clone());

    let resposta =
        executar_prova(&escolha, "sk-or-teste", &transporte, &mut validacao).expect("prova válida");

    assert_eq!(resposta.provedor, Provedor::OpenRouter);
    assert!(validacao.pode_concluir());
}

// ---------------------------------------------------------------------------
// Falhas não concluem
// ---------------------------------------------------------------------------

#[test]
fn credencial_invalida_nao_conclui() {
    let transporte = TransporteFalso::com(401, "{}");
    let escolha = escolha(Provedor::OpenAi, "gpt-4.1-mini");
    let mut validacao = Validacao::para(escolha.clone());

    let erro = executar_prova(&escolha, "sk-teste", &transporte, &mut validacao)
        .expect_err("401 é autenticação");

    assert_eq!(erro, ErroProva::Falha(FalhaProvedor::Autenticacao));
    assert!(!validacao.pode_concluir());
    assert_eq!(validacao.etapa(), Etapa::Vazia);
}

#[test]
fn modelo_de_outro_provedor_na_resposta_e_fallback_oculto() {
    let transporte = TransporteFalso::com(200, &corpo_openai("gpt-4o", "pong", "stop"));
    let escolha = escolha(Provedor::OpenAi, "gpt-4.1-mini");
    let mut validacao = Validacao::para(escolha.clone());

    let erro = executar_prova(&escolha, "sk-teste", &transporte, &mut validacao)
        .expect_err("modelo diferente é fallback");

    assert_eq!(erro, ErroProva::Falha(FalhaProvedor::FallbackOculto));
    assert!(!validacao.pode_concluir());
}

#[test]
fn resposta_truncada_nao_conclui() {
    let transporte = TransporteFalso::com(200, &corpo_openai("gpt-4.1-mini", "po", "length"));
    let escolha = escolha(Provedor::OpenAi, "gpt-4.1-mini");
    let mut validacao = Validacao::para(escolha.clone());

    let erro = executar_prova(&escolha, "sk-teste", &transporte, &mut validacao)
        .expect_err("length é stream interrompido");

    assert_eq!(erro, ErroProva::Falha(FalhaProvedor::StreamInterrompido));
    assert!(!validacao.pode_concluir());
}

#[test]
fn anthropic_truncada_em_max_tokens_nao_conclui() {
    let transporte = TransporteFalso::com(
        200,
        &corpo_anthropic("claude-sonnet-4-5", "po", "max_tokens"),
    );
    let escolha = escolha(Provedor::Claude, "claude-sonnet-4-5");
    let mut validacao = Validacao::para(escolha.clone());

    let erro = executar_prova(&escolha, "sk-ant-teste", &transporte, &mut validacao)
        .expect_err("max_tokens não é resposta completa");

    assert_eq!(erro, ErroProva::Falha(FalhaProvedor::StreamInterrompido));
    assert!(!validacao.pode_concluir());
}

#[test]
fn falha_de_rede_nao_conclui_e_nao_inventa_etapa() {
    let transporte = TransporteFalso::sem_rede();
    let escolha = escolha(Provedor::OpenAi, "gpt-4.1-mini");
    let mut validacao = Validacao::para(escolha.clone());

    let erro = executar_prova(&escolha, "sk-teste", &transporte, &mut validacao)
        .expect_err("sem rede não há prova");

    assert!(matches!(erro, ErroProva::Rede(_)), "erro de rede: {erro:?}");
    assert_eq!(validacao.etapa(), Etapa::Vazia);
}

// ---------------------------------------------------------------------------
// A chave não viaja no corpo
// ---------------------------------------------------------------------------

#[test]
fn a_chave_nao_aparece_no_corpo_enviado() {
    let transporte = TransporteFalso::com(200, &corpo_openai("gpt-4.1-mini", "pong", "stop"));
    let escolha = escolha(Provedor::OpenAi, "gpt-4.1-mini");
    let mut validacao = Validacao::para(escolha.clone());

    executar_prova(&escolha, "sk-segredo-123", &transporte, &mut validacao).expect("prova válida");

    let chamadas = transporte.chamadas.borrow();
    let (_, authorization, corpo) = chamadas.first().expect("uma chamada");
    assert_eq!(authorization.as_deref(), Some("Bearer sk-segredo-123"));
    assert!(
        !corpo.contains("sk-segredo-123"),
        "a chave vai só no cabeçalho: {corpo}"
    );
}

// ---------------------------------------------------------------------------
// Relatório da prova: o que a casca entrega à interface
// ---------------------------------------------------------------------------

#[test]
fn relatorio_de_sucesso_prova_as_tres_etapas_e_devolve_conteudo() {
    let escolha = escolha(Provedor::OpenAi, "gpt-4.1-mini");
    let transporte = TransporteFalso::com(200, &corpo_openai("gpt-4.1-mini", "pong", "stop"));

    let relatorio = prova_e_relatorio(&escolha, "sk-teste-relatorio", &transporte);

    assert!(
        relatorio.proved,
        "resposta completa do modelo escolhido prova"
    );
    assert!(relatorio.credencial, "autenticação provada");
    assert!(relatorio.acesso, "acesso ao modelo provado");
    assert!(relatorio.inferencia, "inferência completa provada");
    assert_eq!(relatorio.conteudo.as_deref(), Some("pong"));
    assert_eq!(relatorio.motivo, None);

    let json = serde_json::to_string(&relatorio).expect("relatório serializa");
    assert!(
        !json.contains("sk-teste-relatorio"),
        "a chave nunca vai para a interface: {json}"
    );
}

#[test]
fn relatorio_de_credencial_invalida_nao_prova_etapa_nenhuma() {
    let escolha = escolha(Provedor::OpenAi, "gpt-4.1-mini");
    let transporte =
        TransporteFalso::com(401, r#"{"error":{"message":"Incorrect API key provided"}}"#);

    let relatorio = prova_e_relatorio(&escolha, "sk-invalida", &transporte);

    assert!(!relatorio.proved, "401 não prova nada");
    assert!(!relatorio.credencial);
    assert!(!relatorio.acesso);
    assert!(!relatorio.inferencia);
    assert_eq!(relatorio.conteudo, None, "sem resposta não há conteúdo");
    assert!(
        relatorio.motivo.is_some(),
        "o motivo da recusa vai para a tela"
    );
}

#[test]
fn relatorio_de_falha_de_rede_nao_prova_e_nomeia_a_rede() {
    let escolha = escolha(Provedor::OpenRouter, "anthropic/claude-sonnet-4");
    let transporte = TransporteFalso::sem_rede();

    let relatorio = prova_e_relatorio(&escolha, "sk-or-teste", &transporte);

    assert!(!relatorio.proved);
    let motivo = relatorio.motivo.expect("falha de rede tem motivo");
    assert!(
        motivo.contains("rede"),
        "motivo distingue rede de provedor: {motivo}"
    );
}

#[test]
fn modelo_escolhido_com_espaco_conclui_como_o_mesmo_modelo() {
    // A requisição e a verificação já aparavam o nome; a validação também
    // precisa, senão a prova voltava `Ok` sem concluir e sem motivo.
    let transporte = TransporteFalso::com(200, &corpo_openai("gpt-4.1-mini", "pong", "stop"));
    let relatorio = prova_e_relatorio(
        &escolha(Provedor::OpenAi, " gpt-4.1-mini "),
        "sk-teste",
        &transporte,
    );
    assert!(relatorio.proved, "{relatorio:?}");
    assert!(relatorio.inferencia);
    assert_eq!(relatorio.motivo, None);
}

#[test]
fn resposta_aceita_que_nao_conclui_e_erro_explicito() {
    // Validação montada para outro modelo: a resposta é do modelo pedido na
    // requisição, mas não fecha as etapas da validação recebida.
    let transporte = TransporteFalso::com(200, &corpo_openai("gpt-4.1-mini", "pong", "stop"));
    let pedida = escolha(Provedor::OpenAi, "gpt-4.1-mini");
    let mut validacao = Validacao::para(escolha(Provedor::OpenAi, "outro-modelo"));
    let antes = validacao.clone();

    let erro = executar_prova(&pedida, "sk-teste", &transporte, &mut validacao)
        .expect_err("sem as tres etapas nao ha sucesso");

    assert_eq!(erro, ErroProva::EtapasIncompletas);
    assert_eq!(validacao, antes, "validacao nao avanca em caminho de erro");
}

/// Criterio da #2087: a chave nao aparece em relatorio nem no texto de erro.
/// O transporte (casca) monta a mensagem; um erro de cliente HTTP pode ecoar a
/// URL com a credencial. O core nao pode devolver esse texto como veio.
#[test]
fn erro_de_rede_que_ecoa_a_credencial_sai_redigido() {
    // Credencial sem formato reconhecivel (`chv-...`): so a comparacao exata
    // com a chave em maos a reconhece.
    let chave = "chv-teste-Q7r2-9Xk4";
    let transporte = TransporteFalso::com_erro(&format!(
        "timed out abrindo https://provedor.example/v1?key={chave}"
    ));
    let mut validacao = Validacao::para(escolha(Provedor::OpenAi, "gpt-4.1-mini"));

    let erro = executar_prova(
        &escolha(Provedor::OpenAi, "gpt-4.1-mini"),
        chave,
        &transporte,
        &mut validacao,
    )
    .expect_err("falha de rede nao prova nada");
    let texto = erro.to_string();

    assert!(
        !texto.contains(chave),
        "a credencial vazou no erro: {texto}"
    );
    assert!(
        texto.contains("timed out"),
        "o diagnostico nao pode ser perdido: {texto}"
    );
    assert!(
        texto.contains("[REDACTED]"),
        "redacao precisa ser visivel: {texto}"
    );
}

#[test]
fn relatorio_de_falha_de_rede_nao_devolve_a_credencial() {
    let chave = "chv-teste-Q7r2-9Xk4";
    let transporte = TransporteFalso::com_erro(&format!(
        "falha ao enviar authorization={chave} ao provedor"
    ));

    let relatorio = prova_e_relatorio(
        &escolha(Provedor::OpenRouter, "anthropic/claude-sonnet-4"),
        chave,
        &transporte,
    );

    let motivo = relatorio.motivo.expect("falha de rede tem motivo");
    assert!(!relatorio.proved);
    assert!(
        !motivo.contains(chave),
        "a credencial vazou no relatorio: {motivo}"
    );
    assert!(
        motivo.contains("ao provedor"),
        "o resto do diagnostico fica: {motivo}"
    );
}

/// Criterio da #2087: o cliente HTTP que monta a mensagem pode ter
/// percent-encoded a credencial ao colocar a chave numa URL de diagnostico. A
/// comparacao exata com a chave em maos nao reconhece essa forma; a variante
/// codificada do **mesmo** valor tambem tem de sair redigida.
#[test]
fn erro_de_rede_com_credencial_percent_encoded_sai_redigido() {
    // Credencial com espaco, `+` e `/`: os bytes que um cliente HTTP codifica.
    let chave = "chv-teste Q7r2+9Xk4/abc";
    let transporte = TransporteFalso::com_erro(
        "timed out abrindo https://provedor.example/v1?key=chv-teste%20Q7r2%2B9Xk4%2Fabc",
    );
    let mut validacao = Validacao::para(escolha(Provedor::OpenAi, "gpt-4.1-mini"));

    let erro = executar_prova(
        &escolha(Provedor::OpenAi, "gpt-4.1-mini"),
        chave,
        &transporte,
        &mut validacao,
    )
    .expect_err("falha de rede nao prova nada");
    let texto = erro.to_string();

    assert!(
        !texto.contains("Q7r2%2B9Xk4"),
        "a credencial codificada vazou no erro: {texto}"
    );
    assert!(
        !texto.contains("chv-teste%20Q7r2"),
        "a credencial codificada vazou no erro: {texto}"
    );
    assert!(
        texto.contains("timed out"),
        "o diagnostico nao pode ser perdido: {texto}"
    );
    assert!(
        texto.contains("[REDACTED]"),
        "redacao precisa ser visivel: {texto}"
    );
}

/// Hexadecimal minusculo tambem aparece em codificadores reais; a redacao nao
/// pode depender da caixa das duas letras do escape.
#[test]
fn percent_encoding_com_hex_minusculo_tambem_e_redigido() {
    let chave = "chv-teste Q7r2+9Xk4/abc";
    let transporte = TransporteFalso::com_erro("falha em ?key=chv-teste%20q7r2%2b9xk4%2fabc");
    let mut validacao = Validacao::para(escolha(Provedor::OpenAi, "gpt-4.1-mini"));

    let erro = executar_prova(
        &escolha(Provedor::OpenAi, "gpt-4.1-mini"),
        chave,
        &transporte,
        &mut validacao,
    )
    .expect_err("falha de rede nao prova nada");
    let texto = erro.to_string();

    assert!(
        !texto.contains("q7r2%2b9xk4"),
        "a credencial codificada (hex minusculo) vazou: {texto}"
    );
    assert!(
        texto.contains("[REDACTED]"),
        "redacao precisa ser visivel: {texto}"
    );
}

/// Codificador real com hex minusculo muda so a caixa do escape (`%2b`), nao
/// a das letras da chave (`Q7r2`, `Xk4`). Redigir pela chave inteira em
/// minusculas nao casaria com essa forma.
#[test]
fn percent_encoding_hex_minusculo_preserva_caixa_da_chave_e_e_redigido() {
    let chave = "chv-teste Q7r2+9Xk4/abc";
    let transporte = TransporteFalso::com_erro("falha em ?key=chv-teste%20Q7r2%2b9Xk4%2fabc");
    let mut validacao = Validacao::para(escolha(Provedor::OpenAi, "gpt-4.1-mini"));

    let erro = executar_prova(
        &escolha(Provedor::OpenAi, "gpt-4.1-mini"),
        chave,
        &transporte,
        &mut validacao,
    )
    .expect_err("falha de rede nao prova nada");
    let texto = erro.to_string();

    assert!(
        !texto.contains("Q7r2%2b9Xk4"),
        "a credencial codificada (hex minusculo, letras originais) vazou: {texto}"
    );
    assert!(
        texto.contains("[REDACTED]"),
        "redacao precisa ser visivel: {texto}"
    );
}

/// A codificacao so se aplica a chaves com bytes que precisam de escape: uma
/// chave comum continua saindo igual, sem redacao acidental de outro texto.
#[test]
fn chave_sem_bytes_escapaveis_nao_muda_a_mensagem() {
    let chave = "chv-teste-Q7r2-9Xk4";
    let transporte = TransporteFalso::com_erro("conexao recusada em casa");
    let mut validacao = Validacao::para(escolha(Provedor::OpenAi, "gpt-4.1-mini"));

    let erro = executar_prova(
        &escolha(Provedor::OpenAi, "gpt-4.1-mini"),
        chave,
        &transporte,
        &mut validacao,
    )
    .expect_err("falha de rede nao prova nada");

    assert_eq!(erro.to_string(), "falha de rede: conexao recusada em casa");
}

/// Chave curta (nao e credencial real) nao pode ser substituida em qualquer
/// ocorrencia — trocar `a` por `[REDACTED]` destruiria a mensagem inteira.
#[test]
fn chave_curta_demais_nao_destroi_a_mensagem() {
    let transporte = TransporteFalso::com_erro("conexao recusada em casa");
    let mut validacao = Validacao::para(escolha(Provedor::OpenAi, "gpt-4.1-mini"));

    let erro = executar_prova(
        &escolha(Provedor::OpenAi, "gpt-4.1-mini"),
        "a",
        &transporte,
        &mut validacao,
    )
    .expect_err("falha de rede nao prova nada");

    assert_eq!(erro.to_string(), "falha de rede: conexao recusada em casa");
}
