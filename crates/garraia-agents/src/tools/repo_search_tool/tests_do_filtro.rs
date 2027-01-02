//! `file_pattern` e `max_results` valem tambem sem o `rg` (#1909).

use super::argumentos::{FILTRO_SO_COM_RG, nome_simples};
use super::*;

#[test]
fn nome_simples_so_aceita_o_que_o_grep_le_igual_ao_rg() {
    for (padrao, nome) in [
        ("*.rs", "*.rs"),
        ("**/*.rs", "*.rs"),
        ("Cargo.toml", "Cargo.toml"),
        ("teste_?.py", "teste_?.py"),
        (".env*", ".env*"),
    ] {
        assert_eq!(nome_simples(padrao), Some(nome), "{padrao}");
    }
    for padrao in [
        "src/*.rs",
        "**/src/*.rs",
        "!*.rs",
        "*.{rs,py}",
        "[ab].rs",
        "-f",
        "/OFF",
        "a\\b",
        "a b",
        "..",
        "**/",
    ] {
        assert_eq!(nome_simples(padrao), None, "{padrao}");
    }
}

/// O filtro chega ao comando dos dois fallbacks; o que eles nao sabem aplicar
/// e recusado, nunca ignorado.
#[test]
fn fallback_aplica_o_filtro_ou_recusa() {
    let (programa, args) = comando_do_fallback(false, "q", Some("**/*.rs"), 2, 7).expect("grep");
    assert_eq!(programa, "grep");
    let term = args.iter().position(|a| a == "--").expect("terminador");
    let filtro = args.iter().position(|a| a == "--include=*.rs");
    assert!(filtro.expect("filtro") < term, "{args:?}");
    assert!(args.windows(2).any(|p| p == ["-m", "7"]), "{args:?}");

    let (programa, args) = comando_do_fallback(true, "q", Some("*.rs"), 2, 7).expect("findstr");
    assert_eq!(programa, "findstr");
    assert_eq!(args, ["/s", "/n", "/C:q", "*.rs"]);

    for so_no_grep in ["a?.rs", "*."] {
        assert!(comando_do_fallback(false, "q", Some(so_no_grep), 2, 7).is_ok());
        assert_eq!(
            comando_do_fallback(true, "q", Some(so_no_grep), 2, 7),
            Err(FILTRO_SO_COM_RG)
        );
    }

    for windows in [true, false] {
        assert_eq!(
            comando_do_fallback(windows, "q", Some("src/*.rs"), 2, 7),
            Err(FILTRO_SO_COM_RG)
        );
        // Sem filtro, ou com o vazio que o `rg` tambem ignora, busca em tudo.
        assert_eq!(
            comando_do_fallback(windows, "q", Some(""), 2, 7),
            comando_do_fallback(windows, "q", None, 2, 7)
        );
    }
}

/// O `grep` de verdade, com os argumentos que a tool monta.
#[cfg(not(windows))]
#[test]
fn grep_do_fallback_nao_devolve_arquivo_fora_do_filtro() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir(dir.path().join("src")).expect("mkdir");
    std::fs::write(dir.path().join("src/a.rs"), "agulha\nagulha\n").expect("write");
    std::fs::write(dir.path().join("src/b.py"), "agulha\n").expect("write");

    let (programa, args) = comando_do_fallback(false, "agulha", Some("*.rs"), 0, 1).expect("grep");
    let saida = std::process::Command::new(programa)
        .args(args)
        .current_dir(dir.path())
        .output()
        .expect("grep tem de existir em Unix");
    assert_eq!(
        String::from_utf8_lossy(&saida.stdout),
        "./src/a.rs:1:agulha\n",
        "stderr={:?}",
        String::from_utf8_lossy(&saida.stderr)
    );
}

#[cfg(not(windows))]
async fn buscar(dir: &Path, entrada: serde_json::Value) -> ToolOutput {
    RepoSearchTool::new(Some(10), None)
        .execute(
            &crate::tools::repo_dir::contexto_de_teste(Some(&dir.to_string_lossy())),
            entrada,
        )
        .await
        .expect("executa")
}

/// Um filtro que nao casa com arquivo nenhum sai igual a texto que nao existe:
/// a resposta tem de dizer que houve filtro, sem ecoar o padrao.
#[cfg(not(windows))]
#[tokio::test]
async fn vazio_com_filtro_diz_que_houve_filtro() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("a.rs"), "agulha\n").expect("write");

    let com = buscar(
        dir.path(),
        serde_json::json!({"query": "agulha", "file_pattern": "*.zig"}),
    )
    .await;
    assert!(!com.is_error, "{}", com.content);
    assert!(
        com.content.starts_with("No matches found"),
        "{}",
        com.content
    );
    assert!(
        com.content.contains("A file_pattern filter was applied"),
        "{}",
        com.content
    );
    assert!(!com.content.contains("zig"), "{}", com.content);

    let sem = buscar(dir.path(), serde_json::json!({"query": "ausente"})).await;
    assert!(!sem.content.contains("file_pattern"), "{}", sem.content);
}

/// `rg` e `grep` com limite zero saem com 1 sem procurar.
#[cfg(not(windows))]
#[tokio::test]
async fn max_results_zero_nao_vira_busca_vazia() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("a.rs"), "agulha\n").expect("write");

    let saida = buscar(
        dir.path(),
        serde_json::json!({"query": "agulha", "max_results": 0}),
    )
    .await;
    assert!(saida.content.contains("a.rs"), "{}", saida.content);
}

/// Pela tool, sem o `rg`: o filtro que so ele entende e recusado, e o `grep`
/// nem chega a rodar.
#[cfg(unix)]
#[tokio::test]
async fn sem_rg_o_filtro_que_so_ele_entende_e_recusado_sem_buscar() {
    use crate::sandbox_spawn::testes::{RuntimeFalso, TRAVA_DO_PATH, policy_docker};

    let _t = TRAVA_DO_PATH.lock().await;
    let dir = tempfile::tempdir().expect("tempdir");
    let falso = RuntimeFalso::novo(
        "for a in \"$@\"; do [ \"$a\" = rg ] && { echo 'exec: \"rg\": executable file not \
         found in $PATH' >&2; exit 127; }; done; echo achou-com-grep",
    );
    let saida = RepoSearchTool::new(Some(10), None)
        .com_sandbox(policy_docker())
        .execute(
            &crate::tools::repo_dir::contexto_de_teste(Some(&dir.path().to_string_lossy())),
            serde_json::json!({"query": "agulha", "file_pattern": "src/*.rs"}),
        )
        .await
        .expect("executa");

    assert!(saida.is_error, "{}", saida.content);
    assert_eq!(saida.content, FILTRO_SO_COM_RG);
    let rodou = |programa: &str| falso.invocacoes().iter().flatten().any(|a| a == programa);
    assert!(rodou("rg"), "{:?}", falso.invocacoes());
    assert!(!rodou("grep"), "{:?}", falso.invocacoes());
}
