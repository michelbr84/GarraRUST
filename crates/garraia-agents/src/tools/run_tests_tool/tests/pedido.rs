//! O comando como o humano o le no pedido de confirmacao (#1912, #2416).

use super::*;

/// #1912: quem aprova le o comando, filtro incluso, numa linha so e sem
/// caractere que inverta ou esconda parte dela.
#[tokio::test]
async fn pedido_de_confirmacao_mostra_o_comando() {
    let dir = tempfile::tempdir().expect("tmp");
    let tool = RunTestsTool::new_with_confirmation(Some(1));
    let out = tool
        .execute(
            &ctx(Some(dir.path().to_str().expect("utf8")), false),
            serde_json::json!({
                "framework": "pytest",
                "test_name": "test_a.py\u{202e}\u{2028}```x",
            }),
        )
        .await
        .expect("executa");
    assert!(out.requires_confirmation, "{}", out.content);
    assert!(
        out.content.contains(concat!(
            "```\n",
            r#"["python", "-m", "pytest", "test_a.py\u202e\u2028\u0060\u0060\u0060x", "-v"]"#,
            "\n```"
        )),
        "{}",
        out.content
    );
}

/// #2416: dois `argv` diferentes nunca saem iguais no pedido, que segue numa
/// linha so, em ASCII visivel e sem crase, e volta ao `argv` original.
#[test]
fn argv_diferentes_nunca_saem_iguais_no_pedido() {
    let casos: [&[&str]; 15] = [
        &["a b"],
        &["a", "b"],
        &["a\",\"b"],
        &["test_a?.py"],
        &["test_a`.py"],
        &["test_a\\u0060.py"],
        &["test_a.py"],
        &["test_a\u{200b}.py"],
        &["test_\u{430}.py"],
        &["a\u{a0}b"],
        &["a\u{2028}b"],
        &["a\nb"],
        &["a\u{7f}b"],
        &["a\u{1b}b"],
        &["a\u{e0041}b"],
    ];
    let mut vistos = std::collections::HashSet::new();
    for args in casos {
        let mut cmd = Command::new("pytest");
        cmd.args(args);
        let texto = RunTestsTool::comando_no_pedido(&cmd);
        assert!(
            texto
                .chars()
                .all(|c| (c == ' ' || c.is_ascii_graphic()) && c != '`'),
            "{texto:?}"
        );
        let lido: Vec<String> = serde_json::from_str(&texto).expect("JSON");
        assert_eq!(lido, RunTestsTool::argv(&cmd));
        assert!(vistos.insert(texto.clone()), "repetido: {texto}");
    }
}

/// #2416: o mesmo pela tool, com o filtro que o modelo escolhe.
#[tokio::test]
async fn pedido_distingue_filtros_que_antes_liam_iguais() {
    let dir = tempfile::tempdir().expect("tmp");
    let tool = RunTestsTool::new_with_confirmation(Some(1));
    let mut lidos = Vec::new();
    for filtro in ["test_a?.py", "test_a`.py"] {
        let out = tool
            .execute(
                &ctx(Some(dir.path().to_str().expect("utf8")), false),
                serde_json::json!({ "framework": "pytest", "test_name": filtro }),
            )
            .await
            .expect("executa");
        assert!(out.requires_confirmation, "{}", out.content);
        // Sem o marcador: ele ja difere, e o humano nao o le.
        lidos.push(ApprovalFingerprint::strip_marker(&out.content));
    }
    assert_ne!(lidos[0], lidos[1]);
}

/// O diretorio tambem: dois caminhos diferentes nunca leem iguais. So onde o
/// sistema de arquivos aceita esses nomes.
#[cfg(unix)]
#[tokio::test]
async fn pedido_distingue_diretorios_que_antes_liam_iguais() {
    let sessao = tempfile::tempdir().expect("tmp da sessao");
    let raiz = tempfile::tempdir().expect("tmp do alvo");
    let tool = RunTestsTool::new_with_confirmation(Some(1));
    let mut lidos = std::collections::HashSet::new();
    for nome in ["a?b", "a`b", "a\nb", "a\u{200b}b"] {
        let dir = raiz.path().join(nome);
        std::fs::create_dir(&dir).expect("cria");
        let out = tool
            .execute(
                &ctx(Some(sessao.path().to_str().expect("utf8")), false),
                serde_json::json!({
                    "framework": "pytest",
                    "working_dir": dir.to_str().expect("utf8"),
                }),
            )
            .await
            .expect("executa");
        assert!(out.requires_confirmation, "{}", out.content);
        assert!(
            lidos.insert(ApprovalFingerprint::strip_marker(&out.content)),
            "repetido: {}",
            out.content
        );
    }
}
