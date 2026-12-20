//! Contrato dos canais do Setup (#2091, S08).
//!
//! HTTP, QR e processo do bridge são da casca; o pareamento do WhatsApp já
//! tem a sua máquina de estados em [`crate::onboarding`], e a política de
//! acesso (aberto/restrito) é só a do motor existente (ADR 0025) — aqui não
//! há segundo modelo dela. Este módulo decide o que a tela de canais pode
//! **afirmar**.
//!
//! Regras travadas pelos testes:
//!
//! * Telegram, WhatsApp e o chat do app são sempre oferecidos; outro canal só
//!   aparece com adaptador **e** teste;
//! * chave de provedor LLM não é aceita no campo de token do bot;
//! * `getMe` com `200` não basta: precisa ser um bot, com usuário, e o
//!   **mesmo** bot do token digitado;
//! * o dono só é associado por `/start <código>` num chat privado, uma vez,
//!   dentro do prazo e com tentativas contadas;
//! * sem dono associado, o bot não autoriza ninguém;
//! * "conectado" não é "conversa aprovada": a aprovação pede recebimento,
//!   processamento e resposta com a mesma correlação, no canal e no chat
//!   do vínculo;
//! * canal pulado é "não configurado", nunca pendência nem sucesso.

use serde::Deserialize;
use std::fmt;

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
/// gastar uma chamada e devolve o id do bot que o token declara. Forma válida
/// não é token válido: quem decide é o [`verificar_get_me`], que exige esse
/// mesmo id na resposta.
pub fn validar_token_bot(token: &str) -> Result<i64, ErroToken> {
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
    if !(id_ok && segredo_ok) {
        return Err(ErroToken::FormatoInvalido);
    }
    id.parse::<i64>().map_err(|_| ErroToken::FormatoInvalido)
}

/// O bot que respondeu ao `getMe`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bot {
    pub id: i64,
    /// `username` sem `@`, para montar o link `t.me/<usuario>`.
    pub usuario: String,
}

/// Por que o `getMe` não validou o token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum FalhaTelegram {
    #[error("o Telegram recusou o token do bot")]
    TokenInvalido,
    /// A conta que respondeu não é um bot.
    #[error("a conta do token nao e um bot")]
    NaoEBot,
    /// Respondeu um bot que não é o do token digitado (proxy, interceptação).
    #[error("quem respondeu nao e o bot do token digitado")]
    OutroBot,
    /// `200` sem o envelope esperado (proxy, página de captive portal).
    #[error("resposta do getMe sem o envelope esperado")]
    RespostaInvalida,
    #[error("o Telegram respondeu com erro de servidor")]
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

/// O `username` de bot do Telegram: 5 a 32 de `[A-Za-z0-9_]`. Fora disso o
/// nome não entra no link de início.
pub(crate) fn usuario_valido(nome: &str) -> bool {
    (5..=32).contains(&nome.len()) && nome.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Valida a resposta do `getMe` contra o id que o token declara
/// ([`validar_token_bot`]). A API do Telegram responde `401` para token
/// recusado e `404` para token malformado; os dois são token inválido.
///
/// O id amarra a resposta ao token: um envelope bem-formado de **outro** bot
/// faria a tela mandar o dono, com o código de associação, para o bot errado.
pub fn verificar_get_me(id_do_token: i64, status: u16, corpo: &str) -> Result<Bot, FalhaTelegram> {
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
            Some(429 | 500..=599) => FalhaTelegram::Servidor,
            _ => FalhaTelegram::RespostaInvalida,
        });
    }
    let usuario = envelope.result.ok_or(FalhaTelegram::RespostaInvalida)?;
    if usuario.is_bot != Some(true) {
        return Err(FalhaTelegram::NaoEBot);
    }
    let id = usuario.id.ok_or(FalhaTelegram::RespostaInvalida)?;
    if id != id_do_token {
        return Err(FalhaTelegram::OutroBot);
    }
    let nome = usuario
        .username
        .map(|u| u.trim().trim_start_matches('@').to_owned())
        .filter(|u| usuario_valido(u))
        .ok_or(FalhaTelegram::RespostaInvalida)?;
    Ok(Bot { id, usuario: nome })
}

// ---------------------------------------------------------------------------
// getMe por HTTP: pedido e transporte (HTTP e da casca)
// ---------------------------------------------------------------------------

/// O `getMe` a enviar: a URL (que **carrega o token**) e o id que o token
/// declara, para [`verificar_get_me`] amarrar a resposta ao bot certo.
#[derive(Clone, PartialEq, Eq)]
pub struct PedidoGetMe {
    id_do_token: i64,
    url: String,
}

