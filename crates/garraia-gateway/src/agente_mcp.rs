//! #1615 — o núcleo do `garra_agent`: o agente completo, one-shot, com tools.
//!
//! Mora no `garraia-gateway` para ser usado pelos dois lados da mesma ferramenta:
//! o servidor stdio (`garra mcp-server`, na CLI) e a ponte MCP HTTP
//! (`POST /mcp`). A CLI depende do gateway, nunca o contrario; por isso o núcleo
//! desce para cá, do mesmo jeito que o `garraia-ask` (#1612) desceu para o seu
//! crate. Ficou aqui e não em `garraia-ask` porque a decisão de expor o `bash`
//! (`ExposicaoDoBash`) e a policy de sandbox moram em [`crate::bootstrap`], e
//! movê-las antes seria uma refatoração à parte.
//!
//! Este módulo **não** lê config de transporte, env de allowlist nem nada de
//! MCP: quem chama decide o jail, o nome da sessão e a política. O que ele faz é
//! montar o runtime (provider + tools + system prompt), rodar um turno e devolver
//! o [`AgentOutcome`] com o resumo das tools.
//!
//! # Fronteira de segurança
//!
//! O agente executa **como o próprio gateway**. Quem o chama não ganha shell
//! irrestrito: o `bash` só existe com um sandbox docker/podman válido ou no host
//! de um `isolated-pod` explícito (#1272), e a denylist do `BashTool` vale em
//! qualquer caso. As file tools ficam presas ao [`FileJail`] que o chamador
//! passa. Na ponte HTTP, a fronteira é: a lista de orquestradores (quem pode
//! chamar), o teto por minuto próprio (quanto pode gastar) e o sandbox acima.
//!
//! # Opt-in
//!
//! Nada aqui é anunciado sozinho. O stdio só registra `garra_agent` com
//! `GARRAIA_MCP_ENABLE_TOOLS`; a ponte HTTP só com `gateway.mcp_http.allow_agent`.

use std::sync::Arc;
use std::time::{Duration, Instant};

use garraia_agents::exec_context::ExecContext;
use garraia_agents::tools::git_diff_tool::GitDiffTool;
use garraia_agents::{
    AgentRuntime, BashTool, ChatMessage, FileJail, FileReadTool, FileWriteTool, TurnEvent,
    WebFetchTool, WebSearchTool,
};
use garraia_ask::{AskError, sanitize_provider_error};
use garraia_config::AppConfig;
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::bootstrap::{ExposicaoDoBash, exposicao_do_bash, sandbox_policy_from};

/// 64 KiB de teto para `message`. O mesmo de `garra_ask`.
pub const AGENT_MESSAGE_MAX_BYTES: usize = 64 * 1024;
/// 8 KiB de teto para o `system_prompt` de quem chama. O mesmo de `garra_ask`.
pub const AGENT_SYSTEM_PROMPT_MAX_BYTES: usize = 8 * 1024;

/// Faixa do timeout do agente. O relógio cobre o laço INTEIRO — cada ida ao LLM
/// e cada execução de tool —, então a faixa é mais larga que a do `garra_ask`:
/// trabalho com várias tools roda em minutos. O teto do operador
/// (`GARRAIA_MCP_MAX_TIMEOUT_SECS` no stdio, `gateway.mcp_http.agent_max_seconds`
/// na ponte) se aplica por cima.
pub const AGENT_TIMEOUT_SECS_MIN: u64 = 5;
pub const AGENT_TIMEOUT_SECS_MAX: u64 = 1800;
pub const AGENT_TIMEOUT_SECS_DEFAULT: u64 = 300;

/// Teto do resumo de cada tool no envelope. O runtime já corta em 72 caracteres
/// na origem (`turn_events::SUMMARY_MAX_CHARS`); isto só guarda a invariante.
const TOOL_CALL_SUMMARY_MAX_CHARS: usize = 160;

