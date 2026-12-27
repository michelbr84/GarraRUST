pub mod approval;
pub(crate) mod auditoria_yolo;
pub mod bash_tool;
pub mod breaker;
pub mod code_review_tool;
pub mod device_tools;
pub mod file_jail;
pub mod file_read_tool;
pub mod file_write_tool;
pub mod git_diff_tool;
pub mod list_dir_tool;
pub mod pending_approval;
pub mod repo_dir;
pub mod repo_search_tool;
pub mod run_tests_tool;
pub mod schedule;
pub mod session_approval;
pub mod session_workspace;
mod texto_do_pedido;
pub mod tool_context;
pub mod turn_tools;
pub mod web_fetch_tool;
pub mod web_search_tool;

pub use bash_tool::BashTool;
pub use code_review_tool::CodeReviewTool;
pub use device_tools::{DeviceExecuteTool, DeviceListTool, DeviceReadTool, DeviceToolsConfig};
pub use file_jail::{Denial as FileJailDenial, FileJail};
pub use file_read_tool::FileReadTool;
pub use file_write_tool::FileWriteTool;
pub use git_diff_tool::GitDiffTool;
pub use list_dir_tool::ListDirTool;
pub use pending_approval::{ApprovalScope, PendingApprovals};
pub use repo_dir::RepoDir;
pub use repo_search_tool::RepoSearchTool;
pub use run_tests_tool::RunTestsTool;
pub use schedule::{
    EventTrigger, EventType, ScheduledTask, TaskStatus, TriggerRegistry, WebhookTrigger,
};
pub use schedule::{ScheduleHeartbeat, ScheduleRecurring};
pub use session_approval::SessionApprovals;
pub use session_workspace::{RaizGarantida, RecusaDaRaiz, SessionWorkspace};
pub use tool_context::ProjectToolContext;
pub use web_fetch_tool::WebFetchTool;
pub use web_search_tool::WebSearchTool;

use async_trait::async_trait;
use garraia_common::Result;
use serde::{Deserialize, Serialize};

/// Contexto passado para as ferramentas durante a execução.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolContext {
    /// Identificador da sessão atual.
    pub session_id: String,

    /// Identificador opcional do usuário.
    pub user_id: Option<String>,

    /// Quando verdadeiro, indica que a execução veio de um heartbeat agendado.
    /// Usado para evitar autoagendamento recursivo.
    #[serde(default)]
    pub is_heartbeat: bool,

    /// GAR-187 + #1078 item 2: a aprovacao humana pendente para esta
    /// invocacao, **vinculada ao pedido que foi aprovado**.
    ///
    /// Era um `bool` que valia para o turno inteiro: o usuario dizia "ok" a
    /// um `ls` e o modelo executava qualquer outra coisa no mesmo turno.
    /// Agora carrega a impressao digital de `(ferramenta, assunto)`, e a
    /// ferramenta so a honra quando ela bate com o que ela esta prestes a
    /// fazer. Ver [`approval`].
    #[serde(default)]
    pub approval: crate::tools::approval::ToolApproval,

    /// Phase 2.2: Working directory for this session (project root).
    /// Tools use this as CWD for command execution and path resolution.
    #[serde(default)]
    pub working_dir: Option<String>,

    /// Phase 2.2: Project ID for this session, linking to a registered project.
    #[serde(default)]
    pub project_id: Option<String>,
}

/// Trait para ferramentas que os agentes podem invocar
/// (bash, navegador, operações de arquivo, etc.).
#[async_trait]
pub trait Tool: Send + Sync {
    /// Nome único da ferramenta.
    fn name(&self) -> &str;

    /// Descrição textual da ferramenta.
    fn description(&self) -> &str;

    /// JSON Schema que define os parâmetros de entrada.
    fn input_schema(&self) -> serde_json::Value;

    /// Executa a ferramenta com o contexto e entrada fornecidos.
    async fn execute(&self, context: &ToolContext, input: serde_json::Value) -> Result<ToolOutput>;

    /// O que esta ferramenta **faz**, em classes (#1385). O default consulta a
    /// tabela fechada das nativas pelo nome; uma tool fora dela — ou um
    /// servidor MCP sem anotacao — nao tem classe, e sem classe nao passa em
    /// modo que restringe por classe (fail-closed).
    fn capacidades(&self) -> &'static [crate::capacidades::Capacidade] {
        crate::capacidades::capacidades_nativas(self.name())
    }

    /// A ferramenta esta **operacional agora** (#1425)? Registrada nao e o
    /// mesmo que utilizavel: `telegram_send` registrado num Garra em que o
    /// Telegram nao esta configurado (ou esta fora do ar) nao pode aparecer na
    /// lista chamavel do modelo — ela aparece como indisponivel, com o motivo,
    /// fora da lista (opcao B da #1425). O runtime consulta isto ao montar a
    /// lista do turno e antes de despachar; o default e "disponivel".
    ///
    /// Sincrona e barata por contrato: e chamada a cada turno, para cada
    /// ferramenta. Quem precisa de estado vivo le um snapshot (config viva,
    /// `try_read` num lock), nunca faz I/O.
    fn disponibilidade(&self) -> Disponibilidade {
        Disponibilidade::Disponivel
    }

    /// #1780: o teto **total** que esta ferramenta se compromete a respeitar,
    /// quando ela tem um. O wrap externo do runtime mata toda ferramenta no
    /// teto do modo (`ExecutionBudget::timeout`) — e isso matava o
    /// `code_review`, que chama um LLM por dentro e leva 30-120s de rotina
    /// contra um teto de modo de 20s. Quem se auto-limita declara aqui o
    /// bound completo (todas as etapas somadas) e o runtime usa o **maior**
    /// entre o teto do modo e este — ver
    /// `execution_budget::teto_efetivo`. O default e `None`: sem teto
    /// proprio, vale o do modo, como sempre.
    ///
    /// Sync e barata por contrato (como [`Tool::disponibilidade`]): le campos
    /// da ferramenta, nunca faz I/O.
    fn teto_proprio(&self) -> Option<std::time::Duration> {
        None
    }
}