impl fmt::Debug for PedidoGetMe {
    /// A URL contém o token: nunca sai em log, nem em mensagem de erro.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PedidoGetMe")
            .field("id_do_token", &self.id_do_token)
            .field("url", &"<redigido>")
            .finish()
    }
}

impl PedidoGetMe {
    pub fn id_do_token(&self) -> i64 {
        self.id_do_token
    }

    /// URL de destino, com o token embutido — só o transporte deve consumi-la.
    pub fn url(&self) -> &str {
        &self.url
    }
}

/// Monta o `getMe` do token, recusando forma inválida **antes** de qualquer
/// chamada: token malformado não gasta requisição nem toca a rede.
pub fn pedido_get_me(token: &str) -> Result<PedidoGetMe, ErroToken> {
    let token = token.trim();
    let id_do_token = validar_token_bot(token)?;
    Ok(PedidoGetMe {
        id_do_token,
        url: format!("https://api.telegram.org/bot{token}/getMe"),
    })
}

/// HTTP de verdade é da casca; o core só pede o `GET`, o que deixa os
/// caminhos de recusa testáveis sem rede.
///
/// A mensagem de erro é texto livre do cliente HTTP, e cliente HTTP costuma
/// repetir a URL nela (`error sending request for url (https://…/bot<token>/…)`).
/// Por isso o core nunca a repassa crua: ver [`sem_o_token`].
pub trait TransporteTelegram {
    fn obter(&self, url: &str) -> Result<(u16, String), String>;
}

/// Tira o token do bot de uma mensagem de erro do transporte.
///
/// O token mora no caminho da URL (`/bot<token>/<método>`), então quem conhece
/// a URL sabe exatamente o que procurar: a mensagem sai com `<redigido>` no
/// lugar, também na forma com `:` escapado. Sem isto, a promessa "o erro nunca
/// repete o token" dependeria de cada casca lembrar de limpar o próprio erro.
fn sem_o_token(url: &str, mensagem: String) -> String {
    let Some(token) = url
        .split_once("/bot")
        .and_then(|(_, resto)| resto.split('/').next())
        .filter(|token| !token.is_empty())
    else {
        return mensagem;
    };
    mensagem
        .replace(token, "<redigido>")
        .replace(&token.replace(':', "%3A"), "<redigido>")
        .replace(&token.replace(':', "%3a"), "<redigido>")
}

/// Por que a verificação do token do bot não passou.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ErroVerificacaoBot {
    /// Forma do token recusada — nenhuma requisição foi enviada.
    #[error(transparent)]
    Token(#[from] ErroToken),
    /// O transporte não completou (DNS, TLS, timeout, conexão recusada).
    #[error("falha de rede ao consultar o Telegram: {0}")]
    Rede(String),
    /// O Telegram respondeu e não confirmou o bot do token.
    #[error(transparent)]
    Falha(#[from] FalhaTelegram),
}

/// Consulta o `getMe` e devolve o bot **só** quando a resposta é do bot do
/// token digitado. O erro nunca repete o token: a URL fica no pedido redigido
/// e a mensagem do transporte passa por [`sem_o_token`].
pub fn verificar_bot<T: TransporteTelegram>(
    token: &str,
    transporte: &T,
) -> Result<Bot, ErroVerificacaoBot> {
    let pedido = pedido_get_me(token)?;
    let (status, corpo) = transporte
        .obter(pedido.url())
        .map_err(|e| ErroVerificacaoBot::Rede(sem_o_token(pedido.url(), e)))?;
    verificar_get_me(pedido.id_do_token(), status, &corpo).map_err(ErroVerificacaoBot::Falha)
}

// ---------------------------------------------------------------------------
// Telegram: leitura do lote `getUpdates`
// ---------------------------------------------------------------------------

/// Por que o lote de atualizações não pôde ser lido.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ErroAtualizacoes {
    /// O Telegram não respondeu `200`.
    #[error("o Telegram nao devolveu 200 ao lote de atualizacoes")]
    Status,
    /// Corpo que não é o envelope esperado (JSON inválido ou sem `result`).
    #[error("o lote de atualizacoes nao veio no formato esperado")]
    Formato,
    /// O Telegram respondeu `ok: false` (token inválido, bot bloqueado…).
    #[error("o Telegram recusou o lote de atualizacoes")]
    Recusa,
}

