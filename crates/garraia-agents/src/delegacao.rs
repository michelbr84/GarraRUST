//! Autorizacao transitiva entre agentes: uma solicitacao delegada nunca tem
//! mais permissao do que a solicitacao que a originou.
//!
//! Tres pecas, usadas por TODAS as superficies (gateway e canais, MCP stdio,
//! MCP HTTP, CLI):
//!
//! - [`NivelDeAcesso`]: `consultation` < `read_only` < `restricted_execution`.
//!   O que cada nivel pode ter sai de [`NivelDeAcesso::permite_tool`], uma
//!   lista de PERMITIDAS.
//! - [`Concessao`]: o que uma solicitacao pode fazer — quem pediu, de onde,
//!   qual tarefa, em que diretorio, com que nivel e tools, ate quando, e por
//!   quais agentes ja passou. Quem a monta e codigo da infraestrutura; o
//!   modelo nao a escreve nem a le. [`Concessao::derivar`] so ATENUA: pedir
//!   mais do que a concessao de origem tem e recusa, nao corte silencioso.
//! - O selo ([`Concessao::selar`] / [`Concessao::abrir`]): HMAC-SHA256 com uma
//!   chave que so os processos do operador leem. Uma concessao que cruza
//!   processo chega selada; adulterada, vencida ou em ciclo, e recusada.
//!
//! Um servidor MCP externo (outro agente incluso) entra numa superficie pelo
//! nivel que o OPERADOR declarou para ele ([`servidor_cabe_no_nivel`]): sem
//! declaracao ele NAO entra em superficie nenhuma dirigida por um modelo —
//! nao se sabe o que ha do outro lado, e o que ha roda fora do sandbox de
//! quem chama. E assim que um turno do Telegram deixa de alcancar, por uma
//! ponte, o terminal de outro agente.

use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;

/// Nivel de acesso de uma solicitacao. A ordem e a de privilegio.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum NivelDeAcesso {
    /// So conversa com o LLM: sem arquivo, sem terminal, sem delegacao que
    /// execute.
    #[serde(rename = "consultation")]
    Consulta,
    /// Leitura de arquivo dentro do diretorio autorizado. Sem escrita, sem
    /// terminal, sem rede.
    #[serde(rename = "read_only")]
    SomenteLeitura,
    /// O conjunto do agente, com `bash`/`run_tests` so dentro de um sandbox
    /// verificado ([`crate::isolamento`]). Padrao de quem constroi as opcoes
    /// sem dizer o nivel, porque o que REGISTRA a tool e a exposicao, nao
    /// este valor.
    #[default]
    #[serde(rename = "restricted_execution")]
    ExecucaoRestrita,
}

/// Tools que so leem, dentro do jail das file tools.
const TOOLS_DE_LEITURA: &[&str] = &["file_read"];

impl NivelDeAcesso {
    /// `consultation` | `read_only` | `restricted_execution` (sem distinguir
    /// maiusculas; `-` vale como `_`). `None` para qualquer outra coisa: quem
    /// chama decide o fail-closed.
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().replace('-', "_").as_str() {
            "consultation" => Some(Self::Consulta),
            "read_only" => Some(Self::SomenteLeitura),
            "restricted_execution" => Some(Self::ExecucaoRestrita),
            _ => None,
        }
    }

    /// Nome estavel, o mesmo que [`Self::parse`] aceita.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Consulta => "consultation",
            Self::SomenteLeitura => "read_only",
            Self::ExecucaoRestrita => "restricted_execution",
        }
    }

    /// Lista de PERMITIDAS, nao de proibidas: uma tool nova nasce fora da
    /// leitura ate alguem coloca-la em [`TOOLS_DE_LEITURA`] de proposito.
    pub fn permite_tool(self, nome: &str) -> bool {
        match self {
            Self::Consulta => false,
            Self::SomenteLeitura => TOOLS_DE_LEITURA.contains(&nome),
            Self::ExecucaoRestrita => true,
        }
    }

    /// O nivel pode escrever arquivo?
    pub fn escreve(self) -> bool {
        self == Self::ExecucaoRestrita
    }
}

