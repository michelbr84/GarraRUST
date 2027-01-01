//! Pedido de confirmacao pendente, guardado no servidor entre turnos (#1343).
//!
//! # O que estava errado
//!
//! O fluxo GAR-187 pausa o turno quando uma ferramenta pede confirmacao e
//! espera o "sim" do humano no turno seguinte. Mas quem decidia se havia um
//! pedido pendente era so o historico: `detect_confirmation_approval` procura
//! um `ToolResult` com marcador na ultima mensagem do lado do usuario. Os
//! canais de producao (gateway, CLI, API compativel com OpenAI) guardam e
//! reidratam o historico como **texto puro** — o `ToolResult` pausado nunca
//! volta no turno seguinte, e o ramo `ToolApproval::Granted` era inalcancavel.
//! A pausa falhava fechada (a ferramenta perguntava de novo para sempre), mas
//! o humano nunca conseguia aprovar.
//!
//! # O que passa a valer
//!
//! Quando o turno pausa, o runtime grava aqui um registro por `(canal,
//! instancia, sessao)`: quem pode aprovar (`sender`), a impressao digital HMAC do pedido
//! e ate quando vale. No turno seguinte, o registro e **retirado** sob um
//! unico lock e so vira aprovacao quando tudo bate:
//!
//! - a mensagem e exatamente uma palavra de aprovacao;
//! - o remetente e o mesmo que estava na sessao quando o turno pausou;
//! - o diretório efetivo é o mesmo do pedido, inclusive ausência (#1912);
//! - so havia um pedido vivo na conversa (#1912): dois turnos sobrepostos que
//!   pausam em pedidos diferentes deixam o "sim" sem dono, e nenhum passa;
//! - a mensagem chegou depois do pedido (#1912): um "ok" que esperava na fila
//!   do canal enquanto o turno rodava foi escrito sem ver pedido nenhum;
//! - o registro nao expirou ([`PENDING_APPROVAL_TTL`]).
//!
//! Qualquer outro desfecho tambem retira o registro: mensagem que nao e
//! aprovacao, "ok" de outro remetente, registro vencido. E a regra do #1340
//! (uma mensagem humana no meio encerra o pedido), aplicada aqui tambem a
//! grupos: o "ok" de outra pessoa nao aprova e ainda cancela o pedido.
//!
//! A aprovacao que sai daqui vale para UMA chamada da ferramenta (#1912):
//! [`ToolApproval::claim`] a gasta, e repetir o pedido no mesmo turno pausa de
//! novo.
//!
//! # Por que em memoria, e nao no banco
//!
//! A impressao digital e um HMAC com chave aleatoria por processo
//! ([`super::approval`]). Um registro que sobrevivesse a um restart nunca mais
//! casaria, e recunha-lo enfraqueceria a regra documentada de que reiniciar
//! o gateway faz o humano confirmar de novo. Entao o registro dura entre
//! turnos, nao entre processos.
//!
//! # O que NAO e guardado
//!
//! O assunto cru do pedido (o comando do bash, que pode ter segredo) nunca
//! entra aqui: so o nome da ferramenta e o HMAC. Log so leva ferramenta e
//! canal.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::approval::{ApprovalFingerprint, ToolApproval};

/// Por quanto tempo um pedido pausado espera o "sim" do humano.
pub const PENDING_APPROVAL_TTL: Duration = Duration::from_secs(300);

/// Quantos pedidos pendentes o processo guarda ao mesmo tempo. Passando
/// disso, o mais antigo sai — o humano dele e perguntado de novo, que e o
/// lado certo para errar.
pub const PENDING_APPROVAL_CAPACITY: usize = 4096;

/// As palavras que contam como aprovacao, comparadas com a mensagem inteira
/// (sem espacos nas pontas, em minusculas). "ok, mas antes..." nao e
/// aprovacao.
const APPROVAL_WORDS: [&str; 7] = [
    "sim",
    "yes",
    "confirmar",
    "confirma",
    "proceed",
    "ok",
    "approve",
];

/// A mensagem do humano e, inteira, uma palavra de aprovacao?
pub fn is_approval_word(user_text: &str) -> bool {
    let text = user_text.trim().to_lowercase();
    APPROVAL_WORDS.iter().any(|w| text == *w)
}