/// Um lote `getUpdates` já lido: os `/start` endereçados a este bot e o
/// cursor do lote **inteiro**.
///
/// As duas coisas andam separadas de propósito. `inicios` é o que interessa à
/// [`Associacao`]; `maior_update_id` é o que confirma o lote no Telegram, e
/// precisa cobrir também os updates que este contrato ignora. Um cursor
/// calculado só dos `inicios` deixa um lote sem `/start` voltar igual a cada
/// consulta — e, com `limit=100`, esconde para sempre o `/start` do dono que
/// chegar depois de cem updates de outra coisa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lote {
    /// Os `/start` endereçados a este bot, na ordem do lote.
    pub inicios: Vec<Inicio>,
    /// Maior `update_id` do lote, contando os updates ignorados. `None`
    /// quando o lote não trouxe nenhum `update_id` legível.
    pub maior_update_id: Option<i64>,
}

/// Lê um lote `getUpdates` e devolve só os `/start` endereçados a este bot.
///
/// Atalho de [`lote_das_atualizacoes`] **só para teste**: ele joga o cursor
/// fora, e um poller escrito em cima dele nunca avançaria o `offset` — o
/// mesmo lote voltaria para sempre. Código de produção usa o [`Lote`] e o
/// [`proximo_offset`].
#[cfg(test)]
pub(crate) fn inicios_das_atualizacoes(
    usuario_do_bot: &str,
    status: u16,
    corpo: &str,
) -> Result<Vec<Inicio>, ErroAtualizacoes> {
    lote_das_atualizacoes(usuario_do_bot, status, corpo).map(|lote| lote.inicios)
}

/// Lê um lote `getUpdates`: os `/start` endereçados a este bot e o cursor.
///
/// O lote traz todo tipo de atualização; aqui só `message.text` que **começa**
/// com `/start` ou `/start@<usuario_do_bot>` vira [`Inicio`]. Comando de outro
/// bot, mensagem editada, post de canal, texto comum e update sem remetente ou
/// chat são ignorados — não viram tentativa nem contam para o teto de erros.
///
/// O que a casca leria errado sozinha fica preso no contrato: chat de grupo
/// chega com `chat_privado == false` e remetente bot com `remetente_e_bot`,
/// para a [`Associacao::registrar_start`] recusar — nunca o contrário. O
/// código do `/start` sem argumento é `""`: vira [`Inicio`], mas a associação
/// **não gasta tentativa** com ele (`/start` nu é o que qualquer pessoa manda
/// ao abrir o bot). Nada do texto é ecoado em erro, porque carrega o código.
///
/// `is_bot` é campo obrigatório do `User` do Telegram: update sem ele, ou com
/// tipo errado, é envelope malformado e é ignorado — nunca lido como humano.
///
/// Ignorar um update não é deixá-lo na fila: o `update_id` dele entra em
/// [`Lote::maior_update_id`] do mesmo jeito.
pub fn lote_das_atualizacoes(
    usuario_do_bot: &str,
    status: u16,
    corpo: &str,
) -> Result<Lote, ErroAtualizacoes> {
    if status != 200 {
        return Err(ErroAtualizacoes::Status);
    }
    let raiz: serde_json::Value =
        serde_json::from_str(corpo).map_err(|_| ErroAtualizacoes::Formato)?;
    let envelope = raiz.as_object().ok_or(ErroAtualizacoes::Formato)?;
    match envelope.get("ok").and_then(|v| v.as_bool()) {
        Some(true) => {}
        Some(false) => return Err(ErroAtualizacoes::Recusa),
        None => return Err(ErroAtualizacoes::Formato),
    }
    let atualizacoes = envelope
        .get("result")
        .and_then(|v| v.as_array())
        .ok_or(ErroAtualizacoes::Formato)?;
    let mut inicios = Vec::new();
    let mut maior_update_id: Option<i64> = None;
    for atualizacao in atualizacoes {
        let Some(update_id) = atualizacao.get("update_id").and_then(|v| v.as_i64()) else {
            // Sem `update_id` não há como confirmar nem avançar o offset:
            // envelope malformado é ignorado, nunca lido como `/start`.
            continue;
        };
        // O cursor conta o update antes de saber se ele é `/start`: texto
        // comum, comando de outro bot e mensagem editada também precisam ser
        // confirmados, senão voltam em todo lote.
        maior_update_id = Some(maior_update_id.map_or(update_id, |m| m.max(update_id)));
        if let Some(mensagem) = atualizacao.get("message")
            && let Some(inicio) = inicio_da_mensagem(usuario_do_bot, mensagem, update_id)
        {
            inicios.push(inicio);
        }
    }
    Ok(Lote {
        inicios,
        maior_update_id,
    })
}

/// Espera máxima (long polling) que o pedido aceita, em segundos. É o teto do
/// próprio Telegram; acima disso a casca seguraria a conexão sem retorno.
pub const ESPERA_MAX_S: u32 = 50;