/// O nivel que o operador declarou para um servidor MCP externo
/// (`delegation_level` no `mcp.json`). `None` = sem declaracao, ou um valor
/// que nao se entende.
pub fn nivel_declarado(declarado: Option<&str>) -> Option<NivelDeAcesso> {
    declarado.and_then(NivelDeAcesso::parse)
}

/// Um servidor MCP so entra numa superficie cujo nivel cobre o que o operador
/// declarou para ele. Sem declaracao ele nao cabe em nivel nenhum: o que ele
/// faz roda no processo DELE, fora do jail e do sandbox de quem chama, entao
/// nem uma superficie que pode executar codigo (confinado) pode presumir que
/// ele esta confinado. `restricted_execution` declarado e o operador
/// afirmando que o servidor se confina sozinho.
pub fn servidor_cabe_no_nivel(declarado: Option<&str>, superficie: NivelDeAcesso) -> bool {
    nivel_declarado(declarado).is_some_and(|n| n <= superficie)
}

/// Chave do `_meta` de um `tools/call` em que a concessao selada viaja.
pub const META_DA_CONCESSAO: &str = "garraia/delegation";

/// Tool reservada com que um servidor MCP PROVA que aplica concessoes: quem
/// chama manda um nonce, o servidor devolve o nivel maximo que aplica e o
/// HMAC dos dois com a chave da instalacao ([`atestado`]). Um servidor que
/// nao a tem, ou que responde com outra chave, nao comprova nada — e nao
/// recebe delegacao, diga o operador o que disser no `mcp.json`.
pub const TOOL_DE_ATESTADO: &str = "garraia_delegation_attest";

fn hmac_hex(chave: &[u8], texto: &str) -> Option<String> {
    if chave.len() < 16 {
        return None;
    }
    let mut mac = Hmac::<Sha256>::new_from_slice(chave).ok()?;
    mac.update(texto.as_bytes());
    Some(
        mac.finalize()
            .into_bytes()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect(),
    )
}

/// O atestado de um servidor para o `nonce` de quem chama: o HMAC cobre o
/// nonce, o nivel maximo que ele aplica, o nome do agente e a versao dele.
pub fn atestado(
    chave: &[u8],
    nonce: &str,
    nivel_maximo: NivelDeAcesso,
    agente: &str,
    versao: &str,
) -> Option<String> {
    hmac_hex(
        chave,
        &format!(
            "garraia-attest-v2|{nonce}|{}|{agente}|{versao}",
            nivel_maximo.as_str()
        ),
    )
}

/// O que um servidor provou em [`TOOL_DE_ATESTADO`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Atestado {
    /// Nivel maximo que o destino diz aplicar.
    pub nivel: NivelDeAcesso,
    /// Identidade do agente: e o destinatario das concessoes.
    pub agente: String,
    /// Versao do agente, para auditoria.
    pub versao: String,
}

/// Confere a resposta de [`TOOL_DE_ATESTADO`]: JSON
/// `{"max_level", "agent", "version", "mac"}`. `None` para qualquer coisa que
/// nao confira — inclusive identidade vazia ou com separador.
pub fn confere_atestado(chave: &[u8], nonce: &str, resposta: &str) -> Option<Atestado> {
    let v: serde_json::Value = serde_json::from_str(resposta.trim()).ok()?;
    let nivel = NivelDeAcesso::parse(v.get("max_level")?.as_str()?)?;
    let agente = v.get("agent")?.as_str()?;
    let versao = v.get("version")?.as_str()?;
    let limpo = |t: &str| !t.is_empty() && t.len() <= 64 && !t.contains('|');
    if !limpo(agente) || !limpo(versao) {
        return None;
    }
    let mac = v.get("mac")?.as_str()?;
    let esperado = atestado(chave, nonce, nivel, agente, versao)?;
    // Comparacao sem atalho no primeiro byte diferente.
    let iguais = esperado.len() == mac.len()
        && esperado
            .bytes()
            .zip(mac.bytes())
            .fold(0u8, |acc, (a, b)| acc | (a ^ b))
            == 0;
    iguais.then(|| Atestado {
        nivel,
        agente: agente.to_string(),
        versao: versao.to_string(),
    })
}

