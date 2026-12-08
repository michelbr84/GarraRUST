//! Contrato dos canais do Setup (#2091, S08).
//!
//! HTTP, QR e processo do bridge são da casca; o pareamento do WhatsApp já
//! tem a sua máquina de estados em [`crate::onboarding`] e a política de
//! acesso continua sendo a do motor existente (ADR 0025). Este módulo decide
//! só o que a tela de canais pode **afirmar**.
//!
//! Regras travadas pelos testes:
//!
//! * Telegram, WhatsApp e o chat do app são sempre oferecidos; outro canal só
//!   aparece com adaptador **e** teste;
//! * chave de provedor LLM não é aceita no campo de token do bot;
//! * `getMe` com `200` não basta: precisa ser um bot, com usuário;
//! * o dono só é associado por `/start <código>` num chat privado, uma vez;
//! * canal pareado nasce restrito — abrir exige confirmação explícita;
//! * "conectado" não é "conversa aprovada": a aprovação pede recebimento,
//!   processamento e resposta com a mesma correlação, no mesmo chat;
//! * canal pulado é "não configurado", nunca pendência nem sucesso.

use serde::Deserialize;

// ---------------------------------------------------------------------------
// Picker
// ---------------------------------------------------------------------------

/// Identificadores dos três caminhos iniciais obrigatórios.
pub const CHAT_LOCAL: &str = "chat_local";
pub const TELEGRAM: &str = "telegram";
pub const WHATSAPP: &str = "whatsapp";

/// O que o runtime declara sobre um canal além dos três iniciais.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Capacidade {
    pub id: String,
    /// Existe adaptador de configuração sem terminal.
    pub adaptador: bool,
    /// Existe teste de comunicação para o canal.
    pub teste: bool,
}

/// Uma linha do picker de canais.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opcao {
    pub id: String,
    /// Caminho inicial obrigatório (chat do app, Telegram, WhatsApp).
    pub inicial: bool,
}

/// Monta o picker: os três iniciais sempre, e dos demais só os que têm
/// adaptador **e** teste. Um extra com id de canal inicial ou repetido é
/// ignorado — a capacidade declarada não duplica nem substitui linha.
pub fn oferecer(extras: &[Capacidade]) -> Vec<Opcao> {
    let mut opcoes: Vec<Opcao> = [CHAT_LOCAL, TELEGRAM, WHATSAPP]
        .into_iter()
        .map(|id| Opcao {
            id: id.to_owned(),
            inicial: true,
        })
        .collect();
    for extra in extras {
        let id = extra.id.trim();
        if id.is_empty() || !extra.adaptador || !extra.teste {
            continue;
        }
        if opcoes.iter().any(|o| o.id == id) {
            continue;
        }
        opcoes.push(Opcao {
            id: id.to_owned(),
            inicial: false,
        });
    }
    opcoes
}

// ---------------------------------------------------------------------------
// Telegram: token e getMe
// ---------------------------------------------------------------------------

/// Por que o texto digitado não é um token de bot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ErroToken {
    #[error("token vazio")]
    Vazio,
    /// Tem cara de chave de provedor LLM (`sk-...`), não de token do BotFather.
    #[error("isto parece uma chave de provedor, nao um token de bot")]
    PareceChaveDeProvedor,
    #[error("formato de token de bot invalido")]
    FormatoInvalido,
}

/// Prefixos de chave de provedor LLM. Lista fechada: serve para a mensagem
/// certa, não para aceitar nada — o que não casa cai em `FormatoInvalido`.
const PREFIXOS_DE_PROVEDOR: [&str; 5] = ["sk-", "sk_", "gsk_", "xai-", "AIza"];

const SEGREDO_MIN: usize = 30;
const SEGREDO_MAX: usize = 64;
const ID_MAX_DIGITOS: usize = 20;

/// Confere a forma do token do BotFather (`<id numérico>:<segredo>`) antes de
/// gastar uma chamada. Forma válida não é token válido: quem decide é o
/// [`verificar_get_me`].
pub fn validar_token_bot(token: &str) -> Result<(), ErroToken> {
    let token = token.trim();
    if token.is_empty() {
        return Err(ErroToken::Vazio);
    }
    if PREFIXOS_DE_PROVEDOR.iter().any(|p| token.starts_with(p)) {
        return Err(ErroToken::PareceChaveDeProvedor);
    }
    let (id, segredo) = token.split_once(':').ok_or(ErroToken::FormatoInvalido)?;
    let id_ok =
        !id.is_empty() && id.len() <= ID_MAX_DIGITOS && id.bytes().all(|b| b.is_ascii_digit());
    let segredo_ok = (SEGREDO_MIN..=SEGREDO_MAX).contains(&segredo.len())
        && segredo
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    if id_ok && segredo_ok {
        Ok(())
    } else {
        Err(ErroToken::FormatoInvalido)
    }
}