/// Teto do `call_id` no fio (#1915), no envelope e nos frames do `/ws`. O id
/// vem do provedor do modelo e nao tem tamanho garantido; os reais ficam bem
/// abaixo disto (`call_` + 24, `toolu_` + 24, UUID de 36, mais o `#<n>` de um
/// passo de `tool_program`).
pub(crate) const CALL_ID_MAX_CHARS: usize = 128;

/// Digitos hex da impressao que entra no lugar do que o teto ou a redacao
/// tiram de um `call_id`: 8 bytes do SHA-256 do id inteiro.
const CALL_ID_IMPRESSAO_HEX: usize = 16;

/// O id da chamada como ele sai do processo (#1915). Um ponto so para o
/// envelope e para os frames do `/ws`, com duas garantias que valem juntas:
///
/// - **nada com cara de credencial sai.** O id e texto que o provedor do
///   modelo escolhe; `detail` e `summary` ja chegam redigidos pelo runtime, e
///   este era o unico campo sem redacao. Um id que `redact_secrets` alcanca
///   vira [`pseudonimo_do_call_id`].
/// - **ids distintos continuam distintos, e o mesmo id da sempre o mesmo
///   valor** — e para isso que o campo existe. Por isso o que entra no lugar
///   e uma impressao do id INTEIRO, nunca o texto redigido (dois ids que
///   casam com o mesmo padrao virariam o mesmo marcador) nem so o comeco (o
///   `#<n>` que distingue os passos de um `tool_program` fica no fim).
///
/// Um id sem padrao nenhum e dentro do teto passa byte a byte.
pub(crate) fn call_id_no_fio(id: &str) -> String {
    if garraia_security::redact_secrets(id) != id {
        return pseudonimo_do_call_id(id);
    }
    if id.chars().count() <= CALL_ID_MAX_CHARS {
        return id.to_string();
    }
    let prefixo: String = id
        .chars()
        .take(CALL_ID_MAX_CHARS - 1 - CALL_ID_IMPRESSAO_HEX)
        .collect();
    format!("{prefixo}…{}", impressao_do_call_id(id))
}

/// O que sai no lugar de um `call_id` que a redacao alcanca: um rotulo fixo
/// mais a impressao do id inteiro. Estavel e distinto por id, sem trazer
/// nenhum pedaco dele.
pub(crate) fn pseudonimo_do_call_id(id: &str) -> String {
    format!("redacted-{}", impressao_do_call_id(id))
}

fn impressao_do_call_id(id: &str) -> String {
    let digest = Sha256::digest(id.as_bytes());
    hex::encode(&digest[..CALL_ID_IMPRESSAO_HEX / 2])
}

/// Quanto tempo drenar o canal de eventos depois que o turno termina (ou estoura
/// o timeout). Normalmente volta na hora; o limite só pesa se alguma tarefa de
/// fundo ainda segurar um clone do emissor.
const EVENT_DRAIN_CAP: Duration = Duration::from_millis(500);

/// O nivel de acesso e o tipo unico de `garraia_agents::delegacao`, o mesmo
/// em todas as superficies.
pub use garraia_agents::NivelDeAcesso;

/// Opções já validadas de uma execução: defaults aplicados, política checada.
#[derive(Debug, Clone)]
pub struct AgentOptions {
    pub message: String,
    pub provider: String,
    pub model: String,
    pub timeout_secs: u64,
    pub system_prompt: Option<String>,
    /// Diretório em que as file tools resolvem caminho relativo e o `bash`
    /// executa (#1075 R3). Quem o informa já o confinou ao jail.
    pub working_dir: Option<String>,
    /// Quais tools este turno pode ter. Ver [`NivelDeAcesso`].
    pub nivel: NivelDeAcesso,
    /// A concessao SELADA que chegou com a solicitacao, quando ela foi
    /// delegada por outro agente (`GARRAIA_DELEGATION` no stdio, `delegation`
    /// no MCP HTTP). E aberta em [`AcessoEfetivo::de`] e so CORTA: o nivel
    /// efetivo e o menor entre ela e `nivel`. Invalida = execucao recusada.
    pub concessao: Option<String>,
    /// A concessao veio numa CHAMADA (`_meta`, argumento) e so vale uma vez:
    /// reapresentada, e recusada. `false` para a do ambiente do processo
    /// (`GARRAIA_DELEGATION`), que vale para todas as chamadas dele.
    pub concessao_de_uso_unico: bool,
}