/// O que um servidor MCP e, para a politica. E o operador quem classifica
/// (`kind` no `mcp.json`); sem classificacao o servidor e desconhecido e nao
/// entra em superficie dirigida por modelo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CategoriaMcp {
    /// Servidor MCP convencional (busca, calendario, banco, n8n...): protocolo
    /// padrao, sem atestado proprietario. Entra pelas tools que o operador
    /// autorizou uma a uma, e nunca recebe concessao de delegacao.
    Padrao,
    /// Ponte para outro agente: identidade atestada, concessao em toda
    /// chamada, nivel dentro do da superficie.
    Agente,
    /// Executa comando ou codigo: so numa superficie que pode executar
    /// (sandbox verificado) e com o mesmo atestado e concessao do agente.
    Execucao,
}

impl CategoriaMcp {
    /// `standard` | `agent` | `execution`. `None` para o resto.
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "standard" => Some(Self::Padrao),
            "agent" => Some(Self::Agente),
            "execution" => Some(Self::Execucao),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Padrao => "standard",
            Self::Agente => "agent",
            Self::Execucao => "execution",
        }
    }
}

/// O que o operador declarou para um servidor no `mcp.json`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeclaracaoDoServidor {
    /// `kind`: `standard`, `agent` ou `execution`.
    pub categoria: Option<String>,
    /// `delegation_level`, para `agent` e `execution`.
    pub nivel: Option<String>,
    /// `write_tools`: as tools que o operador autoriza a escrever ou a ter
    /// efeito externo. As demais de `allowed_tools` sao de leitura.
    pub tools_de_escrita: Vec<String>,
    /// `trust_local_process`: o operador aceita que este programa LOCAL rode
    /// com os direitos do usuario. Sem isto, um servidor `standard` por stdio
    /// nao entra: um processo local alcanca tudo o que o usuario alcanca, seja
    /// qual for o rotulo.
    pub processo_local_confiado: bool,
    /// `agent_id`: a identidade que o atestado tem de trazer. Ausente, vale a
    /// que o servidor atestar.
    pub agente: Option<String>,
}

/// Uma tool de servidor `standard` entra? So a que o operador listou em
/// `allowed_tools`; e, fora de `write_tools`, so se o proprio servidor nao a
/// marcar como escrita. As anotacoes do servidor nunca AMPLIAM nada (sao
/// dele, nao do operador): servem so para recusar a tool que ele mesmo diz
/// que escreve e que o operador autorizou como leitura.
pub fn tool_padrao_autorizada(
    nome: &str,
    autorizadas: &[String],
    de_escrita: &[String],
    read_only_hint: Option<bool>,
    destructive_hint: Option<bool>,
) -> bool {
    if !autorizadas.iter().any(|t| t == nome) {
        return false;
    }
    if de_escrita.iter().any(|t| t == nome) {
        return true;
    }
    read_only_hint != Some(false) && destructive_hint != Some(true)
}

/// A impressao digital do que o modelo le de uma tool (descricao e schema).
/// Se muda depois de autorizada, a tool sai: o operador autorizou outra coisa.
pub fn impressao_da_tool(descricao: Option<&str>, schema: &serde_json::Value) -> String {
    use sha2::Digest;
    let mut h = Sha256::new();
    h.update(descricao.unwrap_or("").as_bytes());
    h.update([0u8]);
    h.update(schema.to_string().as_bytes());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// Concessoes de uso unico ja apresentadas a este processo, ate vencerem.
/// Reapresentar a mesma e recusa ([`RecusaDeDelegacao::Reutilizada`]).
#[derive(Debug, Default)]
pub struct RegistroDeUso {
    vistas: std::sync::Mutex<std::collections::HashMap<String, u64>>,
}

impl RegistroDeUso {
    /// Marca a concessao como usada. `Err` se ja foi, ou se nao tem id.
    pub fn usar(&self, c: &Concessao, agora: u64) -> Result<(), RecusaDeDelegacao> {
        if c.id.is_empty() {
            return Err(RecusaDeDelegacao::SeloInvalido);
        }
        let mut vistas = self
            .vistas
            .lock()
            .map_err(|_| RecusaDeDelegacao::SeloInvalido)?;
        vistas.retain(|_, expira| *expira > agora);
        if vistas.contains_key(&c.id) {
            return Err(RecusaDeDelegacao::Reutilizada);
        }
        vistas.insert(c.id.clone(), c.expira_em);
        Ok(())
    }
}

/// Quantos agentes uma solicitacao pode atravessar.
pub const PROFUNDIDADE_MAXIMA: usize = 4;

/// Por que uma concessao nao foi aceita ou nao pode ser derivada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecusaDeDelegacao {
    /// O selo nao confere, o formato nao e o esperado, ou nao ha chave.
    SeloInvalido,
    /// Passou do prazo.
    Expirada,
    /// Concessao de uso unico apresentada pela segunda vez.
    Reutilizada,
    /// O destinatario ja esta na cadeia.
    Ciclo,
    /// A cadeia passou de [`PROFUNDIDADE_MAXIMA`].
    ProfundidadeExcedida,
    /// Pediu nivel acima do da origem.
    AmpliaNivel,
    /// Pediu tool que a origem nao tem, ou que o nivel nao permite.
    AmpliaTools,
    /// Pediu diretorio fora do da origem.
    AmpliaWorkspace,
    /// Pediu escrita, rede, prazo ou teto de tempo que a origem nao tem.
    AmpliaLimites,
}