/// O bot que respondeu ao `getMe`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bot {
    pub id: i64,
    /// `username` sem `@`, para montar o link `t.me/<usuario>`.
    pub usuario: String,
}

/// Por que o `getMe` não validou o token.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FalhaTelegram {
    TokenInvalido,
    /// A conta que respondeu não é um bot.
    NaoEBot,
    /// `200` sem o envelope esperado (proxy, página de captive portal).
    RespostaInvalida,
    Servidor,
}

#[derive(Debug, Deserialize)]
struct EnvelopeGetMe {
    ok: Option<bool>,
    error_code: Option<u16>,
    result: Option<Usuario>,
}

#[derive(Debug, Deserialize)]
struct Usuario {
    id: Option<i64>,
    is_bot: Option<bool>,
    username: Option<String>,
}

/// Valida a resposta do `getMe`. A API do Telegram responde `401` para token
/// recusado e `404` para token malformado; os dois são token inválido.
pub fn verificar_get_me(status: u16, corpo: &str) -> Result<Bot, FalhaTelegram> {
    if status == 401 || status == 404 {
        return Err(FalhaTelegram::TokenInvalido);
    }
    if status >= 400 {
        return Err(FalhaTelegram::Servidor);
    }
    let envelope: EnvelopeGetMe =
        serde_json::from_str(corpo).map_err(|_| FalhaTelegram::RespostaInvalida)?;
    if envelope.ok != Some(true) {
        return Err(match envelope.error_code {
            Some(401 | 404) => FalhaTelegram::TokenInvalido,
            _ => FalhaTelegram::RespostaInvalida,
        });
    }
    let usuario = envelope.result.ok_or(FalhaTelegram::RespostaInvalida)?;
    if usuario.is_bot != Some(true) {
        return Err(FalhaTelegram::NaoEBot);
    }
    let id = usuario.id.ok_or(FalhaTelegram::RespostaInvalida)?;
    let nome = usuario
        .username
        .map(|u| u.trim().trim_start_matches('@').to_owned())
        .filter(|u| !u.is_empty())
        .ok_or(FalhaTelegram::RespostaInvalida)?;
    Ok(Bot { id, usuario: nome })
}

// ---------------------------------------------------------------------------
// Telegram: associação do dono
// ---------------------------------------------------------------------------

/// Limites do código de associação que a casca gera. São os do parâmetro
/// `start` do deep link do Telegram: `[A-Za-z0-9_-]`, até 64 caracteres.
pub const CODIGO_MIN: usize = 6;
pub const CODIGO_MAX: usize = 64;

/// O `/start <código>` que chegou ao bot, já lido do update pela casca.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inicio {
    pub codigo: String,
    pub usuario_id: i64,
    pub chat_id: i64,
    pub chat_privado: bool,
    pub remetente_e_bot: bool,
}

/// Quem ficou autorizado a falar com o bot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dono {
    pub usuario_id: i64,
    pub chat_id: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ErroAssociacao {
    #[error("codigo de associacao fora do formato aceito")]
    CodigoFraco,
    #[error("codigo de associacao divergente")]
    CodigoDivergente,
    /// Grupo, supergrupo ou canal: o dono só se associa no privado.
    #[error("a associacao so vale em chat privado")]
    ChatNaoPrivado,
    #[error("o remetente e um bot")]
    RemetenteBot,
    /// O código já foi usado; outra pessoa não herda o vínculo.
    #[error("o bot ja esta associado")]
    JaAssociado,
}

/// Associação verificada do dono a um bot já validado pelo `getMe`.
///
/// Enquanto [`Associacao::dono`] for `None`, o bot **não foi iniciado**: é o
/// estado que a tela mostra como guia ("abra a conversa e envie o código").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Associacao {
    bot: Bot,
    codigo: String,
    dono: Option<Dono>,
}