/// Quem pode aprovar um pedido pausado, e onde.
///
/// Um caminho so opta por este registro quando tem um remetente **derivado
/// pelo servidor** (id da plataforma do canal, `sub` do JWT, nonce da
/// conexao) — nunca um valor que o cliente escolhe. Sem escopo, o turno usa
/// a deteccao antiga pelo historico, exatamente como antes.
///
/// O `Debug` nao mostra o remetente: ele e um telefone no WhatsApp e no
/// Signal, um user id nas outras plataformas (PII, regra absoluta 6), e o
/// `ExecContext` que carrega o escopo tambem e `Debug`.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct ApprovalScope {
    channel: String,
    /// Qual conexao do canal recebeu a mensagem (#1912): dois bots do mesmo
    /// tipo na config dividem a sessao, mas nao a conversa que o humano le.
    /// Vazio = o chamador nao tem instancias.
    instance: String,
    session_id: String,
    sender: String,
}

/// Como o remetente aparece num `Debug`: so o tamanho. Um hash curto de um
/// telefone seria revertido por forca bruta.
struct Redigido(usize);

impl std::fmt::Debug for Redigido {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "<redigido: {} bytes>", self.0)
    }
}

impl std::fmt::Debug for ApprovalScope {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ApprovalScope")
            .field("channel", &self.channel)
            .field("instance", &self.instance)
            // Em WhatsApp, Signal e LINE o id de sessao carrega o remetente
            // (`whatsapp-<telefone>`); passa pela mesma mascara do log.
            .field(
                "session_id",
                &garraia_security::mascarar_numeros_longos(&self.session_id),
            )
            .field("sender", &Redigido(self.sender.len()))
            .finish()
    }
}

impl ApprovalScope {
    /// Monta o escopo. Devolve `None` se qualquer campo vier vazio: um
    /// remetente vazio seria o mesmo para todo mundo sem identidade, e ai o
    /// "sim" de qualquer um aprovaria. Sem escopo o caminho continua como
    /// hoje, e a pausa e terminal.
    pub fn new(channel: &str, session_id: &str, sender: &str) -> Option<Self> {
        let channel = channel.trim();
        let session_id = session_id.trim();
        let sender = sender.trim();
        if channel.is_empty() || session_id.is_empty() || sender.is_empty() {
            return None;
        }
        Some(Self {
            channel: channel.to_string(),
            instance: String::new(),
            session_id: session_id.to_string(),
            sender: sender.to_string(),
        })
    }

    /// O mesmo escopo, preso a uma instancia do canal (#1912): o nome da
    /// entrada em `channels` na config, unico por processo. Instancia vazia
    /// devolve `None` — ela se confundiria com o escopo sem instancia, e o
    /// lado certo para errar e a pausa terminal.
    pub fn in_instance(mut self, instance: &str) -> Option<Self> {
        let instance = instance.trim();
        if instance.is_empty() {
            return None;
        }
        self.instance = instance.to_string();
        Some(self)
    }

    pub fn channel(&self) -> &str {
        &self.channel
    }

    /// A instancia do canal; vazio quando o chamador nao tem instancias.
    pub fn instance(&self) -> &str {
        &self.instance
    }

    pub fn session_id(&self) -> &str {
        &self.session_id
    }

    pub fn sender(&self) -> &str {
        &self.sender
    }

    fn key(&self) -> Chave {
        (
            self.channel.clone(),
            self.instance.clone(),
            self.session_id.clone(),
        )
    }
}

/// `(canal, instancia, sessao)`: a conversa em que o pedido foi mostrado.
type Chave = (String, String, String);

/// Um pedido pausado esperando aprovacao. `Debug` manual pelo mesmo motivo
/// do [`ApprovalScope`]: o remetente nao aparece.
#[derive(Clone)]
struct PendingApproval {
    sender: String,
    workspace: Option<String>,
    tool: String,
    fingerprint: ApprovalFingerprint,
    /// Outro pedido, diferente deste, estava vivo na mesma conversa quando
    /// este chegou (#1912). Um "sim" nao diz a qual dos dois responde.
    ambiguo: bool,
    created_at: Instant,
    expires_at: Instant,
}

