//! Contrato dos provedores online do Setup (#2089, S06).
//!
//! O OAuth, o PKCE e o HTTP são da casca. Este módulo decide **quem pode ser
//! oferecido com qual método** e só aceita como validado aquilo que a issue
//! exige: resposta **completa do provedor e do modelo escolhidos**.
//!
//! Regras travadas pelos testes:
//!
//! * chave salva, `200` de health ou primeiro token não são inferência;
//! * fallback silencioso (outro provedor/modelo) é falha, não sucesso;
//! * `finish_reason: length` é stream interrompido, não resposta;
//! * troca de conta, expiração ou consentimento incompleto invalidam o passo;
//! * Claude só por API — login Claude.ai não é oferecido sem integração oficial.

use serde::Deserialize;

/// Provedor oferecido no Setup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Provedor {
    /// Login oficial "Continuar com ChatGPT" (navegador, sem chave).
    #[serde(rename = "chatgpt")]
    ChatGpt,
    /// API da OpenAI com chave.
    #[serde(rename = "openai")]
    OpenAi,
    /// API Anthropic com chave (`claude.ai` não tem integração oficial).
    #[serde(rename = "claude")]
    Claude,
    /// OpenRouter, por chave ou navegador (OAuth PKCE).
    #[serde(rename = "openrouter")]
    OpenRouter,
}

/// Nome do alvo no cofre, igual ao usado no `config.yml` (`llm.openai`).
///
/// A mesma string identifica a credencial no cofre e o provedor na config:
/// duas grafias divergentes fariam o runtime procurar uma chave que a tela
/// gravou com outro nome.
impl Provedor {
    pub fn nome_do_alvo(self) -> &'static str {
        match self {
            Provedor::ChatGpt => "chatgpt",
            Provedor::OpenAi => "openai",
            Provedor::Claude => "claude",
            Provedor::OpenRouter => "openrouter",
        }
    }
}

/// Metodo de autenticacao oficialmente suportado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Metodo {
    /// Protocolo oficial no navegador do sistema (OAuth/PKCE).
    NavegadorOficial,
    /// Chave de API criada pelo usuário no provedor.
    #[default]
    ChaveApi,
}

/// Falhas de contrato antes de qualquer requisição.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ErroProvedor {
    /// O provedor não oferece este método (ex.: Claude por navegador).
    #[error("metodo nao suportado pelo provedor")]
    MetodoNaoSuportado,
}

/// Métodos que o provedor pode oferecer.
pub fn metodos(provedor: Provedor) -> Vec<Metodo> {
    match provedor {
        Provedor::ChatGpt => vec![Metodo::NavegadorOficial],
        Provedor::OpenAi => vec![Metodo::ChaveApi],
        // Claude.ai continua indisponível: sem integração oficial, só API.
        Provedor::Claude => vec![Metodo::ChaveApi],
        Provedor::OpenRouter => vec![Metodo::ChaveApi, Metodo::NavegadorOficial],
    }
}

/// Opção que a tela do Setup oferece para um provedor (#2089, S06).
///
/// A tela nunca inventa provedor nem método: o catálogo sai daqui, e cada
/// método listado já é um que [`garantir_metodo`] aceita.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct OpcaoProvedor {
    /// Serviço oferecido.
    pub provedor: Provedor,
    /// Métodos de autenticação oficialmente suportados, na ordem de exibição.
    pub metodos: Vec<Metodo>,
}

impl OpcaoProvedor {
    /// Este serviço aceita chave de API nesta tela (e portanto o formulário
    /// de chave deve aparecer).
    pub fn aceita_chave(&self) -> bool {
        self.metodos.contains(&Metodo::ChaveApi)
    }
}

/// Catálogo completo dos provedores online, na ordem em que a tela oferece.
///
/// ChatGPT primeiro por ser o login sem chave; a ordem não muda quem é
/// oferecido — o contrato de [`metodos`] é a única fonte.
pub fn catalogo() -> Vec<OpcaoProvedor> {
    [
        Provedor::ChatGpt,
        Provedor::OpenAi,
        Provedor::Claude,
        Provedor::OpenRouter,
    ]
    .into_iter()
    .map(|provedor| OpcaoProvedor {
        provedor,
        metodos: metodos(provedor),
    })
    .collect()
}

/// Recusa método que o provedor não suporta, antes de abrir navegador ou
/// gastar chamada.
pub fn garantir_metodo(provedor: Provedor, metodo: Metodo) -> Result<(), ErroProvedor> {
    if metodos(provedor).contains(&metodo) {
        Ok(())
    } else {
        Err(ErroProvedor::MetodoNaoSuportado)
    }
}

/// O que o usuário escolheu no assistente.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Escolha {
    pub provedor: Provedor,
    pub modelo: String,
}

/// Resposta que provou provedor, modelo e conteúdo completo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RespostaProvedor {
    pub provedor: Provedor,
    pub modelo: String,
    pub conteudo: String,
}

/// Por que a inferência não validou.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FalhaProvedor {
    Autenticacao,
    SemAcessoAoModelo,
    Cota,
    StreamInterrompido,
    FallbackOculto,
    RespostaVazia,
    Servidor,
}