impl Associacao {
    /// Abre a espera pelo `/start`. O código vem da casca (aleatório).
    pub fn aguardar(bot: Bot, codigo: &str) -> Result<Self, ErroAssociacao> {
        let codigo = codigo.trim();
        let forma_ok = (CODIGO_MIN..=CODIGO_MAX).contains(&codigo.len())
            && codigo
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
        if !forma_ok {
            return Err(ErroAssociacao::CodigoFraco);
        }
        Ok(Self {
            bot,
            codigo: codigo.to_owned(),
            dono: None,
        })
    }

    /// O bot desta associação.
    pub fn bot(&self) -> &Bot {
        &self.bot
    }

    /// Link que a tela abre para o usuário iniciar a conversa já com o código.
    pub fn link_de_inicio(&self) -> String {
        format!("https://t.me/{}?start={}", self.bot.usuario, self.codigo)
    }

    /// Registra um `/start`. Só o primeiro, privado, de pessoa, com o código
    /// certo associa; repetição do mesmo dono é idempotente.
    pub fn registrar_start(&mut self, inicio: &Inicio) -> Result<Dono, ErroAssociacao> {
        if inicio.remetente_e_bot {
            return Err(ErroAssociacao::RemetenteBot);
        }
        if !inicio.chat_privado {
            return Err(ErroAssociacao::ChatNaoPrivado);
        }
        if inicio.codigo.trim() != self.codigo {
            return Err(ErroAssociacao::CodigoDivergente);
        }
        let candidato = Dono {
            usuario_id: inicio.usuario_id,
            chat_id: inicio.chat_id,
        };
        match self.dono {
            Some(dono) if dono == candidato => Ok(dono),
            Some(_) => Err(ErroAssociacao::JaAssociado),
            None => {
                self.dono = Some(candidato);
                Ok(candidato)
            }
        }
    }

    /// O dono associado, se o bot já foi iniciado.
    pub fn dono(&self) -> Option<Dono> {
        self.dono
    }

    /// A mensagem vem do dono, no chat associado? Sem dono, ninguém passa.
    pub fn autoriza(&self, usuario_id: i64, chat_id: i64) -> bool {
        self.dono
            == Some(Dono {
                usuario_id,
                chat_id,
            })
    }
}

// ---------------------------------------------------------------------------
// Acesso
// ---------------------------------------------------------------------------

/// Admissão que o Setup pede ao motor de política existente.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Acesso {
    /// Só o dono e quem foi autorizado. É como todo canal pareado nasce.
    #[default]
    Restrito,
    /// Qualquer remetente é admitido.
    Aberto,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ErroAcesso {
    #[error("abrir o canal exige confirmacao explicita")]
    AberturaSemConfirmacao,
}

/// Troca a admissão. Restringir é sempre permitido; abrir só com a
/// confirmação explícita do usuário na tela.
pub fn escolher_acesso(pedido: Acesso, confirmado: bool) -> Result<Acesso, ErroAcesso> {
    match pedido {
        Acesso::Restrito => Ok(Acesso::Restrito),
        Acesso::Aberto if confirmado => Ok(Acesso::Aberto),
        Acesso::Aberto => Err(ErroAcesso::AberturaSemConfirmacao),
    }
}

// ---------------------------------------------------------------------------
// Teste de conversa (eventos para o S09)
// ---------------------------------------------------------------------------

/// Etapa de uma mensagem de teste.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fase {
    Recebida,
    Processada,
    Respondida,
}

/// Evento correlacionado que o runtime expõe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Evento {
    pub correlacao: String,
    pub chat: String,
    pub fase: Fase,
}

/// Por que o evento não entrou na prova.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recusa {
    OutraCorrelacao,
    OutroChat,
    ForaDeOrdem,
    Duplicado,
}

/// Prova de uma conversa de teste: recebida → processada → respondida, com a
/// mesma correlação e no mesmo chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prova {
    correlacao: String,
    chat: String,
    ultima: Option<Fase>,
}

impl Prova {
    /// Abre a prova para um identificador único e o chat esperado. Devolve
    /// `None` se um dos dois for vazio — sem correlação não há prova.
    pub fn abrir(correlacao: &str, chat: &str) -> Option<Self> {
        let (correlacao, chat) = (correlacao.trim(), chat.trim());
        if correlacao.is_empty() || chat.is_empty() {
            return None;
        }
        Some(Self {
            correlacao: correlacao.to_owned(),
            chat: chat.to_owned(),
            ultima: None,
        })
    }