/// O nome deste agente numa cadeia de delegacao.
pub const ESTE_AGENTE: &str = "garra";

/// Onde mora a chave do selo: `<config_dir>/delegation.key`, 32 bytes ou
/// mais, legivel so pelo operador. Fica fora de toda raiz das file tools e
/// de todo mount do sandbox.
pub fn caminho_da_chave_de_delegacao() -> std::path::PathBuf {
    std::env::var_os("GARRAIA_CONFIG_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(garraia_config::ConfigLoader::default_config_dir)
        .join("delegation.key")
}

/// A chave do selo, criada na primeira vez (32 bytes aleatorios, modo 600).
/// `None` se nao existe e nao pode ser criada.
pub fn garantir_chave_de_delegacao() -> Option<Vec<u8>> {
    if let Some(k) = chave_de_delegacao() {
        return Some(k);
    }
    let caminho = caminho_da_chave_de_delegacao();
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).ok()?;
    let mut opcoes = std::fs::OpenOptions::new();
    opcoes.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opcoes.mode(0o600);
    }
    if let Some(pai) = caminho.parent() {
        let _ = std::fs::create_dir_all(pai);
    }
    use std::io::Write;
    // `create_new`: se outro processo criou no meio, vale a dele.
    match opcoes.open(&caminho) {
        Ok(mut f) => f.write_all(&bytes).ok()?,
        Err(_) => return chave_de_delegacao(),
    }
    chave_de_delegacao()
}

/// Concessoes de uso unico ja apresentadas a este processo.
fn registro_de_uso() -> &'static garraia_agents::delegacao::RegistroDeUso {
    static R: std::sync::OnceLock<garraia_agents::delegacao::RegistroDeUso> =
        std::sync::OnceLock::new();
    R.get_or_init(Default::default)
}

/// A chave do selo, se existir e tiver tamanho. Sem chave nenhuma concessao
/// abre.
pub fn chave_de_delegacao() -> Option<Vec<u8>> {
    std::fs::read(caminho_da_chave_de_delegacao())
        .ok()
        .filter(|k| k.len() >= 32)
}

/// O que uma execucao pode ter, depois de cruzar o nivel do servidor com a
/// concessao recebida. Unico lugar em que isso e decidido, para o MCP stdio e
/// o MCP HTTP.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcessoEfetivo {
    pub nivel: NivelDeAcesso,
    concessao: Option<garraia_agents::Concessao>,
}

impl AcessoEfetivo {
    /// Recusa quando a concessao nao abre (selo, prazo, ciclo) ou nao cobre
    /// o `working_dir` pedido.
    pub fn de(
        opts: &AgentOptions,
        chave: Option<&[u8]>,
        agora: u64,
    ) -> Result<Self, garraia_agents::RecusaDeDelegacao> {
        use garraia_agents::RecusaDeDelegacao as R;
        let Some(selada) = opts.concessao.as_deref() else {
            return Ok(Self {
                nivel: opts.nivel,
                concessao: None,
            });
        };
        let chave = chave.ok_or(R::SeloInvalido)?;
        let c = garraia_agents::Concessao::abrir(selada, chave, ESTE_AGENTE, agora)?;
        if opts.concessao_de_uso_unico {
            registro_de_uso().usar(&c, agora)?;
        }
        let c = c.limitada_a(opts.nivel);
        if let Some(dir) = opts.working_dir.as_deref()
            && !c.permite_diretorio(dir)
        {
            return Err(R::AmpliaWorkspace);
        }
        // Acima de consulta, sem diretorio as file tools cairiam nas raizes
        // do servidor, que a concessao nao cobre.
        if c.nivel > NivelDeAcesso::Consulta && opts.working_dir.is_none() {
            return Err(R::AmpliaWorkspace);
        }
        Ok(Self {
            nivel: c.nivel,
            concessao: Some(c),
        })
    }