/// O próximo `offset` do lote: um além do maior `update_id` recebido, contando
/// os updates que não viraram [`Inicio`].
///
/// Lote vazio devolve o `offset` que a casca já tinha — consultar sem
/// novidade não regride o cursor nem reprocessa `/start` antigo. O cursor
/// também nunca anda para trás: o Telegram só devolve `update_id >= offset`,
/// e um lote que diga o contrário não reabre o que já foi confirmado.
pub fn proximo_offset(offset_atual: i64, lote: &Lote) -> i64 {
    lote.maior_update_id.map_or(offset_atual, |maior| {
        maior.saturating_add(1).max(offset_atual)
    })
}

/// Pedido de lote `getUpdates` com o token redigido.
#[derive(PartialEq, Eq)]
pub struct PedidoAtualizacoes {
    offset: i64,
    espera_s: u32,
    url: String,
}

impl fmt::Debug for PedidoAtualizacoes {
    /// A URL contém o token: nunca sai em log, nem em mensagem de erro.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PedidoAtualizacoes")
            .field("offset", &self.offset)
            .field("espera_s", &self.espera_s)
            .field("url", &"<redigido>")
            .finish()
    }
}

impl PedidoAtualizacoes {
    pub fn offset(&self) -> i64 {
        self.offset
    }

    pub fn espera_s(&self) -> u32 {
        self.espera_s
    }

    /// URL de destino, com o token embutido — só o transporte deve consumi-la.
    pub fn url(&self) -> &str {
        &self.url
    }
}

/// Monta o `getUpdates` do token. Offset negativo vira `0` e a espera fica
/// presa em `0..=ESPERA_MAX_S`: valores fora da faixa nunca vão ao Telegram.
/// Token malformado é recusado antes de qualquer chamada.
pub fn pedido_atualizacoes(
    token: &str,
    offset: i64,
    espera_s: u32,
) -> Result<PedidoAtualizacoes, ErroToken> {
    let token = token.trim();
    validar_token_bot(token)?;
    let offset = offset.max(0);
    let espera_s = espera_s.min(ESPERA_MAX_S);
    Ok(PedidoAtualizacoes {
        offset,
        espera_s,
        url: format!(
            "https://api.telegram.org/bot{token}/getUpdates?offset={offset}&timeout={espera_s}&limit=100"
        ),
    })
}

/// Por que o lote não pôde ser lido pela casca.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ErroLeituraAtualizacoes {
    /// O transporte não completou (DNS, TLS, timeout, conexão recusada).
    #[error("falha de rede ao consultar o lote do Telegram: {0}")]
    Rede(String),
    /// O Telegram respondeu e o lote não é utilizável.
    #[error(transparent)]
    Lote(#[from] ErroAtualizacoes),
}

/// Consulta o lote e devolve os `/start` endereçados a `usuario_do_bot` (o
/// mesmo já validado pelo `getMe`) junto do cursor do lote inteiro, para o
/// [`proximo_offset`]. O erro nunca repete o token: a URL fica no pedido
/// redigido e a mensagem do transporte passa por [`sem_o_token`].
pub fn ler_atualizacoes<T: TransporteTelegram>(
    pedido: &PedidoAtualizacoes,
    usuario_do_bot: &str,
    transporte: &T,
) -> Result<Lote, ErroLeituraAtualizacoes> {
    let (status, corpo) = transporte
        .obter(pedido.url())
        .map_err(|e| ErroLeituraAtualizacoes::Rede(sem_o_token(pedido.url(), e)))?;
    lote_das_atualizacoes(usuario_do_bot, status, &corpo).map_err(ErroLeituraAtualizacoes::Lote)
}

fn inicio_da_mensagem(
    usuario_do_bot: &str,
    mensagem: &serde_json::Value,
    update_id: i64,
) -> Option<Inicio> {
    let texto = mensagem.get("text")?.as_str()?;
    let mut partes = texto.split_whitespace();
    // `/startFoo` não é o comando `/start`; só o comando exato ou a menção ao
    // nosso bot vale. O parâmetro `start` do Telegram é `[A-Za-z0-9_-]`.
    let resto = partes.next()?.strip_prefix("/start")?;
    let enderecado_a_nos = match resto.strip_prefix('@') {
        // Sem o nosso usuario nao ha mencao que possamos reconhecer:
        // `/start@` solto nao pode casar com um nome vazio.
        Some(alvo) => !usuario_do_bot.is_empty() && alvo.eq_ignore_ascii_case(usuario_do_bot),
        None => resto.is_empty(),
    };
    if !enderecado_a_nos {
        return None;
    }
    let remetente = mensagem.get("from")?;
    let chat = mensagem.get("chat")?;
    Some(Inicio {
        update_id,
        codigo: partes.next().unwrap_or("").to_owned(),
        usuario_id: remetente.get("id")?.as_i64()?,
        chat_id: chat.get("id")?.as_i64()?,
        chat_privado: chat.get("type")?.as_str()? == "private",
        remetente_e_bot: remetente.get("is_bot")?.as_bool()?,
    })
}

