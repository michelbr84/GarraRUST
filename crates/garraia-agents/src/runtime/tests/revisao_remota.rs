//! #1915, criterio 6: o turno de revisao do dogfood, de ponta a ponta no
//! runtime.
//!
//! O modelo (roteirizado) pede as ferramentas reais, uma por volta, e o teste
//! mede as duas saidas que alguem le: o `ToolResult` que volta ao modelo e o
//! `ToolFinished` que vai a superficie, com a evidencia derivada dele. As pecas
//! ja tem teste proprio; aqui a prova e que os quatro estados do dogfood
//! continuam distintos quando passam pelo mesmo turno:
//!
//! - MCP conectado, ferramenta registrada, mas negada pelo teto;
//! - alvo fora das raizes;
//! - busca vazia porque o texto esta em OUTRO workspace;
//! - teste encontrado por leitura, mas nao executado.

use super::super::AgentRuntime;
use super::{ToolQueMarca, inicios_casados_com_fins, turno_de_streaming_com_eventos};
use crate::evidence::{
    AlegacaoOperacional, Divergencia, EvidenceRef, detect_divergencia, evidence_from_event,
};
use crate::exec_context::ExecContext;
use crate::providers::{
    ContentBlock, LlmProvider, LlmRequest, LlmResponse, MessagePart, StreamEvent,
};
use crate::tools::file_jail::{DENIAL_MESSAGE, FileJail};
use crate::tools::{ListDirTool, RepoSearchTool, RunTestsTool};
use crate::turn_events::{DesfechoDaChamada, TurnEvent};
use futures::Stream;
use garraia_common::Result;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::Path;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// Pede uma chamada do roteiro por volta e fecha com texto. `complete()` falha
/// para o turno nao poder cair no batch em silencio.
struct Roteiro {
    chamadas: Vec<(&'static str, &'static str, Value)>,
    volta: AtomicUsize,
    /// id da chamada → o `ToolResult` que o modelo recebeu.
    resultados: Mutex<HashMap<String, String>>,
}

#[async_trait::async_trait]
impl LlmProvider for Roteiro {
    fn provider_id(&self) -> &str {
        "roteiro_de_revisao"
    }

    async fn complete(&self, _request: &LlmRequest) -> Result<LlmResponse> {
        Err(garraia_common::Error::Agent(
            "o teste exige o ramo de streaming".into(),
        ))
    }

    async fn stream_complete(
        &self,
        request: &LlmRequest,
    ) -> Result<Pin<Box<dyn Stream<Item = Result<StreamEvent>> + Send>>> {
        for m in &request.messages {
            let MessagePart::Parts(blocos) = &m.content else {
                continue;
            };
            for b in blocos {
                if let ContentBlock::ToolResult {
                    tool_use_id,
                    content,
                    ..
                } = b
                {
                    self.resultados
                        .lock()
                        .expect("lock")
                        .insert(tool_use_id.clone(), content.clone());
                }
            }
        }
        let volta = self.volta.fetch_add(1, Ordering::SeqCst);
        let eventos = match self.chamadas.get(volta) {
            Some((id, nome, input)) => vec![
                Ok(StreamEvent::ToolUseStart {
                    index: 0,
                    id: id.to_string(),
                    name: nome.to_string(),
                }),
                Ok(StreamEvent::InputJsonDelta(input.to_string())),
                Ok(StreamEvent::ContentBlockStop { index: 0 }),
                Ok(StreamEvent::MessageStop),
            ],
            None => vec![
                Ok(StreamEvent::TextDelta("fim da revisao".to_string())),
                Ok(StreamEvent::MessageStop),
            ],
        };
        Ok(Box::pin(futures::stream::iter(eventos)))
    }

    async fn health_check(&self) -> Result<bool> {
        Ok(true)
    }
}

/// O que o turno deixou para cada leitor, por id de chamada.
struct Turno {
    ao_modelo: HashMap<String, String>,
    desfechos: HashMap<String, DesfechoDaChamada>,
    ledger: Vec<EvidenceRef>,
}

impl Turno {
    fn desfecho(&self, id: &str) -> DesfechoDaChamada {
        self.desfechos[id]
    }

    fn texto(&self, id: &str) -> &str {
        &self.ao_modelo[id]
    }

