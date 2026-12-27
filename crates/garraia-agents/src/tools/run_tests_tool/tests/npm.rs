//! `npm test` real sem teste executado (#1915).

use super::*;

/// Com o `node --test`, que nao pede instalacao.
#[cfg(unix)]
#[tokio::test]
async fn npm_todo_pulado_nao_e_sucesso() {
    let tem_npm = std::process::Command::new("npm")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    if !tem_npm {
        eprintln!("npm ausente: teste nao executado");
        return;
    }
    let dir = tempfile::tempdir().expect("tmp");
    std::fs::write(
        dir.path().join("package.json"),
        r#"{"name":"p","version":"1.0.0","scripts":{"test":"node --test a.test.js"}}"#,
    )
    .expect("package.json");
    let rodar = async |corpo: &str| {
        std::fs::write(
            dir.path().join("a.test.js"),
            format!("const test = require('node:test');\n{corpo}\n"),
        )
        .expect("a.test.js");
        RunTestsTool::new(Some(60))
            .execute(
                &ctx(Some(dir.path().to_str().expect("utf8")), false),
                serde_json::json!({ "framework": "npm" }),
            )
            .await
            .expect("executa")
    };

    let out = rodar("test('a', () => {});").await;
    assert!(!out.is_error, "{}", out.content);

    let out = rodar("test.skip('a', () => {});").await;
    assert!(out.is_error, "{}", out.content);
    assert!(out.content.contains("Exit code: 0"), "{}", out.content);
    assert!(
        out.content.contains("Tests executed: 0 (1 skipped)"),
        "{}",
        out.content
    );
}