    /// Sem concessao: so o nivel.
    pub fn so_nivel(nivel: NivelDeAcesso) -> Self {
        Self {
            nivel,
            concessao: None,
        }
    }

    /// A tool `nome` entra neste turno?
    pub fn permite_tool(&self, nome: &str) -> bool {
        self.nivel.permite_tool(nome)
            && self.concessao.as_ref().is_none_or(|c| c.permite_tool(nome))
            // Escrita e rede sao campos proprios da concessao.
            && self.concessao.as_ref().is_none_or(|c| {
                (c.escrita || nome != "file_write")
                    && (c.rede || !matches!(nome, "web_fetch" | "web_search"))
            })
    }
}

/// Uma execução de tool, como vai no envelope para o host MCP.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ToolCallSummary {
    /// #1915: o id da chamada (o `tool_use_id` do provedor; num passo de
    /// `tool_program`, o id do programa mais `#<n>`), para o host distinguir
    /// duas execucoes da mesma tool no mesmo turno. Aditivo.
    ///
    /// Opaco e sem garantia de unicidade: o gateway repassa o que o provedor
    /// emitiu, entao um endpoint que devolva o id vazio, ou que repita ids
    /// entre respostas, repete o valor aqui. Sai por [`call_id_no_fio`].
    pub call_id: String,
    pub name: String,
    pub duration_ms: u64,
    pub success: bool,
    /// #1915: o codigo estavel do desfecho (`timeout`, `denied_by_policy`,
    /// `loop_blocked`, …). Campo ADITIVO ao lado do `success`: um host que
    /// so le `success` nao muda, e quem precisa saber por que a chamada nao
    /// deu certo para de ter de adivinhar pelo `summary`.
    pub outcome: &'static str,
    pub summary: String,
}

/// O resultado puro de [`agent_oneshot`]. `tool_calls` vai nos DOIS ramos, para
/// o host manter a visibilidade parcial quando a execução falha ou estoura o
/// tempo no meio do laço.
#[derive(Debug, Clone)]
pub enum AgentOutcome {
    Success {
        answer: String,
        provider: String,
        model: String,
        latency_ms: u128,
        session_id: String,
        tool_calls: Vec<ToolCallSummary>,
    },
    Failure {
        error: AskError,
        provider: String,
        model: String,
        tool_calls: Vec<ToolCallSummary>,
    },
}

impl AgentOutcome {
    pub fn is_ok(&self) -> bool {
        matches!(self, Self::Success { .. })
    }

    /// Monta o envelope `garra.agent.v1` deste resultado.
    pub fn to_envelope(&self) -> serde_json::Value {
        match self {
            Self::Success {
                answer,
                provider,
                model,
                latency_ms,
                session_id,
                tool_calls,
            } => {
                agent_success_envelope(answer, provider, model, *latency_ms, session_id, tool_calls)
            }
            Self::Failure {
                error,
                provider,
                model,
                tool_calls,
            } => agent_error_envelope(
                error.kind_str(),
                &error.message(),
                provider,
                model,
                tool_calls,
            ),
        }
    }
}

/// `garra.agent.v1` — envelope de sucesso. Mesmo formato do `garra.ask.v1`, mais
/// `session_id` e o resumo das tools.
pub fn agent_success_envelope(
    answer: &str,
    provider: &str,
    model: &str,
    latency_ms: u128,
    session_id: &str,
    tool_calls: &[ToolCallSummary],
) -> serde_json::Value {
    json!({
        "schema": "garra.agent.v1",
        "ok": true,
        "answer": answer,
        "provider": provider,
        "model": model,
        "latency_ms": latency_ms,
        "session_id": session_id,
        "tool_calls": tool_calls,
    })
}

