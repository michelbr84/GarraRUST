//! #1909/#1915: a resposta do `code_review` diz o que ficou de fora. Git real,
//! sem rede.

use super::tests::tool_com_eco;
use super::*;
use crate::providers::LlmResponse;
use crate::tools::repo_dir::{contexto_de_teste as ctx, repo_git_temporario};

/// O cabecalho da resposta, sem o corpo (que no eco e o prompt inteiro).
fn cabecalho(conteudo: &str) -> &str {
    conteudo.split_once("\n---\n").expect("tem corpo").0
}

/// Um repositorio com um `grande.txt` novo de `linhas` linhas, que o `add -N`
/// faz aparecer no `git diff`.
fn repo_com_linhas(linhas: usize) -> (tempfile::TempDir, String) {
    let repo = repo_git_temporario("alvo-cobertura", "ramo-cobertura");
    let caminho = repo.path().join("grande.txt");
    std::fs::write(&caminho, "linha\n".repeat(linhas)).expect("write");
    let add = std::process::Command::new("git")
        .current_dir(repo.path())
        .args(["add", "-N", "grande.txt"])
        .status()
        .expect("git");
    assert!(add.success());
    let wd = repo.path().to_string_lossy().into_owned();
    (repo, wd)
}

async fn revisa(tool: &CodeReviewTool, wd: &str, file_path: &str) -> ToolOutput {
    tool.execute(
        &ctx(Some(wd)),
        serde_json::json!({ "file_path": file_path }),
    )
    .await
    .expect("execute")
}

/// So o LLM sabia do corte: quem pediu lia uma revisao com cara de completa.
#[tokio::test]
async fn diff_cortado_e_dito_no_cabecalho() {
    let (_repo, wd) = repo_com_linhas(MAX_DIFF_LINES + 500);
    let saida = revisa(&tool_com_eco(), &wd, "grande.txt").await;
    assert!(!saida.is_error, "{}", saida.content);
    let topo = cabecalho(&saida.content);
    assert!(topo.contains("**Revisão parcial:**"), "{topo}");
    assert!(
        topo.contains(&format!("primeiras {MAX_DIFF_LINES} de ")),
        "{topo}"
    );
}

#[tokio::test]
async fn diff_inteiro_nao_ganha_aviso() {
    let (_repo, wd) = repo_com_linhas(3);
    let saida = revisa(&tool_com_eco(), &wd, "grande.txt").await;
    assert!(!saida.is_error, "{}", saida.content);
    assert!(
        !saida.content.contains("Revisão parcial"),
        "{}",
        saida.content
    );
    assert!(
        !saida.content.contains("Revisão incompleta"),
        "{}",
        saida.content
    );
}

/// O teto e inclusivo: exatamente `MAX_DIFF_LINES` linhas passam inteiras.
#[test]
fn o_corte_comeca_depois_do_teto() {
    let no_teto = DiffParaRevisao::novo("x\n".repeat(MAX_DIFF_LINES));
    assert_eq!(no_teto.cortado_de, None);
    assert_eq!(no_teto.texto.lines().count(), MAX_DIFF_LINES);

    let acima = DiffParaRevisao::novo("x\n".repeat(MAX_DIFF_LINES + 1));
    assert_eq!(acima.cortado_de, Some(MAX_DIFF_LINES + 1));
    assert_eq!(
        acima.texto.lines().filter(|l| *l == "x").count(),
        MAX_DIFF_LINES
    );
    // O LLM continua sabendo do corte.
    assert!(acima.texto.contains("diff truncated, 1001 lines total"));
}

/// O git sai com sucesso e sem saida para um caminho que nao existe ou que
/// nunca foi adicionado; nenhum dos dois e "nenhuma mudanca".
#[tokio::test]
async fn caminho_inexistente_ou_nao_rastreado_nao_vira_sem_mudanca() {
    let repo = repo_git_temporario("alvo-caminho", "ramo-caminho");
    std::fs::write(repo.path().join("novo.txt"), "novo\n").expect("write");
    let wd = repo.path().to_string_lossy().into_owned();

    for caminho in ["nao-existe.rs", "novo.txt"] {
        let saida = revisa(&tool_com_eco(), &wd, caminho).await;
        assert!(saida.is_error, "{}", saida.content);
        assert!(
            saida.content.contains("nothing was reviewed")
                && saida.content.contains("not tracked by git"),
            "{}",
            saida.content
        );
        assert!(
            !saida.content.contains("no changes found"),
            "{}",
            saida.content
        );
    }
}

/// Provedor que para pelo motivo dado.
struct ProvedorQuePara(&'static str);

#[async_trait]
impl LlmProvider for ProvedorQuePara {
    fn provider_id(&self) -> &str {
        "para-de-teste"
    }

    async fn complete(&self, _request: &LlmRequest) -> Result<LlmResponse> {
        Ok(LlmResponse {
            content: vec![ContentBlock::Text {
                text: "1. primeiro problema".to_string(),
            }],
            model: "para".to_string(),
            stop_reason: Some(self.0.to_string()),
            usage: None,
        })
    }

    async fn health_check(&self) -> Result<bool> {
        Ok(true)
    }
}

/// Uma lista de problemas cortada no meio nao passa por lista completa.
#[tokio::test]
async fn resposta_do_modelo_cortada_e_dita() {
    let (_repo, wd) = repo_com_linhas(3);
    for (motivo, avisa) in [
        ("max_tokens", true),
        ("length", true),
        ("content_filter", true),
        ("end_turn", false),
    ] {
        let tool = CodeReviewTool::new(Arc::new(ProvedorQuePara(motivo)), "m", Some(15));
        let saida = revisa(&tool, &wd, "grande.txt").await;
        assert!(!saida.is_error, "{}", saida.content);
        assert_eq!(
            saida.content.contains("**Revisão incompleta:**"),
            avisa,
            "{motivo}: {}",
            saida.content
        );
        assert!(saida.content.contains("1. primeiro problema"));
    }
}