// Mensagem para a interface e para o log da casca. Nenhum segredo aqui: só o
// motivo da recusa, nunca a credencial nem o corpo da resposta.
impl std::fmt::Display for FalhaProvedor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let texto = match self {
            Self::Autenticacao => "credencial recusada pelo provedor",
            Self::SemAcessoAoModelo => "a conta nao tem acesso ao modelo escolhido",
            Self::Cota => "cota ou saldo insuficiente",
            Self::StreamInterrompido => "resposta truncada; nao e resposta completa",
            Self::FallbackOculto => "respondeu outro provedor ou modelo",
            Self::RespostaVazia => "resposta sem conteudo",
            Self::Servidor => "falha do provedor",
        };
        f.write_str(texto)
    }
}

impl std::error::Error for FalhaProvedor {}

#[derive(Debug, Deserialize)]
struct Envelope {
    model: Option<String>,
    choices: Option<Vec<EscolhaResposta>>,
}

#[derive(Debug, Deserialize)]
struct EscolhaResposta {
    message: Option<Mensagem>,
    finish_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Mensagem {
    content: Option<String>,
}

/// Valida a resposta do provedor efetivo contra a escolha do usuário.
///
/// `provedor_efetivo`/`modelo_efetivo` vêm do que realmente respondeu (não do
/// que foi pedido): divergência é [`FalhaProvedor::FallbackOculto`].
pub fn verificar_resposta(
    escolha: &Escolha,
    provedor_efetivo: Provedor,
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

    let envelope: Envelope = serde_json::from_str(corpo).map_err(|_| FalhaProvedor::Servidor)?;
    let modelo = envelope
        .model
        .map(|m| m.trim().to_owned())
        .filter(|m| !m.is_empty())
        .ok_or(FalhaProvedor::Servidor)?;

    if provedor_efetivo != escolha.provedor || modelo != modelo_efetivo.trim() {
        return Err(FalhaProvedor::FallbackOculto);
    }
    if modelo != escolha.modelo.trim() {
        return Err(FalhaProvedor::FallbackOculto);
    }

    let escolha_resposta = envelope
        .choices
        .and_then(|c| c.into_iter().next())
        .ok_or(FalhaProvedor::RespostaVazia)?;
    if escolha_resposta.finish_reason.as_deref() == Some("length") {
        return Err(FalhaProvedor::StreamInterrompido);
    }
    let conteudo = escolha_resposta
        .message
        .and_then(|m| m.content)
        .map(|c| c.trim().to_owned())
        .filter(|c| !c.is_empty())
        .ok_or(FalhaProvedor::RespostaVazia)?;

    Ok(RespostaProvedor {
        provedor: provedor_efetivo,
        modelo,
        conteudo,
    })
}

/// Eventos que invalidam uma validação já feita.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Evento {
    TrocaDeConta,
    Expiracao,
    ConsentimentoIncompleto,
}

/// Até onde o passo chegou.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Etapa {
    Vazia,
    Credencial,
    Acesso,
    Inferencia,
}

/// Autenticação, acesso ao modelo e inferência como estados **separados**.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Validacao {
    escolha: Escolha,
    credencial: bool,
    acesso: bool,
    inferencia: bool,
}

impl Validacao {
    /// Abre uma validação para a escolha do usuário.
    pub fn para(escolha: Escolha) -> Self {
        Self {
            escolha,
            credencial: false,
            acesso: false,
            inferencia: false,
        }
    }

    /// Registra que a credencial existe. Não implica acesso nem inferência.
    pub fn registrar_credencial(&mut self, provedor: Provedor) {
        if provedor == self.escolha.provedor {
            self.credencial = true;
        }
    }

    /// Registra acesso ao modelo **escolhido**; outro modelo não conta.
    pub fn registrar_acesso(&mut self, provedor: Provedor, modelo: &str) {
        if self.credencial
            && provedor == self.escolha.provedor
            && modelo.trim() == self.escolha.modelo.trim()
        {
            self.acesso = true;
        }
    }

    /// Registra a inferência completa; exige acesso prévio ao mesmo modelo.
    pub fn registrar_inferencia(&mut self, provedor: Provedor, modelo: &str) {
        if self.acesso
            && provedor == self.escolha.provedor
            && modelo.trim() == self.escolha.modelo.trim()
        {
            self.inferencia = true;
        }
    }

    /// Só conclui quando as três etapas fecharam para o mesmo provedor/modelo.
    pub fn pode_concluir(&self) -> bool {
        self.credencial && self.acesso && self.inferencia
    }

    /// Etapa alcançada, para a interface.
    pub fn etapa(&self) -> Etapa {
        if self.inferencia {
            Etapa::Inferencia
        } else if self.acesso {
            Etapa::Acesso
        } else if self.credencial {
            Etapa::Credencial
        } else {
            Etapa::Vazia
        }
    }

    /// Troca de conta, expiração ou consentimento incompleto zeram o passo.
    pub fn invalidar_por(&mut self, _evento: Evento) {
        let escolha = self.escolha.clone();
        *self = Self::para(escolha);
    }
}