/// `garra.agent.v1` — envelope de erro. `kind` reusa os rótulos estáveis do
/// `AskError` (usage|no_provider|provider_error|timeout|io).
pub fn agent_error_envelope(
    kind: &str,
    message: &str,
    provider: &str,
    model: &str,
    tool_calls: &[ToolCallSummary],
) -> serde_json::Value {
    json!({
        "schema": "garra.agent.v1",
        "ok": false,
        "provider": provider,
        "model": model,
        "tool_calls": tool_calls,
        "error": {
            "kind": kind,
            "message": message,
        }
    })
}

/// Monta as tools do agente: `bash` só onde #1272 permite, file read/write
/// presas ao `jail`, web fetch, git diff e web search com chave Brave.
///
/// O `jail` chega pronto: quem o constrói é quem também valida o `working_dir`,
/// e são a mesma instância. Duas réguas (uma para validar, outra para operar)
/// deixariam a validação aprovar contra uma e as tools agirem com outra (#1244,
/// rodada 4 I2).
///
/// O `bash` só entra quando `exposicao.registra_bash()`. Em `standard` sem
/// sandbox ele não existe: aqui não há canal de confirmação humana (#1075 R1), e
/// o tier arriscado não pega `cat` nem `>`.
fn build_tools(
    config: &AppConfig,
    jail: &FileJail,
) -> (Vec<Box<dyn garraia_agents::Tool>>, ExposicaoDoBash) {
    let policy = sandbox_policy_from(&config.agent.sandbox);
    let allowlist_ativa = !config.agent.bash_allowlist.is_empty();
    let exposicao = exposicao_do_bash(config.execution.perfil(), &policy, allowlist_ativa);
    let tools = build_tools_com(config, jail, policy, &exposicao);
    (tools, exposicao)
}

/// [`build_tools`] com a decisão do `bash` já tomada. É por aqui que os testes
/// injetam a disponibilidade do backend sem depender do host.
fn build_tools_com(
    config: &AppConfig,
    jail: &FileJail,
    policy: garraia_agents::SandboxPolicy,
    exposicao: &ExposicaoDoBash,
) -> Vec<Box<dyn garraia_agents::Tool>> {
    let mut tools: Vec<Box<dyn garraia_agents::Tool>> = Vec::new();
    if exposicao.registra_bash() {
        let mut bash = BashTool::new(None).with_allowlist(config.agent.bash_allowlist.clone());
        bash.set_sandbox_policy(policy.clone());
        tools.push(Box::new(bash));
    }
    tools.push(Box::new(FileReadTool::new(jail.clone())));
    tools.push(Box::new(FileWriteTool::new(jail.clone())));
    tools.push(Box::new(WebFetchTool::new(None)));
    // #1225 S2: o git_diff também consulta `agent.sandbox`.
    tools.push(Box::new(GitDiffTool::new(None, None).com_sandbox(policy)));
    let brave_config_key = config.llm.get("brave").and_then(|c| c.api_key.clone());
    let brave = brave_config_key
        .or_else(|| std::env::var("BRAVE_API_KEY").ok())
        .filter(|k| !k.trim().is_empty());
    if let Some(key) = brave {
        tools.push(Box::new(WebSearchTool::new(key)));
    }
    tools
}