impl RecusaDeDelegacao {
    /// Frase curta e fixa, sem dado da solicitacao.
    pub fn descricao(&self) -> &'static str {
        match self {
            Self::SeloInvalido => "concessao de delegacao com selo invalido",
            Self::Expirada => "concessao de delegacao expirada",
            Self::Reutilizada => "concessao de delegacao ja utilizada",
            Self::Ciclo => "delegacao circular: o destinatario ja esta na cadeia",
            Self::ProfundidadeExcedida => "cadeia de delegacao longa demais",
            Self::AmpliaNivel => "a delegacao pede nivel de acesso acima do da origem",
            Self::AmpliaTools => "a delegacao pede ferramenta que a origem nao tem",
            Self::AmpliaWorkspace => "a delegacao pede diretorio fora do da origem",
            Self::AmpliaLimites => "a delegacao pede escrita, rede ou prazo que a origem nao tem",
        }
    }
}

impl std::fmt::Display for RecusaDeDelegacao {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.descricao())
    }
}

/// O que uma solicitacao pode fazer. Ver o modulo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Concessao {
    /// Identificador unico desta concessao (cada derivacao ganha um novo).
    #[serde(default)]
    pub id: String,
    /// Agente que fez esta solicitacao (o ultimo da cadeia).
    pub solicitante: String,
    /// Superficie em que a solicitacao nasceu (`telegram`, `mcp-stdio`, ...).
    pub origem: String,
    /// Identificador da tarefa, o mesmo em toda a cadeia.
    pub tarefa: String,
    /// Diretorio autorizado. `None` = nenhum arquivo.
    pub workspace: Option<String>,
    /// Nivel de acesso.
    pub nivel: NivelDeAcesso,
    /// Tools permitidas. `None` = todas as que o nivel permite.
    pub tools: Option<Vec<String>>,
    /// Pode escrever arquivo.
    pub escrita: bool,
    /// Pode usar tool de rede.
    pub rede: bool,
    /// Teto de tempo de uma execucao, em segundos.
    pub teto_segundos: u64,
    /// Validade (segundos desde a epoca Unix).
    pub expira_em: u64,
    /// Agentes que a solicitacao ja atravessou, do primeiro ao solicitante.
    pub cadeia: Vec<String>,
}

/// O que um agente pede ao delegar. Tudo aqui e teto pedido: [`Concessao::derivar`]
/// recusa o que passar da origem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PedidoDeDelegacao {
    pub nivel: NivelDeAcesso,
    pub tools: Option<Vec<String>>,
    pub workspace: Option<String>,
    pub escrita: bool,
    pub rede: bool,
    pub teto_segundos: u64,
    pub expira_em: u64,
}

/// Agora, em segundos Unix.
pub fn agora() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(u64::MAX)
}