// ---------------------------------------------------------------------------
// Telegram: associação do dono
// ---------------------------------------------------------------------------

/// Limites do código de associação que a casca gera. O alfabeto e o teto são
/// os do parâmetro `start` do deep link do Telegram (`[A-Za-z0-9_-]`, até 64).
/// O piso de 16 caracteres pressupõe código **aleatório**: quem o apresenta
/// primeiro vira dono, então ele vale como credencial.
pub const CODIGO_MIN: usize = 16;
pub const CODIGO_MAX: usize = 64;

/// Prazo do código, em segundos, a partir de [`Associacao::aguardar`].
pub const PRAZO_ASSOCIACAO_S: u64 = 600;

/// `/start` com código errado tolerados antes de o código ser queimado.
pub const TENTATIVAS_MAX: u32 = 5;

/// O `/start <código>` que chegou ao bot, já lido do update pela casca.
#[derive(Clone, PartialEq, Eq)]
pub struct Inicio {
    /// `update_id` do lote: é o que permite confirmar o lote no Telegram e
    /// avançar o `offset` sem reprocessar o mesmo `/start`.
    pub update_id: i64,
    pub codigo: String,
    pub usuario_id: i64,
    pub chat_id: i64,
    pub chat_privado: bool,
    pub remetente_e_bot: bool,
}

impl fmt::Debug for Inicio {
    /// O código é credencial: nunca sai em log.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Inicio")
            .field("update_id", &self.update_id)
            .field("codigo", &"<redigido>")
            .field("usuario_id", &self.usuario_id)
            .field("chat_id", &self.chat_id)
            .field("chat_privado", &self.chat_privado)
            .field("remetente_e_bot", &self.remetente_e_bot)
            .finish()
    }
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
    /// Passou o prazo sem dono: é preciso gerar outro código.
    #[error("o codigo de associacao expirou")]
    Expirado,
    /// Códigos errados demais: é preciso gerar outro código.
    #[error("tentativas de associacao esgotadas")]
    Esgotado,
    /// A pessoa encerrou a espera antes do `/start`; terminal como os demais.
    #[error("pareamento cancelado")]
    Cancelado,
}

/// Associação verificada do dono a um bot já validado pelo `getMe`.
///
/// Enquanto [`Associacao::dono`] for `None`, o bot **não foi iniciado**: é o
/// estado que a tela mostra como guia ("abra a conversa e envie o código").
/// O relógio entra como dado (segundos, monotônico, da casca).
#[derive(Clone, PartialEq, Eq)]
pub struct Associacao {
    bot: Bot,
    codigo: String,
    expira_em: u64,
    erros: u32,
    dono: Option<Dono>,
}

impl fmt::Debug for Associacao {
    /// O código é credencial: nunca sai em log.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Associacao")
            .field("bot", &self.bot)
            .field("codigo", &"<redigido>")
            .field("expira_em", &self.expira_em)
            .field("erros", &self.erros)
            .field("dono", &self.dono)
            .finish()
    }
}