/// O system prompt padrão, gerado das tools que de fato foram registradas (nome
/// e descrição de cada uma), do diretório de trabalho efetivo e do aviso sobre o
/// CWD do `bash`. A estrutura espelha a receita do chat da CLI (`chat.rs`): modelo
/// fraco só chama tool quando o prompt a nomeia.
pub fn agent_system_prompt(
    tools: &[(String, String)],
    working_dir: Option<&str>,
    bash: &ExposicaoDoBash,
) -> String {
    let mut prompt = String::from(
        "Voce e o GarraIA, um assistente pessoal de IA criado em Rust. \
         Voce esta rodando como agente COMPLETO via MCP e pode executar \
         as ferramentas listadas abaixo para cumprir a tarefa. \
         Seja prestativo, conciso e amigavel. Responda no idioma do usuario.\n\n\
         ## Ferramentas disponiveis\n\
         Voce tem acesso a estas ferramentas que pode usar quando necessario:\n",
    );
    for (name, description) in tools {
        prompt.push_str(&format!("- **{name}**: {}\n", description.trim()));
    }
    prompt.push_str(
        "\nIMPORTANTE: Quando a tarefa envolver arquivos, comandos ou dados reais, \
         USE as ferramentas para investigar em vez de apenas descrever. \
         Use 'file_read' para ler conteudo. \
         Nao invente resultados — execute e reporte o que aconteceu de verdade. \
         Se uma ferramenta falhar ou for bloqueada, relate isso na resposta \
         final: nunca reporte sucesso sem saida real e nunca contorne \
         silenciosamente um bloqueio de seguranca.\n",
    );
    // #1272: o que o modelo lê sobre o shell tem de ser o que o código faz.
    prompt.push_str(&match bash {
        ExposicaoDoBash::Desligado { .. } => "\n## Shell\n\
             A ferramenta 'bash' NAO esta disponivel neste servidor (nenhum \
             sandbox docker/podman utilizavel). Nao existe outro jeito de executar comandos \
             de shell aqui: se a tarefa precisar de um, diga isso na resposta.\n"
            .to_string(),
        ExposicaoDoBash::Sandbox { .. } => "\n## Shell\n\
             O 'bash' roda dentro de um container descartavel: so o diretorio \
             de trabalho e visivel e gravavel, e o resto do host nao existe \
             para ele.\n"
            .to_string(),
        ExposicaoDoBash::HostDoPod => "\n## Shell\n\
             O 'bash' roda no host deste pod isolado (execution.profile = \
             isolated-pod); a denylist de comandos perigosos continua valendo.\n"
            .to_string(),
    });
    if let Some(dir) = working_dir {
        prompt.push_str(&format!(
            "\n## Contexto do diretorio\n\
             O chamador indicou o diretorio de trabalho: {dir}\n\
             As ferramentas de arquivo (file_read/file_write) resolvem caminhos \
             relativos contra este diretorio{}. O diretorio ja foi confinado as raizes de \
             arquivo deste servidor: as file tools nao alcancam nada fora \
             delas, e uma recusa de caminho e um bloqueio de seguranca, nao \
             um erro de digitacao — nao tente outra rota para o mesmo arquivo.\n",
            if bash.registra_bash() {
                " e o 'bash' EXECUTA nele (current_dir, hardening #1075)"
            } else {
                ""
            }
        ));
    }
    prompt
}

/// O system prompt do nivel. Em `restricted_execution` e o
/// [`agent_system_prompt`]; abaixo disso o texto so fala do que o nivel tem —
/// o modelo nao ouve sobre shell, escrita ou rede que nao existem para ele.
pub fn agent_system_prompt_do_nivel(
    tools: &[(String, String)],
    working_dir: Option<&str>,
    bash: &ExposicaoDoBash,
    nivel: NivelDeAcesso,
) -> String {
    if nivel == NivelDeAcesso::ExecucaoRestrita {
        return agent_system_prompt(tools, working_dir, bash);
    }
    let mut prompt = String::from(
        "Voce e o GarraIA, um assistente pessoal de IA criado em Rust, rodando via MCP em \
         modo SOMENTE LEITURA. Seja prestativo, conciso e amigavel. Responda no idioma do \
         usuario.\n\n## Ferramentas disponiveis\n",
    );
    if tools.is_empty() {
        prompt.push_str("Nenhuma: responda so com o que voce sabe.\n");
    }
    for (name, description) in tools {
        prompt.push_str(&format!("- **{name}**: {}\n", description.trim()));
    }
    prompt.push_str(
        "\nNao existe ferramenta para escrever arquivo, executar comando ou acessar a rede \
         neste modo, nem outro jeito de fazer isso aqui: se a tarefa precisar, diga isso na \
         resposta. Nao invente resultados. Se uma leitura for recusada, relate a recusa: e um \
         bloqueio de seguranca, nao um erro de digitacao — nao tente outra rota para o mesmo \
         arquivo.\n",
    );
    if let Some(dir) = working_dir {
        prompt.push_str(&format!(
            "\n## Contexto do diretorio\nO chamador indicou o diretorio de trabalho: {dir}\n\
             Caminhos relativos sao resolvidos contra ele.\n"
        ));
    }
    prompt
}