impl PendingApproval {
    /// O mesmo pedido: quem pode aprovar, onde e o que. Pergunta-lo de novo
    /// nao cria duvida sobre o que o "sim" aprova.
    fn mesmo_pedido(&self, outro: &Self) -> bool {
        self.sender == outro.sender
            && self.workspace == outro.workspace
            && self.tool == outro.tool
            && self.fingerprint == outro.fingerprint
    }
}

impl std::fmt::Debug for PendingApproval {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PendingApproval")
            .field("sender", &Redigido(self.sender.len()))
            .field("tool", &self.tool)
            .field("fingerprint", &self.fingerprint)
            .field("ambiguo", &self.ambiguo)
            .field("created_at", &self.created_at)
            .field("expires_at", &self.expires_at)
            .finish()
    }
}

/// Os pedidos pausados do processo, no maximo um por `(canal, instancia,
/// sessao)`.
///
/// `Debug` manual: a chave do mapa carrega a sessao, e a sessao pode
/// carregar o telefone do remetente. O dump mostra so quantos pedidos ha.
pub struct PendingApprovals {
    inner: Mutex<HashMap<Chave, PendingApproval>>,
    ttl: Duration,
    capacity: usize,
}

impl std::fmt::Debug for PendingApprovals {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let pendentes = self
            .inner
            .lock()
            .map(|m| m.len())
            .unwrap_or_else(|e| e.into_inner().len());
        f.debug_struct("PendingApprovals")
            .field("pendentes", &pendentes)
            .field("ttl", &self.ttl)
            .field("capacity", &self.capacity)
            .finish()
    }
}

impl Default for PendingApprovals {
    fn default() -> Self {
        Self::new()
    }
}

impl PendingApprovals {
    pub fn new() -> Self {
        Self::with_limits(PENDING_APPROVAL_TTL, PENDING_APPROVAL_CAPACITY)
    }

    /// Para os testes: TTL e capacidade menores. Capacidade zero vira um.
    pub fn with_limits(ttl: Duration, capacity: usize) -> Self {
        Self {
            inner: Mutex::new(HashMap::new()),
            ttl,
            capacity: capacity.max(1),
        }
    }

    /// O lock sem panico. Se uma thread morreu segurando o lock, o mapa pode
    /// estar pela metade: descarta todos os pedidos (cada humano e
    /// perguntado de novo) em vez de confiar no que sobrou.
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<Chave, PendingApproval>> {
        match self.inner.lock() {
            Ok(guard) => guard,
            Err(poisoned) => {
                let mut guard = poisoned.into_inner();
                guard.clear();
                self.inner.clear_poison();
                guard
            }
        }
    }

    /// Grava o pedido que acabou de pausar o turno.
    ///
    /// Todo turno retira o pedido da conversa ao comecar, entao encontrar um
    /// ainda vivo aqui so acontece quando dois turnos se sobrepoem. Se os dois
    /// pedidos sao diferentes, o registro fica ambiguo: o "sim" seguinte nao
    /// aprova nenhum e o humano e perguntado de novo (#1912). Valer o ultimo
    /// aprovaria um pedido que ele pode nem ter lido.
    pub fn register(
        &self,
        scope: &ApprovalScope,
        tool: &str,
        fingerprint: ApprovalFingerprint,
        now: Instant,
    ) {
        self.register_in_workspace(scope, None, tool, fingerprint, now);
    }

    /// Vincula o pedido ao diretório efetivo do turno, sem expô-lo no log.
    /// `None` é um escopo distinto de qualquer diretório declarado.
    pub fn register_in_workspace(
        &self,
        scope: &ApprovalScope,
        workspace: Option<&str>,
        tool: &str,
        fingerprint: ApprovalFingerprint,
        now: Instant,
    ) {
        let mut map = self.lock();
        map.retain(|_, p| now < p.expires_at);
        let key = scope.key();
        if !map.contains_key(&key) && map.len() >= self.capacity {
            let oldest = map
                .iter()
                .min_by_key(|(_, p)| p.created_at)
                .map(|(k, _)| k.clone());
            if let Some(k) = oldest {
                map.remove(&k);
            }
        }
        let mut novo = PendingApproval {
            sender: scope.sender.clone(),
            workspace: workspace.map(str::to_string),
            tool: tool.to_string(),
            fingerprint,
            ambiguo: false,
            created_at: now,
            expires_at: now + self.ttl,
        };
        novo.ambiguo = map
            .get(&key)
            .is_some_and(|vivo| vivo.ambiguo || !vivo.mesmo_pedido(&novo));
        tracing::info!(
            channel = %scope.channel,
            tool = %tool,
            ambiguo = novo.ambiguo,
            "aprovacao pendente registrada"
        );
        map.insert(key, novo);
    }