/// Compara sem sair no primeiro byte diferente.
fn codigo_confere(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

impl Associacao {
    /// Abre a espera pelo `/start`. O código vem da casca (aleatório) e vale
    /// por [`PRAZO_ASSOCIACAO_S`] a partir de `agora`.
    pub fn aguardar(bot: Bot, codigo: &str, agora: u64) -> Result<Self, ErroAssociacao> {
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
            expira_em: agora.saturating_add(PRAZO_ASSOCIACAO_S),
            erros: 0,
            dono: None,
        })
    }

    /// O bot desta associação.
    pub fn bot(&self) -> &Bot {
        &self.bot
    }

    /// Link que a tela abre para o usuário iniciar a conversa já com o código.
    /// Carrega o código em claro: é para abrir, **não para logar**. Sem código
    /// pendente (associação já concluída ou restaurada do disco) o link é só a
    /// conversa do bot — `?start=` vazio não é convite.
    pub fn link_de_inicio(&self) -> String {
        if self.dono.is_some() || self.codigo.is_empty() {
            return format!("https://t.me/{}", self.bot.usuario);
        }
        format!("https://t.me/{}?start={}", self.bot.usuario, self.codigo)
    }

    /// Registra um `/start`. Só o primeiro, privado, de pessoa, com o código
    /// certo e dentro do prazo associa; repetição do mesmo dono é idempotente.
    ///
    /// Sem dono, o código morre no prazo ou depois de [`TENTATIVAS_MAX`]
    /// códigos errados — daí em diante nem o código certo associa. O teto é
    /// por código, não por remetente: um terceiro que erre cinco vezes queima
    /// o código do dono, que gera outro. Ninguém vira dono por isso.
    pub fn registrar_start(&mut self, inicio: &Inicio, agora: u64) -> Result<Dono, ErroAssociacao> {
        if inicio.remetente_e_bot {
            return Err(ErroAssociacao::RemetenteBot);
        }
        // No privado do Telegram o chat **é** o usuário. Um "privado" com outro
        // id é grupo mal lido pela casca, e o dono não se associa a grupo.
        if !inicio.chat_privado || inicio.chat_id != inicio.usuario_id || inicio.chat_id <= 0 {
            return Err(ErroAssociacao::ChatNaoPrivado);
        }
        let candidato = Dono {
            usuario_id: inicio.usuario_id,
            chat_id: inicio.chat_id,
        };
        // Com dono, o código já não vale nada: o dono repetindo é idempotente
        // e qualquer outro é recusado, tenha o código ou não.
        if let Some(dono) = self.dono {
            return if dono == candidato {
                Ok(dono)
            } else {
                Err(ErroAssociacao::JaAssociado)
            };
        }
        if agora >= self.expira_em {
            return Err(ErroAssociacao::Expirado);
        }
        if self.erros >= TENTATIVAS_MAX {
            return Err(ErroAssociacao::Esgotado);
        }
        let apresentado = inicio.codigo.trim();
        // Código guardado vazio nunca casa: sem esta guarda, um estado sem
        // dono e sem código (que hoje nenhum construtor produz) associaria o
        // primeiro `/start` nu que chegasse.
        if self.codigo.is_empty() || !codigo_confere(apresentado, &self.codigo) {
            // `/start` sem payload (quem abriu o bot pela busca) não é
            // palpite: não gasta tentativa.
            if !apresentado.is_empty() {
                self.erros += 1;
            }
            return Err(ErroAssociacao::CodigoDivergente);
        }
        self.dono = Some(candidato);
        Ok(candidato)
    }

    /// Associação já concluída restaurada do disco (#2091/S24): o dono vale e
    /// o código de pareamento não existe mais. Sem dono não se constrói — o
    /// documento persistido só existe depois de um `done` confirmado.
    ///
    /// `pub(crate)` de propósito: este construtor cria um estado **já
    /// autorizado** sem conferir nada. A única porta é
    /// `canais_persistencia::associacao_do_documento`, que valida o privado
    /// (`chat == usuário`, ids positivos) e o nome do bot antes de chamar.
    /// Público, deixaria a casca montar um dono que `registrar_start` jamais
    /// aceitaria.
    pub(crate) fn restaurada(bot: Bot, dono: Dono) -> Self {
        Self {
            bot,
            codigo: String::new(),
            expira_em: 0,
            erros: 0,
            dono: Some(dono),
        }
    }

    /// Tentativas de código ainda disponíveis. Com dono o código já morreu
    /// (o pareamento terminou), então não há tentativa a gastar.
    pub fn erros_restantes(&self) -> u32 {
        if self.dono.is_some() {
            return 0;
        }
        TENTATIVAS_MAX.saturating_sub(self.erros)
    }

    /// O prazo do código, em segundos desde a abertura ([`Self::aguardar`]).
    pub fn expira_em(&self) -> u64 {
        self.expira_em
    }

    /// Tentativas de código erradas que ainda cabem antes de o código morrer.
    pub fn tentativas_restantes(&self) -> u32 {
        TENTATIVAS_MAX.saturating_sub(self.erros)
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

/// O que a tela mostra depois de uma consulta ao lote.
///
/// `Encerrada` é terminal para **este** código: a tela precisa gerar outro e
/// mostrar o guia de novo. [`ResultadoDaPulsacao::Associado`] é idempotente —
/// repetir o lote antes de o offset avançar não é erro nem troca de dono.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResultadoDaPulsacao {
    /// Sem dono ainda: a tela segue mostrando o guia do `/start`.
    Aguardando,
    /// Dono associado (agora ou antes).
    Associado(Dono),
    /// O código morreu (prazo ou tentativas): é preciso gerar outro.
    Encerrada(ErroAssociacao),
}