    /// O que o ledger responde a "a chamada `id` deu certo".
    fn alegar_sucesso(&self, id: &str, nome: &str) -> Divergencia {
        detect_divergencia(&AlegacaoOperacional::sucesso(id, nome), &self.ledger)
    }
}

/// Roda o roteiro com as ferramentas de revisao reais, sem a politica de
/// sandbox nem o pedido de confirmacao que o boot acrescenta.
async fn revisar(
    exec: &ExecContext,
    chamadas: Vec<(&'static str, &'static str, Value)>,
    mcp_executou: &Arc<AtomicBool>,
) -> Turno {
    let rt = AgentRuntime::new();
    rt.register_tool(Box::new(ListDirTool::new(FileJail::sessions_only(), None)));
    rt.register_tool(Box::new(RepoSearchTool::new(Some(30), None)));
    rt.register_tool(Box::new(RunTestsTool::new(Some(300))));
    rt.replace_mcp_tools(
        "forja",
        vec![Box::new(ToolQueMarca {
            nome: "forja__analisar",
            executou: Arc::clone(mcp_executou),
        })],
    );
    let nomes: Vec<&str> = chamadas.iter().map(|(_, nome, _)| *nome).collect();
    let provider = Arc::new(Roteiro {
        chamadas: chamadas.clone(),
        volta: AtomicUsize::new(0),
        resultados: Mutex::default(),
    });
    rt.register_provider(provider.clone());

    let (resposta, eventos) = turno_de_streaming_com_eventos(&rt, "sessao-1915", exec).await;
    assert_eq!(resposta.expect("turno"), "fim da revisao");
    assert_eq!(inicios_casados_com_fins(&eventos), nomes, "{eventos:?}");

    let desfechos = eventos
        .iter()
        .filter_map(|e| match e {
            TurnEvent::ToolFinished { id, outcome, .. } => Some((id.clone(), *outcome)),
            _ => None,
        })
        .collect();
    let ledger = eventos
        .iter()
        .zip(0..)
        .filter_map(|(e, ordem)| evidence_from_event(e, 1, ordem))
        .collect();
    let ao_modelo = provider.resultados.lock().expect("lock").clone();
    Turno {
        ao_modelo,
        desfechos,
        ledger,
    }
}

/// Projeto cargo sem dependencia: `roda` passa, `parado` e `#[ignore]`.
fn projeto_com_testes(dir: &Path) {
    std::fs::create_dir_all(dir.join("src")).expect("src");
    std::fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"revisado\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[workspace]\n",
    )
    .expect("manifesto");
    std::fs::write(
        dir.join("src").join("lib.rs"),
        "#[test]\nfn roda() {}\n\n#[test]\n#[ignore]\nfn parado() {}\n",
    )
    .expect("lib");
}