    /// Registra um evento. Evento recusado não altera a prova.
    pub fn registrar(&mut self, evento: &Evento) -> Result<(), Recusa> {
        if evento.correlacao != self.correlacao {
            return Err(Recusa::OutraCorrelacao);
        }
        if evento.chat != self.chat {
            return Err(Recusa::OutroChat);
        }
        let esperada = match self.ultima {
            None => Fase::Recebida,
            Some(Fase::Recebida) => Fase::Processada,
            Some(Fase::Processada) => Fase::Respondida,
            Some(Fase::Respondida) => return Err(Recusa::Duplicado),
        };
        if evento.fase < esperada {
            return Err(Recusa::Duplicado);
        }
        if evento.fase > esperada {
            return Err(Recusa::ForaDeOrdem);
        }
        self.ultima = Some(evento.fase);
        Ok(())
    }

    /// As três etapas fecharam.
    pub fn aprovada(&self) -> bool {
        self.ultima == Some(Fase::Respondida)
    }
}

// ---------------------------------------------------------------------------
// Estado e resumo
// ---------------------------------------------------------------------------

/// O que a tela pode afirmar sobre um canal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Estado {
    /// O usuário pulou: não é pendência nem falha.
    NaoConfigurado,
    /// Escolhido, mas falta um passo (token, `/start`, QR).
    Pendente,
    /// Credencial e vínculo prontos. **Não** é conversa aprovada.
    Conectado,
    /// Uma [`Prova`] fechou neste canal.
    ConversaAprovada,
}

/// Situação de um canal externo no Setup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Situacao {
    escolhido: bool,
    conectado: bool,
    aprovado: bool,
}

impl Situacao {
    /// Canal que o usuário pulou.
    pub fn pulado() -> Self {
        Self {
            escolhido: false,
            conectado: false,
            aprovado: false,
        }
    }

    /// Canal escolhido, ainda sem vínculo.
    pub fn escolhido() -> Self {
        Self {
            escolhido: true,
            conectado: false,
            aprovado: false,
        }
    }

    /// Marca o vínculo (dono associado, QR concluído). Sem efeito em canal
    /// pulado.
    pub fn conectar(&mut self) {
        if self.escolhido {
            self.conectado = true;
        }
    }

    /// Aceita a prova de conversa; só vale conectado e com a prova fechada.
    pub fn aprovar(&mut self, prova: &Prova) {
        if self.conectado && prova.aprovada() {
            self.aprovado = true;
        }
    }

    /// Desconexão, troca de token ou de conta: o vínculo e a prova caem.
    pub fn desconectar(&mut self) {
        self.conectado = false;
        self.aprovado = false;
    }

    /// Refaz só o teste de conversa, preservando o vínculo.
    pub fn refazer_teste(&mut self) {
        self.aprovado = false;
    }

    pub fn estado(&self) -> Estado {
        match (self.escolhido, self.conectado, self.aprovado) {
            (false, _, _) => Estado::NaoConfigurado,
            (true, false, _) => Estado::Pendente,
            (true, true, false) => Estado::Conectado,
            (true, true, true) => Estado::ConversaAprovada,
        }
    }
}

/// Resumo da etapa de canais. O chat do app não tem linha: ele sempre existe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resumo {
    pub telegram: Estado,
    pub whatsapp: Estado,
}

impl Resumo {
    pub fn de(telegram: &Situacao, whatsapp: &Situacao) -> Self {
        Self {
            telegram: telegram.estado(),
            whatsapp: whatsapp.estado(),
        }
    }

    /// O usuário ficou só com o chat local (os dois externos pulados).
    pub fn so_chat_local(&self) -> bool {
        self.telegram == Estado::NaoConfigurado && self.whatsapp == Estado::NaoConfigurado
    }

    /// Há canal escolhido que ainda não chegou a "conversa aprovada".
    pub fn tem_pendencia(&self) -> bool {
        [self.telegram, self.whatsapp]
            .iter()
            .any(|e| matches!(e, Estado::Pendente | Estado::Conectado))
    }
}

// ---------------------------------------------------------------------------
// Executor
// ---------------------------------------------------------------------------

/// Quem executa os canais, conforme o backend escolhido (contrato S07).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Executor {
    Local,
    Nuvem,
}

/// O Setup sobe o bridge local? Com o Garra Cloud como executor, não: o canal
/// roda lá, e um bridge local seria uma segunda sessão do mesmo número/bot.
pub fn inicia_ponte_local(executor: Executor) -> bool {
    matches!(executor, Executor::Local)
}