/// Aplica um lote `getUpdates` à associação e devolve o que a tela mostra.
///
/// O prazo é conferido mesmo com lote vazio: sem `update_id` novo, a casca
/// ainda precisa saber que o código morreu.
pub fn pulsar(associacao: &mut Associacao, inicios: &[Inicio], agora: u64) -> ResultadoDaPulsacao {
    if let Some(dono) = associacao.dono() {
        return ResultadoDaPulsacao::Associado(dono);
    }
    if agora >= associacao.expira_em() {
        return ResultadoDaPulsacao::Encerrada(ErroAssociacao::Expirado);
    }
    for inicio in inicios {
        match associacao.registrar_start(inicio, agora) {
            Ok(dono) => return ResultadoDaPulsacao::Associado(dono),
            // O dono já existe? Já retornamos acima; mas se outra associação
            // tiver associado no meio do lote, é terminal para este código.
            Err(erro @ (ErroAssociacao::Expirado | ErroAssociacao::Esgotado)) => {
                return ResultadoDaPulsacao::Encerrada(erro);
            }
            Err(ErroAssociacao::JaAssociado) => {
                // Inalcançável: dono já teria retornado acima. Terminal por
                // segurança, sem inventar dono.
                return ResultadoDaPulsacao::Encerrada(ErroAssociacao::JaAssociado);
            }
            // Código errado, grupo, bot ou chat não privado: o código segue
            // valendo (as tentativas erradas contam no próprio contrato).
            Err(_) => {}
        }
    }
    if associacao.tentativas_restantes() == 0 {
        return ResultadoDaPulsacao::Encerrada(ErroAssociacao::Esgotado);
    }
    ResultadoDaPulsacao::Aguardando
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
    /// Id do canal por onde a mensagem passou ([`TELEGRAM`], [`WHATSAPP`], …).
    pub canal: String,
    pub correlacao: String,
    pub chat: String,
    pub fase: Fase,
}

/// Por que o evento não entrou na prova.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recusa {
    OutroCanal,
    OutraCorrelacao,
    OutroChat,
    ForaDeOrdem,
    Duplicado,
}

/// Prova de uma conversa de teste: recebida → processada → respondida, com a
/// mesma correlação, no mesmo canal e no mesmo chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prova {
    canal: String,
    correlacao: String,
    chat: String,
    ultima: Option<Fase>,
}

impl Prova {
    /// Abre a prova para um canal, um identificador único e o chat esperado.
    /// Devolve `None` se algum for vazio — sem correlação não há prova.
    pub fn abrir(canal: &str, correlacao: &str, chat: &str) -> Option<Self> {
        let (canal, correlacao, chat) = (canal.trim(), correlacao.trim(), chat.trim());
        if canal.is_empty() || correlacao.is_empty() || chat.is_empty() {
            return None;
        }
        Some(Self {
            canal: canal.to_owned(),
            correlacao: correlacao.to_owned(),
            chat: chat.to_owned(),
            ultima: None,
        })
    }

    /// Registra um evento. Evento recusado não altera a prova.
    pub fn registrar(&mut self, evento: &Evento) -> Result<(), Recusa> {
        if evento.canal.trim() != self.canal {
            return Err(Recusa::OutroCanal);
        }
        if evento.correlacao.trim() != self.correlacao {
            return Err(Recusa::OutraCorrelacao);
        }
        if evento.chat.trim() != self.chat {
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
    /// Há um chat vinculado. **Não** é conversa aprovada.
    Conectado,
    /// Uma [`Prova`] deste canal e do chat vinculado fechou.
    ConversaAprovada,
}

/// Situação de um canal externo no Setup.
///
/// O vínculo guarda o chat autorizado (no Telegram, o do [`Dono`]; no
/// WhatsApp, o número pareado), e só uma [`Prova`] desse canal e desse chat
/// aprova a conversa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Situacao {
    canal: String,
    escolhido: bool,
    vinculo: Option<String>,
    aprovado: bool,
}

impl Situacao {
    fn nova(canal: &str, escolhido: bool) -> Self {
        Self {
            canal: canal.trim().to_owned(),
            escolhido,
            vinculo: None,
            aprovado: false,
        }
    }

    /// Canal que o usuário pulou.
    pub fn pulado(canal: &str) -> Self {
        Self::nova(canal, false)
    }

    /// Canal escolhido, ainda sem vínculo.
    pub fn escolhido(canal: &str) -> Self {
        Self::nova(canal, true)
    }

    /// Id do canal.
    pub fn canal(&self) -> &str {
        &self.canal
    }