    /// Resolve a mensagem de agora contra o pedido pendente desta
    /// `(canal, instancia, sessao)`. O registro sai do mapa em TODO desfecho — por isso
    /// um "sim" repetido nao aprova duas vezes, e uma mensagem humana
    /// qualquer encerra o pedido.
    pub fn resolve(&self, scope: &ApprovalScope, user_text: &str, now: Instant) -> ToolApproval {
        self.resolve_in_workspace(scope, None, user_text, now)
    }

    /// Uma troca de workspace também consome e recusa a pendência anterior.
    /// Comparação exata do diretório efetivo, não identidade de inode.
    pub fn resolve_in_workspace(
        &self,
        scope: &ApprovalScope,
        workspace: Option<&str>,
        user_text: &str,
        now: Instant,
    ) -> ToolApproval {
        self.resolve_received_at(scope, workspace, user_text, None, now)
    }

    /// O mesmo que [`Self::resolve_in_workspace`], para uma mensagem que pode
    /// ter esperado numa fila (#1912). `received_at` e quando ela chegou; se
    /// foi antes do pedido, ela o encerra sem aprovar. `None` = sem fila.
    pub fn resolve_received_at(
        &self,
        scope: &ApprovalScope,
        workspace: Option<&str>,
        user_text: &str,
        received_at: Option<Instant>,
        now: Instant,
    ) -> ToolApproval {
        let Some(pending) = self.lock().remove(&scope.key()) else {
            return ToolApproval::None;
        };
        if pending.workspace.as_deref() != workspace {
            tracing::info!(
                channel = %scope.channel,
                tool = %pending.tool,
                "aprovacao pendente recusada: workspace diferente do que pausou"
            );
            return ToolApproval::None;
        }
        if !is_approval_word(user_text) {
            tracing::info!(
                channel = %scope.channel,
                tool = %pending.tool,
                "aprovacao pendente encerrada: mensagem nao e aprovacao"
            );
            return ToolApproval::None;
        }
        if pending.sender != scope.sender {
            tracing::warn!(
                channel = %scope.channel,
                tool = %pending.tool,
                "aprovacao pendente recusada: remetente diferente do que pausou"
            );
            return ToolApproval::None;
        }
        if received_at.is_some_and(|chegou| chegou <= pending.created_at) {
            tracing::warn!(
                channel = %scope.channel,
                tool = %pending.tool,
                "aprovacao pendente recusada: a mensagem chegou antes do pedido"
            );
            return ToolApproval::None;
        }
        if now >= pending.expires_at {
            tracing::info!(
                channel = %scope.channel,
                tool = %pending.tool,
                "aprovacao pendente recusada: expirou"
            );
            return ToolApproval::None;
        }
        if pending.ambiguo {
            tracing::warn!(
                channel = %scope.channel,
                tool = %pending.tool,
                "aprovacao pendente recusada: havia mais de um pedido na conversa"
            );
            return ToolApproval::None;
        }
        ToolApproval::granted_for(&pending.fingerprint)
    }

    /// Quantos pedidos estao guardados agora (vencidos inclusive, ate a
    /// proxima escrita varre-los).
    pub fn len(&self) -> usize {
        self.lock().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Sondagem conservadora antes de resolver o workspace preguiçoso.
    /// Não concede nem consome aprovação; a resolução atômica decide depois.
    pub fn has_pending_for(&self, scope: &ApprovalScope) -> bool {
        self.lock().contains_key(&scope.key())
    }
}

#[cfg(test)]
mod tests;
