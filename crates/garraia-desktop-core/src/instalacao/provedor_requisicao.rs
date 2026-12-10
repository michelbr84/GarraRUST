//! Requisição de prova do modelo escolhido (#2089, S06).
//!
//! O OAuth e o HTTP são da casca. Este módulo monta a chamada de prova de cada
//! provedor — endpoint, cabeçalhos e corpo próprios — e classifica a resposta
//! da Anthropic, que não usa o envelope da OpenAI. Regras travadas por teste:
//!
//! * ChatGPT só pelo login oficial: chave de API não substitui o passo;
//! * a chave vai em cabeçalho, nunca no corpo, em `Debug` ou em log;
//! * chave vazia recusa a chamada antes de gastar requisição;
//! * `stop_reason: max_tokens` é stream interrompido; só resposta completa
//!   do modelo escolhido valida.

use std::fmt;

use serde::Deserialize;
use zeroize::Zeroizing;

use super::provedor_online::{Escolha, FalhaProvedor, Provedor, RespostaProvedor};
use crate::provedor::PERGUNTA_DE_TESTE;

/// Recusas de contrato antes de qualquer requisição.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ErroRequisicao {
    /// O provedor só aceita o login oficial no navegador (ChatGPT).
    #[error("provedor exige login no navegador; chave de API nao substitui")]
    ExigeLoginNoNavegador,
    /// Sem credencial não há chamada.
    #[error("chave de API vazia")]
    SemChave,
}

/// Chamada de prova pronta para a casca executar.
pub struct Requisicao {
    pub url: &'static str,
    cabecalhos: Vec<(&'static str, Zeroizing<String>)>,
    pub corpo: String,
}

impl Requisicao {
    /// Valor do cabeçalho pelo nome (minúsculo), se enviado.
    pub fn cabecalho(&self, nome: &str) -> Option<&str> {
        self.cabecalhos
            .iter()
            .find(|(n, _)| *n == nome)
            .map(|(_, v)| v.as_str())
    }
}

// A chave nunca aparece em `Debug` — só nomes de cabeçalho, URL e corpo.
impl fmt::Debug for Requisicao {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let nomes: Vec<&str> = self.cabecalhos.iter().map(|(n, _)| *n).collect();
        f.debug_struct("Requisicao")
            .field("url", &self.url)
            .field("cabecalhos", &nomes)
            .field("corpo", &self.corpo)
            .finish()
    }
}

/// Monta a chamada de prova do modelo escolhido.
///
/// A prova é sempre não-streaming e com a mesma pergunta curta, para que o
/// custo seja mínimo e a comparação entre provedores seja justa.
pub fn requisicao_de_teste(escolha: &Escolha, chave: &str) -> Result<Requisicao, ErroRequisicao> {
    if escolha.provedor == Provedor::ChatGpt {
        return Err(ErroRequisicao::ExigeLoginNoNavegador);
    }
    let chave = chave.trim();
    if chave.is_empty() {
        return Err(ErroRequisicao::SemChave);
    }
    let chave = Zeroizing::new(chave.to_owned());
    let modelo = escolha.modelo.trim();

    let corpo = match escolha.provedor {
        // OpenAI e OpenRouter compartilham o envelope `chat/completions`.
        Provedor::OpenAi | Provedor::OpenRouter => serde_json::json!({
            "model": modelo,
            "messages": [{ "role": "user", "content": PERGUNTA_DE_TESTE }],
            "stream": false,
            "max_tokens": 64,
        })
        .to_string(),
        // Anthropic: `messages` + `max_tokens` obrigatório, sem `stream`.
        Provedor::Claude => serde_json::json!({
            "model": modelo,
            "max_tokens": 64,
            "messages": [{ "role": "user", "content": PERGUNTA_DE_TESTE }],
        })
        .to_string(),
        Provedor::ChatGpt => return Err(ErroRequisicao::ExigeLoginNoNavegador),
    };

    let (url, cabecalhos) = match escolha.provedor {
        Provedor::OpenAi => (
            "https://api.openai.com/v1/chat/completions",
            vec![
                (
                    "authorization",
                    Zeroizing::new(format!("Bearer {}", chave.as_str())),
                ),
                (
                    "content-type",
                    Zeroizing::new("application/json".to_owned()),
                ),
            ],
        ),
        Provedor::OpenRouter => (
            "https://openrouter.ai/api/v1/chat/completions",
            vec![
                (
                    "authorization",
                    Zeroizing::new(format!("Bearer {}", chave.as_str())),
                ),
                (
                    "content-type",
                    Zeroizing::new("application/json".to_owned()),
                ),
            ],
        ),
        Provedor::Claude => (
            "https://api.anthropic.com/v1/messages",
            vec![
                ("x-api-key", chave.clone()),
                ("anthropic-version", Zeroizing::new("2023-06-01".to_owned())),
                (
                    "content-type",
                    Zeroizing::new("application/json".to_owned()),
                ),
            ],
        ),
        Provedor::ChatGpt => return Err(ErroRequisicao::ExigeLoginNoNavegador),
    };

    Ok(Requisicao {
        url,
        cabecalhos,
        corpo,
    })
}

#[derive(Debug, Deserialize)]
struct EnvelopeAnthropic {
    model: Option<String>,
    content: Option<Vec<BlocoAnthropic>>,
    stop_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
struct BlocoAnthropic {
    #[serde(rename = "type")]
    tipo: Option<String>,
    text: Option<String>,
}

/// Valida a resposta da Anthropic (envelope próprio) contra a escolha.
///
/// Mesmos códigos de falha da OpenAI, mais `stop_reason: max_tokens` como
/// stream interrompido — truncar não é responder.
pub fn verificar_resposta_anthropic(
    escolha: &Escolha,
    modelo_efetivo: &str,
    status: u16,
    corpo: &str,
) -> Result<RespostaProvedor, FalhaProvedor> {
    if status == 401 || status == 403 {
        return Err(FalhaProvedor::Autenticacao);
    }
    if status == 404 {
        return Err(FalhaProvedor::SemAcessoAoModelo);
    }
    if status == 429 {
        return Err(FalhaProvedor::Cota);
    }
    if status >= 400 {
        return Err(FalhaProvedor::Servidor);
    }

    let envelope: EnvelopeAnthropic =
        serde_json::from_str(corpo).map_err(|_| FalhaProvedor::Servidor)?;
    let modelo = envelope
        .model
        .map(|m| m.trim().to_owned())
        .filter(|m| !m.is_empty())
        .ok_or(FalhaProvedor::Servidor)?;

    if escolha.provedor != Provedor::Claude
        || modelo != modelo_efetivo.trim()
        || modelo != escolha.modelo.trim()
    {
        return Err(FalhaProvedor::FallbackOculto);
    }
    if envelope.stop_reason.as_deref() == Some("max_tokens") {
        return Err(FalhaProvedor::StreamInterrompido);
    }

    let conteudo = envelope
        .content
        .unwrap_or_default()
        .into_iter()
        .find_map(|b| {
            if b.tipo.as_deref() == Some("text") {
                b.text
            } else {
                None
            }
        })
        .map(|t| t.trim().to_owned())
        .filter(|t| !t.is_empty())
        .ok_or(FalhaProvedor::RespostaVazia)?;

    Ok(RespostaProvedor {
        provedor: Provedor::Claude,
        modelo,
        conteudo,
    })
}