/// O que [`Tool::disponibilidade`] responde.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Disponibilidade {
    /// Operacional: entra na lista chamavel (se o portao deixar).
    Disponivel,
    /// Registrada mas nao utilizavel agora. Fica FORA da lista chamavel; o
    /// `garra_status` e os diagnosticos a mostram com o motivo.
    Indisponivel {
        /// Legivel por maquina: `not_configured` | `channel_offline` |
        /// `no_roots` | `no_devices` | `mcp_disconnected` | ...
        codigo: &'static str,
        /// Legivel por humano, sem segredo nem caminho do host.
        motivo: String,
        /// O que fazer, quando ha o que fazer.
        remediacao: Option<String>,
    },
}

impl Disponibilidade {
    pub fn indisponivel(
        codigo: &'static str,
        motivo: impl Into<String>,
        remediacao: Option<String>,
    ) -> Self {
        Self::Indisponivel {
            codigo,
            motivo: motivo.into(),
            remediacao,
        }
    }

    pub fn e_disponivel(&self) -> bool {
        matches!(self, Self::Disponivel)
    }

    /// O texto que volta ao modelo quando ele pede a ferramenta mesmo assim.
    pub fn explicacao(&self, nome: &str) -> String {
        match self {
            Self::Disponivel => format!("A ferramenta `{nome}` esta disponivel."),
            Self::Indisponivel {
                codigo,
                motivo,
                remediacao,
            } => {
                let mut texto = format!(
                    "A ferramenta `{nome}` existe, mas esta indisponivel agora ({codigo}): {motivo}"
                );
                if let Some(r) = remediacao {
                    texto.push_str(&format!(" {r}"));
                }
                texto.push_str(" Nao repita a chamada neste turno; diga ao usuario o motivo.");
                texto
            }
        }
    }
}

/// Resultado retornado por uma ferramenta.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolOutput {
    /// Conteúdo textual retornado pela ferramenta.
    pub content: String,

    /// Indica se a execução resultou em erro.
    pub is_error: bool,

    /// GAR-187: Quando verdadeiro, a ferramenta requer confirmação do usuário antes
    /// de executar. O runtime deve interromper o loop de tools e aguardar aprovação.
    #[serde(default)]
    pub requires_confirmation: bool,
}

impl ToolOutput {
    /// Cria um resultado de sucesso.
    pub fn success(content: impl Into<String>) -> Self {
        Self {
            content: content.into(),
            is_error: false,
            requires_confirmation: false,
        }
    }

    /// Cria um resultado de erro.
    pub fn error(content: impl Into<String>) -> Self {
        Self {
            content: content.into(),
            is_error: true,
            requires_confirmation: false,
        }
    }

    /// GAR-187: Cria um resultado que requer confirmação do usuário antes de prosseguir.
    ///
    /// A mensagem deve explicar o que será executado e como aprovar.
    pub fn confirmation_request(content: impl Into<String>) -> Self {
        Self {
            content: content.into(),
            is_error: true,
            requires_confirmation: true,
        }
    }
}

/// #1296: erro de entrada que o modelo consegue corrigir no mesmo turno.
///
/// Volta como `Ok(ToolOutput { is_error: true })` — observação de tool — e
/// NUNCA como `Err(Error::Agent(...))`. O dispatch do runtime até converte
/// `Err` em `ToolOutput::error(e.to_string())`, mas aí a mensagem sai com o
/// prefixo `agent error:` (enganoso — quem errou foi a chamada, não o
/// agente) e sem orientação de schema; e em caminhos sem amortecimento
/// (orquestrador falha o step, um futuro call site pode falhar o turno) um
/// erro de forma recuperável vira abort. A regra: `Err` só para falha
/// ambiental real (IO, permissão, jail); entrada malformada é observação.
pub(crate) fn parametro_ausente(tool: &str, schema: &str, faltando: &str) -> ToolOutput {
    ToolOutput::error(format!(
        "parâmetro '{faltando}' ausente — {tool} requer {schema}. \
         Reenvie a chamada com o parâmetro preenchido."
    ))
}

/// Variante do [`parametro_ausente`] para argumentos em que a presença E o
/// tipo podem errar (`as_i64`/`as_str` sobre um JSON de outra forma).
pub(crate) fn argumento_invalido(tool: &str, schema: &str, faltando: &str) -> ToolOutput {
    ToolOutput::error(format!(
        "argumento '{faltando}' ausente ou inválido — {tool} requer {schema}. \
         Reenvie a chamada com o argumento correto."
    ))
}

#[cfg(test)]
mod tests {
    use super::ToolOutput;

    #[test]
    fn helper_success_define_estado_sem_erro() {
        let output = ToolOutput::success("done");
        assert_eq!(output.content, "done");
        assert!(!output.is_error);
        assert!(!output.requires_confirmation);
    }

    #[test]
    fn helper_error_define_estado_com_erro() {
        let output = ToolOutput::error("failed");
        assert_eq!(output.content, "failed");
        assert!(output.is_error);
        assert!(!output.requires_confirmation);
    }

    #[test]
    fn helper_confirmation_request() {
        let output = ToolOutput::confirmation_request("Confirmar: rm -rf /tmp");
        assert!(output.is_error);
        assert!(output.requires_confirmation);
    }
}