/// Redutor puro dos eventos do turno: um resumo por tool terminada, na ordem
/// da emissão. `ToolStarted` e `TextDelta` são ignorados; os resumos são
/// truncados de novo por defesa (o runtime já redige e corta na origem).
pub fn events_to_summaries(events: &[TurnEvent]) -> Vec<ToolCallSummary> {
    events
        .iter()
        .filter_map(|e| match e {
            TurnEvent::ToolFinished {
                id,
                name,
                duration,
                success,
                outcome,
                summary,
                ..
            } => Some(ToolCallSummary {
                call_id: call_id_no_fio(id),
                name: name.clone(),
                duration_ms: u64::try_from(duration.as_millis()).unwrap_or(u64::MAX),
                success: *success,
                outcome: outcome.codigo(),
                summary: truncate_chars(summary, TOOL_CALL_SUMMARY_MAX_CHARS),
            }),
            _ => None,
        })
        .collect()
}

/// Corta por caracteres, nunca por bytes: caminhos e resumos carregam acentos.
/// Espelha `turn_events::truncar`.
fn truncate_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// O runtime do `garra_agent`: provider + tools de [`build_tools`] + system
/// prompt gerado delas. Separado de [`agent_oneshot`] para os testes adversariais
/// da #1272 dirigirem ESTA montagem com um provider de stub. `register_tool`
/// recebe `&self`; os setters `&mut` rodam antes.
fn montar_runtime(
    config: &AppConfig,
    jail: &FileJail,
    provider: Arc<dyn garraia_agents::LlmProvider>,
    working_dir: Option<&str>,
    acesso: &AcessoEfetivo,
) -> AgentRuntime {
    let (mut tools, exposicao) = build_tools(config, jail);
    tools.retain(|t| acesso.permite_tool(t.name()));
    let tool_pairs: Vec<(String, String)> = tools
        .iter()
        .map(|t| (t.name().to_string(), t.description().to_string()))
        .collect();
    let mut runtime = AgentRuntime::new();
    runtime.register_provider(provider);
    for tool in tools {
        runtime.register_tool(tool);
    }
    runtime.set_system_prompt(agent_system_prompt_do_nivel(
        &tool_pairs,
        working_dir,
        &exposicao,
        acesso.nivel,
    ));
    runtime.set_max_tokens(4096);
    runtime
}

