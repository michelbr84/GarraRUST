//! #1909, criterio 2 ("estado do checkout"): o que o `git_diff` diz sobre o
//! checkout tem de ser o que o git leu. Git real, pelo caminho do agente
//! (`execute`), como os vizinhos da #1258.

use super::*;
use crate::tools::repo_dir::{contexto_de_teste as ctx, repo_git_temporario};

fn git(dir: &std::path::Path, args: &[&str]) {
    let saida = std::process::Command::new("git")
        .current_dir(dir)
        // Sem o `.gitconfig` da maquina: um hook ou alias dela mudaria a fixture.
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .args(["-c", "user.email=test@test", "-c", "user.name=t"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .output()
        .expect("git");
    assert!(
        saida.status.success(),
        "git {args:?} falhou: {}",
        String::from_utf8_lossy(&saida.stderr)
    );
}

async fn rodar(dir: &std::path::Path, pedido: serde_json::Value) -> ToolOutput {
    let wd = dir.to_string_lossy().into_owned();
    GitDiffTool::new(Some(15), Some(500))
        .execute(&ctx(Some(&wd)), pedido)
        .await
        .expect("execute")
}

/// Um git que falhou nao leu checkout nenhum. Antes, o `status` fora de um
/// repositorio respondia "Working tree limpo" com cara de sucesso.
///
/// Dois jeitos de falhar: diretorio que nao e repositorio, e bare implicito
/// (`safe.bareRepository`).
#[tokio::test]
async fn git_que_falhou_nao_vira_checkout_limpo() {
    let sem_repo = tempfile::tempdir().expect("tmp");
    let bare = tempfile::tempdir().expect("tmp");
    git(bare.path(), &["init", "--bare", "-q", "."]);

    for dir in [sem_repo.path(), bare.path()] {
        for operacao in ["status", "diff"] {
            let saida = rodar(dir, serde_json::json!({ "operation": operacao })).await;
            assert!(saida.is_error, "{operacao}: {}", saida.content);
            assert!(!saida.content.contains("limpo"), "{}", saida.content);
            assert!(
                saida
                    .content
                    .contains(&format!("O git {operacao} falhou (código de saída: 12")),
                "{operacao}: {}",
                saida.content
            );
            // A causa que o git deu continua na resposta.
            assert!(saida.content.contains("STDERR:"), "{}", saida.content);
        }
    }
}

/// O pathspec que o git recusa tambem e falha, e nao diff vazio.
#[tokio::test]
async fn diff_recusado_pelo_git_e_erro_e_nomeia_o_intervalo() {
    let repo = repo_git_temporario("alvo-recusado", "ramo-recusado");
    let saida = rodar(
        repo.path(),
        serde_json::json!({"operation": "diff", "file_path": ":(bogus)x"}),
    )
    .await;
    assert!(saida.is_error, "{}", saida.content);
    assert!(saida.content.contains("Intervalo:"), "{}", saida.content);
}

/// Mudanca ja no indice (`git add`) saia como "Desconhecido".
#[tokio::test]
async fn status_nomeia_o_que_esta_no_indice() {
    let repo = repo_git_temporario("base", "ramo-indice");
    let dir = repo.path();
    let escrever = |nome: &str, texto: &str| std::fs::write(dir.join(nome), texto).expect("write");
    for nome in ["indice", "ambos", "apagado", "antigo"] {
        escrever(nome, &format!("conteudo de {nome}\n"));
    }
    git(dir, &["add", "indice", "ambos", "apagado", "antigo"]);
    git(
        dir,
        &[
            "commit", "-qm", "segundo", "--", "indice", "ambos", "apagado", "antigo",
        ],
    );

    escrever("indice", "mudou\n");
    escrever("ambos", "mudou\n");
    escrever("novo", "arquivo novo\n");
    git(dir, &["add", "indice", "ambos", "novo"]);
    escrever("ambos", "mudou de novo\n");
    git(dir, &["rm", "-q", "apagado"]);
    git(dir, &["mv", "antigo", "renomeado"]);
    escrever("solto", "nao rastreado\n");

    let saida = rodar(dir, serde_json::json!({"operation": "status"})).await;
    assert!(!saida.is_error, "{}", saida.content);
    let linhas: Vec<&str> = saida.content.lines().collect();
    for esperada in [
        "Modificado: base.txt",
        "Modificado (no índice): indice",
        "Modificado (no índice) e Modificado (fora do índice): ambos",
        "Adicionado (no índice): novo",
        "Deletado (no índice): apagado",
        "Renomeado (no índice): antigo -> renomeado",
        "Não rastreado: solto",
    ] {
        assert!(linhas.contains(&esperada), "{esperada}\n{}", saida.content);
    }
    assert!(!saida.content.contains("Desconhecido"), "{}", saida.content);
}

/// Conflito de merge tambem saia como "Desconhecido".
#[tokio::test]
async fn status_nomeia_conflito_de_merge() {
    let repo = repo_git_temporario("disputado", "ramo-a");
    let dir = repo.path();
    git(dir, &["commit", "-qam", "lado a"]);
    git(dir, &["checkout", "-qb", "ramo-b", "HEAD~1"]);
    std::fs::write(dir.join("disputado.txt"), "lado b\n").expect("write");
    git(dir, &["commit", "-qam", "lado b"]);
    // O merge sai com codigo 1 porque ha conflito: e o que se quer aqui.
    let merge = std::process::Command::new("git")
        .current_dir(dir)
        // Sem o `.gitconfig` da maquina: um hook ou alias dela mudaria a fixture.
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .args(["-c", "user.email=test@test", "-c", "user.name=t"])
        .args(["merge", "ramo-a"])
        .output()
        .expect("git");
    assert!(!merge.status.success(), "o merge nao deu conflito");

    let saida = rodar(dir, serde_json::json!({"operation": "status"})).await;
    assert!(
        saida
            .content
            .lines()
            .any(|l| l == "Conflito de merge (UU): disputado.txt"),
        "{}",
        saida.content
    );
}

/// O filtro de segredos tira linhas inteiras. No `status` isso apaga um
/// ARQUIVO da lista; no `diff`, uma mudanca. A resposta diz quantas, sem
/// repetir o que elas traziam.
#[tokio::test]
async fn linha_omitida_por_segredo_e_contada() {
    let repo = repo_git_temporario("config", "ramo-segredo");
    let dir = repo.path();

    // Sem nada a omitir, nenhum aviso.
    for operacao in ["status", "diff"] {
        let saida = rodar(dir, serde_json::json!({ "operation": operacao })).await;
        assert!(!saida.content.contains("omitida"), "{}", saida.content);
    }

    std::fs::write(dir.join("config.txt"), "password=valor-do-teste\nvisivel\n").expect("write");
    std::fs::write(dir.join("api_keys.rs"), "x\n").expect("write");

    for (operacao, escondido) in [("status", "api_keys.rs"), ("diff", "valor-do-teste")] {
        let saida = rodar(dir, serde_json::json!({ "operation": operacao })).await;
        assert!(!saida.is_error, "{}", saida.content);
        assert!(!saida.content.contains(escondido), "{}", saida.content);
        assert!(
            saida.content.contains("Aviso: 1 linha(s) omitida(s)"),
            "{operacao}: {}",
            saida.content
        );
    }
}

/// O aviso nao pode ser a linha que o teto de linhas esconde.
#[tokio::test]
async fn limite_de_linhas_nao_esconde_o_aviso_de_omissao() {
    let repo = repo_git_temporario("config", "ramo-limite");
    std::fs::write(repo.path().join("config.txt"), "a\nb\nc\ntoken=x\n").expect("write");
    std::fs::write(repo.path().join("api_keys.rs"), "x\n").expect("write");
    let wd = repo.path().to_string_lossy().into_owned();
    for operacao in ["status", "diff"] {
        let saida = GitDiffTool::new(Some(15), Some(1))
            .execute(
                &ctx(Some(&wd)),
                serde_json::json!({ "operation": operacao }),
            )
            .await
            .expect("execute");
        assert!(
            saida.content.contains("ocultas por limite"),
            "{}",
            saida.content
        );
        assert!(saida.content.contains("omitida(s)"), "{}", saida.content);
    }
}

/// Fora de um repositorio o `git diff` imprime a ajuda inteira do
/// `--no-index`, que nao diz nada sobre o checkout e afoga a causa.
#[tokio::test]
async fn falha_do_diff_nao_traz_o_manual_do_git() {
    let sem_repo = tempfile::tempdir().expect("tmp");
    let saida = rodar(sem_repo.path(), serde_json::json!({"operation": "diff"})).await;
    assert!(saida.is_error, "{}", saida.content);
    assert!(
        saida.content.contains("Not a git repository"),
        "{}",
        saida.content
    );
    assert!(!saida.content.contains("usage:"), "{}", saida.content);
    assert!(!saida.content.contains("--no-index ["), "{}", saida.content);
}

/// O schema anuncia `max_lines`, mas o valor era ignorado. Ele so REDUZ o
/// teto da tool: pedir mais, ou pedir um valor sem sentido, vale o teto.
#[tokio::test]
async fn max_lines_do_pedido_reduz_o_teto_e_nunca_o_aumenta() {
    let repo = repo_git_temporario("config", "ramo-teto");
    let texto: String = (0..30).map(|i| format!("linha {i}\n")).collect();
    std::fs::write(repo.path().join("config.txt"), texto).expect("write");
    let wd = repo.path().to_string_lossy().into_owned();
    let tool = GitDiffTool::new(Some(15), Some(10));
    let mut mudancas = Vec::new();
    for pedido in [
        serde_json::json!(3),
        serde_json::json!(10),
        serde_json::json!(5000),
        serde_json::json!(0),
        serde_json::json!(-1),
        serde_json::json!("3"),
    ] {
        let saida = tool
            .execute(
                &ctx(Some(&wd)),
                serde_json::json!({"operation": "diff", "max_lines": pedido}),
            )
            .await
            .expect("execute");
        assert!(!saida.is_error, "{}", saida.content);
        assert!(
            saida.content.contains("ocultas por limite"),
            "{}",
            saida.content
        );
        // Linhas do diff mostradas: do cabecalho `diff --git` ate o aviso.
        let depois = &saida.content[saida.content.find("diff --git").expect("diff")..];
        let corpo = &depois[..depois.find("\n\n...").expect("aviso")];
        mudancas.push(corpo.lines().count());
    }
    assert_eq!(mudancas, [3, 10, 10, 10, 10, 10]);

    // O `status` obedece ao mesmo campo.
    let saida = tool
        .execute(
            &ctx(Some(&wd)),
            serde_json::json!({"operation": "status", "max_lines": 1}),
        )
        .await
        .expect("execute");
    assert!(
        saida.content.contains("ocultas por limite"),
        "{}",
        saida.content
    );
}