/// O turno remoto do dogfood: cada chamada fecha com o seu proprio estado, e
/// nenhum deles pode ser lido como outro.
#[tokio::test]
async fn revisao_remota_separa_negado_fora_da_raiz_e_vazio_em_outro_workspace() {
    let sessao = tempfile::tempdir().expect("sessao");
    let outro = tempfile::tempdir().expect("outro worktree");
    projeto_com_testes(sessao.path());
    std::fs::write(outro.path().join("alvo.rs"), "fn simbolo_do_outro() {}\n").expect("alvo");
    let caminho_do_outro = outro.path().to_str().expect("utf8");

    let mut exec = ExecContext::sem_prova_de_operador();
    exec.working_dir = Some(sessao.path().to_str().expect("utf8").to_string());
    let mcp_executou = Arc::new(AtomicBool::new(false));
    let turno = revisar(
        &exec,
        vec![
            ("mcp", "forja__analisar", json!({})),
            ("dentro", "list_dir", json!({ "path": "." })),
            ("fora", "list_dir", json!({ "path": caminho_do_outro })),
            (
                "vazia",
                "repo_search",
                json!({ "query": "simbolo_do_outro" }),
            ),
            ("achou", "repo_search", json!({ "query": "fn roda" })),
            ("suite", "run_tests", json!({ "test_name": "roda" })),
        ],
        &mcp_executou,
    )
    .await;

    // MCP conectado nao e MCP autorizado: quem barrou foi a politica.
    assert_eq!(
        turno.desfecho("mcp"),
        DesfechoDaChamada::NegadaPelaPolitica,
        "{}",
        turno.texto("mcp")
    );
    assert!(
        !mcp_executou.load(Ordering::SeqCst),
        "a ferramenta negada rodou"
    );

    // Fora da raiz: erro da ferramenta, nao politica nem lista vazia. O nome
    // do arquivo que existe la nao aparece. Dentro da raiz a mesma ferramenta
    // lista, entao a recusa e do alvo.
    assert_eq!(turno.desfecho("dentro"), DesfechoDaChamada::Sucesso);
    assert!(
        turno.texto("dentro").contains("Cargo.toml"),
        "{}",
        turno.texto("dentro")
    );
    assert_eq!(turno.desfecho("fora"), DesfechoDaChamada::Erro);
    assert!(
        turno.texto("fora").contains(DENIAL_MESSAGE),
        "{}",
        turno.texto("fora")
    );
    assert!(!turno.texto("fora").contains("alvo.rs"));

    // Vazia: a busca terminou, e o texto diz que so olhou o diretorio da sessao.
    assert_eq!(turno.desfecho("vazia"), DesfechoDaChamada::Sucesso);
    let vazia = turno.texto("vazia");
    assert!(
        vazia.contains("No matches found in the session's working directory")
            && vazia.contains("Only that directory was searched"),
        "{vazia}"
    );

    // Teste encontrado por leitura, suite negada: achar o teste nao sustenta
    // que ele passou.
    assert_eq!(turno.desfecho("achou"), DesfechoDaChamada::Sucesso);
    assert!(
        turno.texto("achou").contains("lib.rs"),
        "{}",
        turno.texto("achou")
    );
    assert_eq!(
        turno.desfecho("suite"),
        DesfechoDaChamada::NegadaPelaPolitica,
        "{}",
        turno.texto("suite")
    );
    assert_eq!(
        turno.alegar_sucesso("achou", "repo_search"),
        Divergencia::Sustentada
    );
    assert!(matches!(
        turno.alegar_sucesso("suite", "run_tests"),
        Divergencia::AfirmaSucessoMasLedgerFalhou { .. }
    ));

    // Nenhuma resposta entrega ao turno remoto o caminho do host.
    for (id, texto) in &turno.ao_modelo {
        for dir in [sessao.path(), outro.path()] {
            assert!(
                !texto.contains(dir.to_str().expect("utf8")),
                "{id} revelou o caminho do host: {texto}"
            );
        }
    }
}

/// Com a suite permitida, o teste que existe mas esta `#[ignore]` continua
/// separado do que rodou. So Unix, como os testes que compilam no `run_tests`.
#[cfg(unix)]
#[tokio::test]
async fn teste_presente_e_nao_executado_nao_vira_evidencia_de_sucesso() {
    let sessao = tempfile::tempdir().expect("sessao");
    projeto_com_testes(sessao.path());
    let exec =
        ExecContext::with_working_dir(Some(sessao.path().to_str().expect("utf8").to_string()));
    let turno = revisar(
        &exec,
        vec![
            ("achou", "repo_search", json!({ "query": "fn parado" })),
            ("ignorado", "run_tests", json!({ "test_name": "parado" })),
            ("rodou", "run_tests", json!({ "test_name": "roda" })),
        ],
        &Arc::new(AtomicBool::new(false)),
    )
    .await;

    assert_eq!(turno.desfecho("achou"), DesfechoDaChamada::Sucesso);
    assert!(
        turno.texto("achou").contains("lib.rs"),
        "{}",
        turno.texto("achou")
    );

    let ignorado = turno.texto("ignorado");
    assert_eq!(
        turno.desfecho("ignorado"),
        DesfechoDaChamada::Erro,
        "{ignorado}"
    );
    assert!(
        ignorado.contains("Tests executed: 0") && ignorado.contains("No test was executed"),
        "{ignorado}"
    );
    assert!(matches!(
        turno.alegar_sucesso("ignorado", "run_tests"),
        Divergencia::AfirmaSucessoMasLedgerFalhou { .. }
    ));

    let rodou = turno.texto("rodou");
    assert_eq!(
        turno.desfecho("rodou"),
        DesfechoDaChamada::Sucesso,
        "{rodou}"
    );
    assert!(rodou.contains("Tests executed: 1"), "{rodou}");
    assert_eq!(
        turno.alegar_sucesso("rodou", "run_tests"),
        Divergencia::Sustentada
    );
}
