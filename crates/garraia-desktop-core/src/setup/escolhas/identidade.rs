//! Nome do assistente e prompt de sistema opcional (#2084, #2086).
//!
//! Separado de [`super`] para manter o contrato de escolhas legivel; os tipos
//! sao reexportados por ele e por [`crate::setup`].

use serde::{Deserialize, Serialize};

use super::{ErroEscolha, PROMPT_MAX_CHARS};
use crate::onboarding::NOME_MAX_CHARS;

/// Nome do assistente e prompt de sistema opcional.
///
/// O nome padrao do projeto e **Garra**; nome vazio e recusado na construcao,
/// mas [`Identidade::padrao`] e o que a tela mostra antes da primeira edicao.
///
/// O prompt tem tres semanticas, e so uma delas apaga alguma coisa (#2086,
/// mesma semantica da CLI):
///
/// - `prompt: None` (campo vazio) **preserva**: numa instalacao nova o runtime
///   usa o padrao dele; num upgrade o `agent.system_prompt` existente fica.
/// - `prompt: Some(..)` define o prompt.
/// - `prompt_padrao: true` e a acao **separada** de restaurar o padrao: apaga
///   o `agent.system_prompt` para o runtime voltar ao texto dele. Limpar o
///   campo nunca tem esse efeito.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Identidade {
    /// Nome exibido e usado na persona.
    pub nome: String,
    /// Prompt de sistema opcional; `None` preserva o que ja existe (ou deixa
    /// o padrao do runtime numa instalacao nova).
    pub prompt: Option<String>,
    /// O usuario pediu explicitamente para restaurar o prompt padrao do
    /// runtime. Exclusivo com `prompt`. Ausente no JSON = `false`, entao os
    /// documentos gravados antes deste campo continuam validos.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub prompt_padrao: bool,
}

impl Default for Identidade {
    fn default() -> Self {
        Self::padrao()
    }
}

impl Identidade {
    /// O padrao do projeto.
    pub fn padrao() -> Self {
        Self {
            nome: "Garra".to_string(),
            prompt: None,
            prompt_padrao: false,
        }
    }

    /// Valida e normaliza nome e prompt (espacos em volta somem; prompt em
    /// branco vira `None`).
    pub fn nova(nome: &str, prompt: Option<&str>) -> Result<Self, ErroEscolha> {
        let nome = nome.trim();
        if nome.is_empty() {
            return Err(ErroEscolha::NomeVazio);
        }
        if nome.chars().count() > NOME_MAX_CHARS {
            return Err(ErroEscolha::NomeLongo);
        }
        let prompt = match prompt.map(str::trim) {
            None | Some("") => None,
            Some(p) => {
                if p.chars().count() > PROMPT_MAX_CHARS {
                    return Err(ErroEscolha::PromptLongo);
                }
                Some(p.to_string())
            }
        };
        Ok(Self {
            nome: nome.to_string(),
            prompt,
            prompt_padrao: false,
        })
    }

    /// A acao separada de restaurar o prompt padrao do runtime: descarta o
    /// prompt definido e marca o pedido. Definir um prompt depois (com
    /// [`Identidade::nova`]) desfaz o pedido.
    pub fn restaurar_prompt_padrao(mut self) -> Self {
        self.prompt = None;
        self.prompt_padrao = true;
        self
    }

    /// O que esta identidade faz com o `agent.system_prompt` efetivo.
    ///
    /// Invariante: `prompt_padrao` e `prompt` nunca coexistem num documento
    /// valido ([`Identidade::validar`] recusa); se coexistirem, restaurar vence.
    pub fn prompt_efetivo(&self) -> PromptEfetivo {
        debug_assert!(
            !(self.prompt_padrao && self.prompt.is_some()),
            "prompt_padrao com prompt definido deveria ter sido recusado"
        );
        match (&self.prompt, self.prompt_padrao) {
            (_, true) => PromptEfetivo::RestaurarPadrao,
            (Some(p), false) => PromptEfetivo::Definir(p.clone()),
            (None, false) => PromptEfetivo::Preservar,
        }
    }

    /// Confere de novo o que veio do disco.
    pub fn validar(&self) -> Result<(), ErroEscolha> {
        if self.prompt_padrao && self.prompt.is_some() {
            return Err(ErroEscolha::PromptContraditorio);
        }
        Self::nova(&self.nome, self.prompt.as_deref()).map(|_| ())
    }
}

/// O que a escolha de prompt faz com o `agent.system_prompt` efetivo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PromptEfetivo {
    /// Nao toca no prompt existente (campo vazio no Setup).
    Preservar,
    /// Grava este prompt.
    Definir(String),
    /// Apaga o prompt gravado para o runtime voltar ao padrao dele.
    RestaurarPadrao,
}