/// Agente completo one-shot: resolve o provider, monta um `AgentRuntime` NOVO
/// com tools, roda um turno sobre histórico vazio e devolve o resultado com o
/// resumo das tools.
///
/// `session_prefix` vira o começo do id da sessão de trabalho:
/// `<prefixo>-<uuid>`. Cada chamada tem uma sessão nova, então duas chamadas —
/// de orquestradores diferentes ou não — nunca compartilham histórico.
///
/// O `jail` é o das file tools; quem chama o escolhe (a CLI com
/// `GARRAIA_MCP_ALLOWED_DIRS`, a ponte HTTP com as raízes da config).
pub async fn agent_oneshot(
    config: &AppConfig,
    opts: &AgentOptions,
    jail: &FileJail,
    session_prefix: &str,
) -> AgentOutcome {
    let start = Instant::now();

    // 1. Resolve o provider (o mesmo pipeline do `garra_ask`).
    let (provider_name, model_name, provider) = match garraia_ask::select_explicit_provider(
        config,
        &opts.provider,
        Some(&opts.model),
        None,
    ) {
        Ok(triple) => triple,
        Err(e) => {
            return AgentOutcome::Failure {
                error: AskError::NoProvider(sanitize_provider_error(&format!("{e:#}"))),
                provider: opts.provider.clone(),
                model: opts.model.clone(),
                tool_calls: Vec::new(),
            };
        }
    };

    // 2. Monta o runtime: provider + tools completas.
    //
    // O runtime busca o provider pelo id com que o REGISTROU, não pelo nome que
    // o chamador digitou. Os dois diferem para `llamacpp` (registrado como
    // `llama-cpp`) e para um alias de tipo que não pode ser renomeado. O
    // `provider_name` continua sendo o que o envelope reporta.
    let registered_id = provider.provider_id().to_string();
    let acesso = match AcessoEfetivo::de(
        opts,
        chave_de_delegacao().as_deref(),
        garraia_agents::delegacao::agora(),
    ) {
        Ok(a) => a,
        Err(recusa) => {
            return AgentOutcome::Failure {
                error: AskError::UsageError(recusa.descricao().to_string()),
                provider: opts.provider.clone(),
                model: opts.model.clone(),
                tool_calls: Vec::new(),
            };
        }
    };
    let runtime = montar_runtime(config, jail, provider, opts.working_dir.as_deref(), &acesso);

    // 3. Uma chamada: sessão nova, histórico vazio, timeout sobre o laço inteiro.
    //    O canal de eventos dá o ciclo de vida das tools para o resumo.
    let session_id = format!("{session_prefix}-{}", uuid::Uuid::new_v4());
    let history: Vec<ChatMessage> = Vec::new();
    let (tx, mut rx) = tokio::sync::mpsc::channel::<TurnEvent>(512);
    // Excecao DECLARADA: `garra_agent` so e invocavel pelo MCP HTTP com o
    // bearer `api_key` do gateway (credencial do administrador).
    let exec = ExecContext::with_working_dir(opts.working_dir.clone()).com_credencial_de_operador();

    let call = runtime.process_message_streaming_with_events(
        &session_id,
        &opts.message,
        &history,
        tx,
        None,
        None,
        Some(&registered_id),
        Some(&model_name),
        opts.system_prompt.as_deref(),
        None,
        &exec,
    );
    // O turno e o dreno do canal rodam JUNTOS. O canal e limitado (512) e o
    // runtime faz `send().await` em cada evento, texto incluido: drenar so
    // depois do turno travava o produtor no 513o evento, com o modelo ja tendo
    // respondido, e a chamada morria no timeout. Qualquer resposta longa (ou
    // um laco com muitas voltas) caia nisso.
    let mut events: Vec<TurnEvent> = Vec::new();
    // O bloco solta o future do turno (e os emprestimos dele) antes de o
    // desfecho ser montado.
    let result = {
        let turno = tokio::time::timeout(Duration::from_secs(opts.timeout_secs), call);
        tokio::pin!(turno);
        let mut canal_aberto = true;
        loop {
            tokio::select! {
                r = &mut turno => break r,
                evento = rx.recv(), if canal_aberto => match evento {
                    Some(e) => events.push(e),
                    None => canal_aberto = false,
                },
            }
        }
    };
    let latency_ms = start.elapsed().as_millis();

    // Drena o que sobrou. O produtor ja fechou o emissor nos dois caminhos (turno
    // terminou, ou o timeout derrubou o future), entao `recv` devolve `None` na
    // hora. O limite so pesa se uma tarefa de fundo ainda segurar um clone.
    let _ = tokio::time::timeout(EVENT_DRAIN_CAP, async {
        while let Some(e) = rx.recv().await {
            events.push(e);
        }
    })
    .await;
    let tool_calls = events_to_summaries(&events);

    match result {
        Ok(Ok(answer)) => AgentOutcome::Success {
            answer,
            provider: provider_name,
            model: model_name,
            latency_ms,
            session_id,
            tool_calls,
        },
        Ok(Err(e)) => AgentOutcome::Failure {
            error: AskError::ProviderError(sanitize_provider_error(&format!("{e:#}"))),
            provider: provider_name,
            model: model_name,
            tool_calls,
        },
        Err(_elapsed) => AgentOutcome::Failure {
            error: AskError::Timeout(opts.timeout_secs),
            provider: provider_name,
            model: model_name,
            tool_calls,
        },
    }
}

#[cfg(test)]
mod tests;