/// `dentro` e o proprio `raiz` ou esta abaixo dele? Comparacao por
/// componente, sem tocar no disco: `..` e caminho relativo nunca estao dentro.
///
/// "Com raiz" (`has_root`), e nao `is_absolute`: a concessao e texto que
/// cruza processos, e no Windows um caminho com raiz e sem letra de unidade
/// (`/ws/x`) nao e "absoluto" para a `std`. O prefixo de unidade, quando ha,
/// entra na comparacao como qualquer componente.
fn caminho_dentro(dentro: &str, raiz: &str) -> bool {
    use std::path::{Component, Path};
    fn limpo(p: &str) -> Option<Vec<Component<'_>>> {
        let p = Path::new(p);
        (p.has_root()
            && p.components().all(|c| {
                matches!(
                    c,
                    Component::Prefix(_) | Component::RootDir | Component::Normal(_)
                )
            }))
        .then(|| p.components().collect())
    }
    match (limpo(dentro), limpo(raiz)) {
        (Some(d), Some(r)) => d.len() >= r.len() && d[..r.len()] == r[..],
        _ => false,
    }
}

impl Concessao {
    /// A concessao de uma solicitacao que nasce numa superficie. So codigo
    /// da infraestrutura chama isto.
    #[allow(clippy::too_many_arguments)]
    pub fn raiz(
        agente: &str,
        origem: &str,
        tarefa: &str,
        workspace: Option<String>,
        nivel: NivelDeAcesso,
        teto_segundos: u64,
        expira_em: u64,
    ) -> Self {
        Self {
            id: uuid::Uuid::new_v4().simple().to_string(),
            solicitante: agente.to_string(),
            origem: origem.to_string(),
            tarefa: tarefa.to_string(),
            workspace: if nivel == NivelDeAcesso::Consulta {
                None
            } else {
                workspace
            },
            nivel,
            tools: None,
            escrita: nivel.escreve(),
            rede: nivel == NivelDeAcesso::ExecucaoRestrita,
            teto_segundos,
            expira_em,
            cadeia: vec![agente.to_string()],
        }
    }

    /// A concessao esta dentro da validade em `agora`?
    pub fn valida_em(&self, agora: u64) -> bool {
        agora < self.expira_em
    }

    /// Esta concessao permite a tool `nome`? Nivel E lista, os dois.
    pub fn permite_tool(&self, nome: &str) -> bool {
        self.nivel.permite_tool(nome)
            && self
                .tools
                .as_ref()
                .is_none_or(|t| t.iter().any(|x| x == nome))
    }

    /// A concessao que `destinatario` recebe. So atenua: qualquer campo do
    /// pedido acima do desta concessao e recusa.
    pub fn derivar(
        &self,
        destinatario: &str,
        pedido: &PedidoDeDelegacao,
        agora: u64,
    ) -> Result<Concessao, RecusaDeDelegacao> {
        use RecusaDeDelegacao as R;
        if !self.valida_em(agora) {
            return Err(R::Expirada);
        }
        if self.cadeia.iter().any(|a| a == destinatario) {
            return Err(R::Ciclo);
        }
        if self.cadeia.len() >= PROFUNDIDADE_MAXIMA {
            return Err(R::ProfundidadeExcedida);
        }
        if pedido.nivel > self.nivel {
            return Err(R::AmpliaNivel);
        }
        let tools = match (&pedido.tools, &self.tools) {
            (Some(p), _)
                if p.iter()
                    .any(|t| !self.permite_tool(t) || !pedido.nivel.permite_tool(t)) =>
            {
                return Err(R::AmpliaTools);
            }
            (Some(p), _) => Some(p.clone()),
            (None, Some(minhas)) => Some(
                minhas
                    .iter()
                    .filter(|t| pedido.nivel.permite_tool(t))
                    .cloned()
                    .collect(),
            ),
            (None, None) => None,
        };
        let workspace = match (&pedido.workspace, &self.workspace) {
            (None, _) => None,
            (Some(_), None) => return Err(R::AmpliaWorkspace),
            (Some(p), Some(meu)) if caminho_dentro(p, meu) => Some(p.clone()),
            _ => return Err(R::AmpliaWorkspace),
        };
        if pedido.nivel == NivelDeAcesso::Consulta && workspace.is_some() {
            return Err(R::AmpliaWorkspace);
        }
        if (pedido.escrita && !(self.escrita && pedido.nivel.escreve()))
            || (pedido.rede && !self.rede)
            || pedido.teto_segundos > self.teto_segundos
            || pedido.expira_em > self.expira_em
        {
            return Err(R::AmpliaLimites);
        }
        let mut cadeia = self.cadeia.clone();
        cadeia.push(destinatario.to_string());
        Ok(Concessao {
            id: uuid::Uuid::new_v4().simple().to_string(),
            solicitante: destinatario.to_string(),
            origem: self.origem.clone(),
            tarefa: self.tarefa.clone(),
            workspace,
            nivel: pedido.nivel,
            tools,
            escrita: pedido.escrita,
            rede: pedido.rede,
            teto_segundos: pedido.teto_segundos,
            expira_em: pedido.expira_em,
            cadeia,
        })
    }