    /// Chat autorizado deste canal, depois do pareamento (`None` antes dele).
    ///
    /// É a fonte que o teste de conversa do Setup usa para comparar o chat da
    /// evidência: sem vínculo não há chat autorizado, e o chamador não decide
    /// esse valor (#2092 / revisão da #2199, item 1).
    pub fn chat_vinculado(&self) -> Option<&str> {
        self.vinculo.as_deref()
    }

    /// Registra o chat vinculado. Devolve `false`, sem efeito, em canal pulado
    /// ou com chat vazio. Vínculo com **outro** chat derruba a prova anterior.
    ///
    /// O Telegram não passa por aqui: o vínculo dele é o dono verificado, e só
    /// [`Situacao::conectar_dono`] o registra.
    #[must_use]
    pub fn conectar(&mut self, chat: &str) -> bool {
        if self.canal == TELEGRAM {
            return false;
        }
        self.vincular(chat)
    }

    fn vincular(&mut self, chat: &str) -> bool {
        let chat = chat.trim();
        if !self.escolhido || chat.is_empty() {
            return false;
        }
        if self.vinculo.as_deref() != Some(chat) {
            self.aprovado = false;
            self.vinculo = Some(chat.to_owned());
        }
        true
    }

    /// Vincula o Telegram ao dono que a [`Associacao`] verificou. Sem dono
    /// associado não há vínculo.
    #[must_use]
    pub fn conectar_dono(&mut self, associacao: &Associacao) -> bool {
        match associacao.dono() {
            Some(dono) if self.canal == TELEGRAM => self.vincular(&dono.chat_id.to_string()),
            _ => false,
        }
    }

    /// Reconstrói a situação a partir de um vínculo **já verificado** e
    /// persistido pelo Setup (#2092, item 1 da revisão da #2199).
    ///
    /// A fonte é o arquivo que a casca grava depois do `done` do pareamento do
    /// WhatsApp ou do `/start` do dono do Telegram — nunca a tela. Só Telegram
    /// e WhatsApp têm vínculo próprio; canal desconhecido ou chat que não é
    /// identificador devolve `None`, e sem vínculo não há chat autorizado.
    #[must_use]
    pub fn de_vinculo(canal: &str, chat: &str) -> Option<Self> {
        let canal = canal.trim();
        if canal != TELEGRAM && canal != WHATSAPP {
            return None;
        }
        let mut situacao = Self::escolhido(canal);
        situacao.vincular(chat).then_some(situacao)
    }

    /// Aceita a prova de conversa. Só vale fechada, deste canal e do chat
    /// vinculado; devolve se aprovou.
    #[must_use]
    pub fn aprovar(&mut self, prova: &Prova) -> bool {
        let do_vinculo = self.vinculo.as_deref() == Some(prova.chat.as_str());
        if prova.aprovada() && prova.canal == self.canal && do_vinculo {
            self.aprovado = true;
        }
        self.aprovado
    }

    /// Desconexão, troca de token ou de conta: o vínculo e a prova caem.
    pub fn desconectar(&mut self) {
        self.vinculo = None;
        self.aprovado = false;
    }

    /// Refaz só o teste de conversa, preservando o vínculo.
    pub fn refazer_teste(&mut self) {
        self.aprovado = false;
    }

    pub fn estado(&self) -> Estado {
        match (self.escolhido, self.vinculo.is_some(), self.aprovado) {
            (false, _, _) => Estado::NaoConfigurado,
            (true, false, _) => Estado::Pendente,
            (true, true, false) => Estado::Conectado,
            (true, true, true) => Estado::ConversaAprovada,
        }
    }
}

/// Resumo da etapa de canais: uma linha por canal externo oferecido, inclusive
/// os extras do picker. O chat do app não tem linha — ele sempre existe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resumo {
    pub linhas: Vec<(String, Estado)>,
}

impl Resumo {
    pub fn de(situacoes: &[Situacao]) -> Self {
        Self {
            linhas: situacoes
                .iter()
                .map(|s| (s.canal.clone(), s.estado()))
                .collect(),
        }
    }

    /// Estado de um canal; o que não tem linha não foi configurado.
    pub fn estado(&self, canal: &str) -> Estado {
        self.linhas
            .iter()
            .find(|(id, _)| id == canal)
            .map_or(Estado::NaoConfigurado, |(_, e)| *e)
    }

    /// O usuário ficou só com o chat local (todo canal externo pulado).
    pub fn so_chat_local(&self) -> bool {
        self.linhas
            .iter()
            .all(|(_, e)| *e == Estado::NaoConfigurado)
    }

    /// Há canal escolhido que ainda não chegou a "conversa aprovada".
    pub fn tem_pendencia(&self) -> bool {
        self.linhas
            .iter()
            .any(|(_, e)| matches!(e, Estado::Pendente | Estado::Conectado))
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