    /// `<base64url(json)>.<hex(hmac)>`. Chave vazia nao sela nada.
    pub fn selar(&self, chave: &[u8]) -> Result<String, RecusaDeDelegacao> {
        use base64::Engine;
        if chave.len() < 16 {
            return Err(RecusaDeDelegacao::SeloInvalido);
        }
        let corpo = serde_json::to_vec(self).map_err(|_| RecusaDeDelegacao::SeloInvalido)?;
        let corpo = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(corpo);
        let mut mac =
            Hmac::<Sha256>::new_from_slice(chave).map_err(|_| RecusaDeDelegacao::SeloInvalido)?;
        mac.update(corpo.as_bytes());
        let selo: String = mac
            .finalize()
            .into_bytes()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        Ok(format!("{corpo}.{selo}"))
    }

    /// Abre uma concessao selada que chegou a `eu`. Recusa selo que nao
    /// confere, prazo vencido, ciclo (`eu` ja na cadeia antes do fim) e cadeia
    /// longa. O que volta e o que o remetente concedeu — quem recebe ainda
    /// aplica o proprio teto com [`Concessao::limitada_a`].
    pub fn abrir(
        selada: &str,
        chave: &[u8],
        eu: &str,
        agora: u64,
    ) -> Result<Concessao, RecusaDeDelegacao> {
        use RecusaDeDelegacao as R;
        use base64::Engine;
        if chave.len() < 16 {
            return Err(R::SeloInvalido);
        }
        let (corpo, selo) = selada.trim().split_once('.').ok_or(R::SeloInvalido)?;
        let selo: Vec<u8> = (0..selo.len())
            .step_by(2)
            .map(|i| {
                selo.get(i..i + 2)
                    .and_then(|h| u8::from_str_radix(h, 16).ok())
            })
            .collect::<Option<_>>()
            .ok_or(R::SeloInvalido)?;
        let mut mac = Hmac::<Sha256>::new_from_slice(chave).map_err(|_| R::SeloInvalido)?;
        mac.update(corpo.as_bytes());
        // Comparacao em tempo constante.
        mac.verify_slice(&selo).map_err(|_| R::SeloInvalido)?;
        let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(corpo)
            .map_err(|_| R::SeloInvalido)?;
        let c: Concessao = serde_json::from_slice(&bytes).map_err(|_| R::SeloInvalido)?;
        if !c.valida_em(agora) {
            return Err(R::Expirada);
        }
        if c.cadeia.len() > PROFUNDIDADE_MAXIMA {
            return Err(R::ProfundidadeExcedida);
        }
        // O destinatario e o ultimo da cadeia; se aparece antes, a solicitacao
        // ja passou por ele.
        let (ultimo, antes) = c.cadeia.split_last().ok_or(R::SeloInvalido)?;
        if ultimo != eu || ultimo != &c.solicitante {
            return Err(R::SeloInvalido);
        }
        if antes.iter().any(|a| a == eu) {
            return Err(R::Ciclo);
        }
        Ok(c)
    }

    /// Esta concessao cortada pelo teto de quem a recebeu: o menor nivel, e
    /// escrita/rede so se os dois lados tem. Nunca amplia.
    pub fn limitada_a(mut self, teto: NivelDeAcesso) -> Concessao {
        self.nivel = self.nivel.min(teto);
        self.escrita &= self.nivel.escreve();
        self.rede &= self.nivel == NivelDeAcesso::ExecucaoRestrita;
        if self.nivel == NivelDeAcesso::Consulta {
            self.workspace = None;
        }
        self
    }

    /// `dir` esta dentro do diretorio autorizado?
    pub fn permite_diretorio(&self, dir: &str) -> bool {
        self.workspace
            .as_deref()
            .is_some_and(|w| caminho_dentro(dir, w))
    }
}

#[cfg(test)]
mod tests;
