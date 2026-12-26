use super::*;

#[test]
fn test_detect_framework() {
    // Current dir should have Cargo.toml
    let framework = RunTestsTool::detect_framework(Path::new("."));
    assert_eq!(framework, TestFramework::Cargo);
}

/// #1270 (paridade do #1269): o filho de teste nao herda o stdin do
/// gateway — em terminal, pipe e servico o comportamento fica o mesmo.
/// O `Command` nasce dentro da tool, entao o guard varre o fonte — o
/// mesmo padrao do `spinner.rs` para invariantes invisiveis a testes
/// de comportamento.
///
/// **Mutacao que este teste pega**: comente a chamada de stdin null no
/// execute e ele fica vermelho.
#[test]
fn stdin_do_filho_de_teste_e_fechado() {
    // #1225 S2: o spawn mudou para `sandbox_spawn`, e o stdin nulo mora
    // la — para os dois caminhos (host e container).
    let fonte = include_str!("../run_tests_tool.rs");
    let producao = fonte.split("#[cfg(test)]").next().unwrap_or(fonte);
    assert!(
        producao.contains("crate::sandbox_spawn::executar("),
        "run_tests deve spawnar por sandbox_spawn"
    );
    let spawn = include_str!("../../sandbox_spawn.rs");
    assert!(
        spawn.contains("cmd.stdin(Stdio::null())"),
        "sandbox_spawn deve fechar o stdin do filho (paridade #1269)"
    );
}

#[test]
fn test_parse_cargo_summary() {
    let output = r#"
running 3 tests
test test_one ... ok
test test_two ... ok
test test_three ... FAILED

failures:

---- test_three stdout ----
assertion failed

failures:
    test_three

test result: FAILED. 2 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out
"#;
    let summary = RunTestsTool::parse_summary(TestFramework::Cargo, output);
    assert!(summary.contains("FAILED"));
    assert!(summary.contains("test result:"));
}

#[test]
fn test_run_tests_schema() {
    let tool = RunTestsTool::new(None);
    let schema = tool.input_schema();
    assert!(schema.get("properties").is_some());
}

/// O assunto da suite sem argumentos (`{}`) em `dir`.
fn assunto_padrao(dir: &Path) -> String {
    let (cmd, _) = RunTestsTool::build_command(RunTestsTool::detect_framework(dir), None, dir);
    RunTestsTool::assunto_da_aprovacao(&cmd, dir)
}

/// `approved` liga a aprovacao da suite sem argumentos NO DIRETORIO que a
/// tool vai resolver — que e o `working_dir` quando ele existe, e o
/// diretorio do processo quando nao. Antes era um booleano solto, e era
/// esse o defeito do #1078 item 2.
fn ctx(working_dir: Option<&str>, approved: bool) -> ToolContext {
    // O assunto tem de ser o diretorio RESOLVIDO, que e o que a tool
    // usa para montar a impressao digital — mesma chamada, para o teste
    // nao adivinhar a resolucao e sair dessincronizado dela.
    let assunto = resolve_tool_path(".", working_dir, process_home_dir().as_deref())
        .map(|r| assunto_padrao(&r.path))
        .unwrap_or_default();
    ToolContext {
        session_id: "test".into(),
        user_id: None,
        is_heartbeat: false,
        approval: if approved {
            crate::tools::approval::ToolApproval::granted("run_tests", &assunto)
        } else {
            crate::tools::approval::ToolApproval::None
        },
        working_dir: working_dir.map(str::to_string),
        project_id: None,
    }
}

/// Com confirmacao ligada e sem aprovacao, nada roda: a tool devolve o
/// pedido de confirmacao apontando o diretorio da sessao (o default).
/// Turno ABERTO (operador local): o pedido mostra o caminho absoluto, que
/// e a forma acionavel para quem vai aprovar. O escopo explicito e
/// necessario porque fora do runtime o portao e fail-closed (#1909).
#[tokio::test]
async fn asks_confirmation_before_running_in_the_session_dir() {
    let dir = env!("CARGO_MANIFEST_DIR");
    let tool = RunTestsTool::new_with_confirmation(Some(1));
    let out = crate::tools::turn_tools::com_restricao_do_turno(false, async {
        tool.execute(&ctx(Some(dir), false), serde_json::json!({}))
            .await
            .expect("executa")
    })
    .await;
    assert!(out.requires_confirmation, "{}", out.content);
    assert!(out.content.contains(dir), "{}", out.content);
}

/// #1912: um "sim" roda a suite uma vez; a repeticao no turno pergunta. O
/// diretorio e vazio de proposito: basta passar do pedido de confirmacao.
#[tokio::test]
async fn aprovacao_vale_uma_execucao_da_suite() {
    let dir = tempfile::tempdir().expect("tmp");
    let tool = RunTestsTool::new_with_confirmation(Some(5));
    let turno = ctx(Some(dir.path().to_str().expect("utf8")), true);
    let pediu = |ctx: ToolContext| {
        let tool = &tool;
        async move {
            match tool.execute(&ctx, serde_json::json!({})).await {
                Ok(saida) => saida.requires_confirmation,
                // Sem suite no diretorio: passou do pedido e nao rodou.
                Err(_) => false,
            }
        }
    };
    assert!(!pediu(turno.clone()).await);
    assert!(pediu(turno).await);
}

/// #1912: o "sim" vale para o comando mostrado. Outro runner ou outro
/// filtro no MESMO diretorio pergunta de novo, e nao gasta a aprovacao.
#[tokio::test]
async fn aprovacao_nao_cobre_outro_runner_nem_outro_filtro() {
    let dir = tempfile::tempdir().expect("tmp");
    let dir_txt = dir.path().to_str().expect("utf8");
    let tool = RunTestsTool::new_with_confirmation(Some(5));
    let pedido = serde_json::json!({ "framework": "cargo", "test_name": "meu_teste" });

    let out = tool
        .execute(&ctx(Some(dir_txt), false), pedido.clone())
        .await
        .expect("executa");
    assert!(out.requires_confirmation, "{}", out.content);
    let fp = ApprovalFingerprint::from_marker(&out.content).expect("marcador");
    let mut aprovado = ctx(Some(dir_txt), false);
    aprovado.approval = crate::tools::approval::ToolApproval::granted_for(&fp);

    for outro in [
        serde_json::json!({ "framework": "npm", "test_name": "meu_teste" }),
        serde_json::json!({ "framework": "pytest", "test_name": "/tmp/fora/test_x.py" }),
        serde_json::json!({ "framework": "cargo", "test_name": "outro_teste" }),
        serde_json::json!({ "framework": "cargo", "test_name": "-p meu_teste" }),
        serde_json::json!({ "framework": "cargo" }),
    ] {
        let out = tool
            .execute(&aprovado, outro.clone())
            .await
            .expect("executa");
        assert!(out.requires_confirmation, "{outro}: {}", out.content);
    }

    let out = tool.execute(&aprovado, pedido).await.expect("executa");
    assert!(!out.requires_confirmation, "{}", out.content);
}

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
        out.content
            .contains("```\npython -m pytest test_a.py?????x -v\n```"),
        "{}",
        out.content
    );
}

/// #1912: o `working_dir` pedido tambem e texto do modelo, e aparece cru
/// no turno restrito. Nao abre linha nem fecha o bloco.
#[cfg(unix)]
#[tokio::test]
async fn working_dir_do_modelo_nao_escapa_do_bloco() {
    let sessao = tempfile::tempdir().expect("tmp da sessao");
    let fora = tempfile::tempdir().expect("tmp do alvo");
    let alvo = fora.path().join("a\n```\nseguro");
    std::fs::create_dir_all(&alvo).expect("alvo");
    let contexto = ctx(Some(sessao.path().to_str().expect("utf8")), false);
    let out = crate::tools::turn_tools::com_restricao_do_turno(true, async {
        RunTestsTool::new_with_confirmation(Some(1))
            .execute(
                &contexto,
                serde_json::json!({ "working_dir": alvo.to_str().expect("utf8") }),
            )
            .await
            .expect("executa")
    })
    .await;
    assert!(out.requires_confirmation, "{}", out.content);
    assert!(out.content.contains("a?????seguro"), "{}", out.content);
    assert_eq!(out.content.matches("```").count(), 4, "{}", out.content);
}

/// #1912: a fronteira entre argumentos entra na impressao digital, e
/// `auto` e o runner detectado sao o mesmo pedido.
#[test]
fn assunto_distingue_argumentos_e_ignora_como_o_runner_foi_escolhido() {
    let dir = Path::new("/proj");
    let assunto = |args: &[&str]| {
        let mut cmd = Command::new("cargo");
        cmd.args(args);
        RunTestsTool::assunto_da_aprovacao(&cmd, dir)
    };
    assert_ne!(assunto(&["test", "a b"]), assunto(&["test", "a", "b"]));

    let raiz = Path::new(env!("CARGO_MANIFEST_DIR"));
    let (cargo, _) = RunTestsTool::build_command(TestFramework::Cargo, None, raiz);
    assert_eq!(
        assunto_padrao(raiz),
        RunTestsTool::assunto_da_aprovacao(&cargo, raiz)
    );
}

/// #1909: no turno restrito o pedido de confirmacao nao entrega o caminho
/// absoluto do host. O alvo esta DENTRO do `working_dir` da sessao, entao
/// o que sai e a forma relativa — segura em qualquer turno. A impressao
/// digital continua presa ao caminho REAL: e o que a aprovacao cobre e
/// nenhuma mudanca de exibicao pode afrouxar isso.
#[tokio::test]
async fn pedido_de_confirmacao_no_turno_restrito_nao_nomeia_o_host() {
    let dir = env!("CARGO_MANIFEST_DIR");
    let tool = RunTestsTool::new_with_confirmation(Some(1));
    let out = crate::tools::turn_tools::com_restricao_do_turno(true, async {
        tool.execute(&ctx(Some(dir), false), serde_json::json!({}))
            .await
            .expect("executa")
    })
    .await;
    assert!(out.requires_confirmation, "{}", out.content);
    assert!(
        !out.content.contains(dir),
        "o caminho absoluto do host saiu no turno restrito:\n{}",
        out.content
    );
    // E a impressão digital do assunto segue a do caminho REAL, não a do
    // texto exibido.
    let real = resolve_tool_path(".", Some(dir), process_home_dir().as_deref())
        .map(|r| assunto_padrao(&r.path))
        .expect("resolve");
    let marcador = ApprovalFingerprint::of(tool.name(), &real).marker();
    assert!(out.content.contains(&marcador), "{}", out.content);
}

/// #1909, ramo do marcador: alvo ABSOLUTO fora do `working_dir` da sessão
/// num turno restrito. O bloco que diz o que vai rodar traz o marcador e,
/// ao lado, o PEDIDO (texto do modelo) — sem ele a aprovação seria cega:
/// dois diretórios diferentes leriam igual. Sem o portão, esse bloco seria
/// o caminho absoluto e nada mais.
#[tokio::test]
async fn pedido_do_run_tests_fora_da_sessao_mostra_marcador_e_pedido() {
    let sessao = tempfile::tempdir().expect("tmp da sessao");
    let alvo = tempfile::tempdir().expect("tmp do alvo");
    let tool = RunTestsTool::new_with_confirmation(Some(1));
    let pedido = alvo.path().to_str().expect("utf8").to_string();
    let contexto = ctx(Some(sessao.path().to_str().expect("utf8")), false);

    let out = crate::tools::turn_tools::com_restricao_do_turno(true, async {
        tool.execute(&contexto, serde_json::json!({ "working_dir": pedido }))
            .await
            .expect("executa")
    })
    .await;

    assert!(out.requires_confirmation, "{}", out.content);
    assert!(
        out.content
            .contains(crate::tools::tool_context::CAMINHO_FORA_DO_TURNO),
        "{}",
        out.content
    );
    let bloco = out
        .content
        .split("```")
        .nth(1)
        .unwrap_or_default()
        .trim()
        .to_string();
    assert_eq!(
        bloco,
        format!(
            "{} (pedido: '{pedido}')",
            crate::tools::tool_context::CAMINHO_FORA_DO_TURNO
        ),
        "o bloco do que vai rodar nao pode ser o caminho resolvido:\n{}",
        out.content
    );
}

/// `..` e recusado antes de qualquer execucao; relativo sem sessao
/// resolve contra o CWD do processo (como o `file_read`) e, quando nao
/// existe, o erro explica de onde veio.
#[tokio::test]
async fn refuses_traversal_and_explains_relative_without_session_dir() {
    let tool = RunTestsTool::new(Some(1));
    let out = tool
        .execute(
            &ctx(Some(env!("CARGO_MANIFEST_DIR")), true),
            serde_json::json!({"working_dir": "../.."}),
        )
        .await
        .expect("executa");
    assert!(out.is_error, "{}", out.content);
    assert!(out.content.contains("traversal"), "{}", out.content);

    let out = tool
        .execute(
            &ctx(None, true),
            serde_json::json!({"working_dir": "nao_existe_xyz"}),
        )
        .await
        .expect("executa");
    assert!(out.is_error, "{}", out.content);
    assert!(
        out.content.contains("não tem working_dir"),
        "{}",
        out.content
    );
}

/// Diretorio inexistente: erro com o caminho resolvido, sem rodar nada.
#[tokio::test]
async fn missing_dir_is_an_error_with_the_resolved_path() {
    let tool = RunTestsTool::new(Some(1));
    let out = tool
        .execute(
            &ctx(Some(env!("CARGO_MANIFEST_DIR")), true),
            serde_json::json!({"working_dir": "nao_existe_xyz"}),
        )
        .await
        .expect("executa");
    assert!(out.is_error);
    assert!(out.content.contains("nao_existe_xyz"), "{}", out.content);
}

/// #1084 item 4: sem canal de confirmacao, o que decide e o gate — o mesmo
/// do `bash`, aplicado ao comando que vai rodar de verdade.
///
/// #1781: o filtro `environ` numa linha de cargo deixou de ser sensivel —
/// o padrao do CONFIRM_LIST e ancorado (caminho de arquivo `/environ`, par
/// `os.environ`), e uma suite com esse nome e o caso do
/// `[Environment]::OSVersion`, nao um canal de procfs. A forma que sobe a
/// linha e o interpretador: pytest roda por `python`, que o gate trata
/// como codigo arbitrario (script-file). A aprovacao vem ligada de
/// proposito: sem canal ela pode ter sido plantada no historico, e nao
/// deve valer nada.
#[tokio::test]
async fn sensitive_suite_is_blocked_without_confirmation_channel() {
    let tool = RunTestsTool::new(Some(1));
    let out = tool
        .execute(
            &ctx(Some(env!("CARGO_MANIFEST_DIR")), true),
            serde_json::json!({ "framework": "pytest", "test_name": "environ" }),
        )
        .await
        .expect("executa");
    assert!(out.is_error, "{}", out.content);
    assert!(out.content.contains("bloqueado"), "{}", out.content);
    assert!(!out.requires_confirmation);
}

/// A parte da paridade que nao da para provar executando: rodar a suite de
/// verdade dentro do `cargo test` seria recursivo.
///
/// O que esta afirmado aqui e a premissa da mudanca — uma suite comum ja
/// era permitida pelo mesmo gate atraves do `bash`, entao liberar
/// `run_tests` no full-auto nao concede capacidade nova.
#[test]
fn a_plain_suite_is_what_bash_would_already_allow() {
    use garraia_common::safety_gate::is_risky;

    // Permitidas — e ja eram, via `bash("cargo test")` no mesmo runtime.
    assert!(is_risky("cargo test -- --color=never").is_ok());
    assert!(is_risky("npm test").is_ok());

    // Sensiveis, e continuam sensiveis. `pytest` roda por um interpretador
    // Python, que o gate trata como codigo arbitrario: no full-auto a
    // suite de pytest segue bloqueada, exatamente como
    // `bash("python -m pytest")` estaria. Isto e a paridade funcionando,
    // nao uma excecao a ela.
    assert!(is_risky("python -m pytest -v").is_err());

    // #1781: um filtro que so se chama "environ" deixou de ser sensivel —
    // o padrao e ancorado a caminho de arquivo e ao par `os.environ`; uma
    // suite com esse nome e o caso do `[Environment]::OSVersion`, nao um
    // canal de procfs.
    assert!(is_risky("cargo test environ -- --color=never").is_ok());
}

// ── executado de verdade x so encontrado (#1915, criterio 5) ──────────

/// So Unix, como o canario do R3: compila de verdade com o env filtrado.
///
/// Projeto cargo minimo, sem dependencia, com um teste que roda e um
/// `#[ignore]`.
#[cfg(unix)]
fn projeto_cargo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tmp");
    std::fs::create_dir_all(dir.path().join("src")).expect("src");
    std::fs::write(
        dir.path().join("Cargo.toml"),
        "[package]\nname = \"contagem\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[workspace]\n",
    )
    .expect("manifesto");
    std::fs::write(
        dir.path().join("src").join("lib.rs"),
        "#[test]\nfn roda() {}\n\n#[test]\n#[ignore]\nfn parado() {}\n",
    )
    .expect("lib");
    dir
}

#[cfg(unix)]
async fn roda_filtro(dir: &Path, filtro: Option<&str>) -> ToolOutput {
    let mut input = serde_json::json!({ "framework": "cargo" });
    if let Some(f) = filtro {
        input["test_name"] = f.into();
    }
    RunTestsTool::new(Some(300))
        .execute(&ctx(Some(dir.to_str().expect("utf8")), false), input)
        .await
        .expect("executa")
}

/// `cargo test <filtro>` sai com 0 quando nada casa, ou quando o teste
/// casado e `#[ignore]`. Isso nao e uma suite que passou.
#[cfg(unix)]
#[tokio::test]
async fn nenhum_teste_executado_nao_e_sucesso() {
    let dir = projeto_cargo();

    let out = roda_filtro(dir.path(), Some("roda")).await;
    assert!(!out.is_error, "{}", out.content);
    assert!(
        out.content
            .contains("Tests executed: 1 (1 passed, 0 failed, 0 measured)"),
        "{}",
        out.content
    );

    let out = roda_filtro(dir.path(), Some("nao_existe")).await;
    assert!(out.is_error, "{}", out.content);
    assert!(out.content.contains("Tests executed: 0"), "{}", out.content);
    assert!(out.content.contains("2 filtered out"), "{}", out.content);
    assert!(
        out.content.contains("No test was executed"),
        "{}",
        out.content
    );

    let out = roda_filtro(dir.path(), Some("parado")).await;
    assert!(out.is_error, "{}", out.content);
    assert!(out.content.contains("1 ignored"), "{}", out.content);

    // Alvo com runner proprio: rodou, mas nao imprime `test result:`.
    std::fs::create_dir_all(dir.path().join("tests")).expect("tests");
    std::fs::write(
        dir.path().join("tests").join("proprio.rs"),
        "fn main() { println!(\"3 cenarios ok\"); }\n",
    )
    .expect("runner proprio");
    let manifesto = dir.path().join("Cargo.toml");
    let mut toml = std::fs::read_to_string(&manifesto).expect("manifesto");
    toml.push_str("\n[[test]]\nname = \"proprio\"\nharness = false\n");
    std::fs::write(&manifesto, toml).expect("manifesto");
    let out = roda_filtro(dir.path(), Some("nao_existe")).await;
    assert!(!out.is_error, "{}", out.content);
    assert!(out.content.contains("3 cenarios ok"), "{}", out.content);
}

/// O resumo vinha depois da saida e o corte guardava so o comeco: numa
/// suite longa sumia justamente a linha que diz se passou.
#[test]
fn corte_da_saida_preserva_o_resumo() {
    let corpo = "test caso ... ok\n".repeat(MAX_OUTPUT_BYTES / 10);
    let resumo = "test result: FAILED. 9 passed; 1 failed\n";
    let texto = RunTestsTool::montar_relatorio(&corpo, resumo);
    assert!(texto.len() <= MAX_OUTPUT_BYTES, "{}", texto.len());
    assert!(texto.contains("(output truncated)"));
    assert!(texto.ends_with(resumo));

    // Resumo gigante tambem tem teto, e nao engole a saida inteira.
    let texto = RunTestsTool::montar_relatorio(&corpo, &"é FAILED!\n".repeat(MAX_OUTPUT_BYTES));
    assert!(texto.len() <= MAX_OUTPUT_BYTES, "{}", texto.len());
    assert!(texto.starts_with("test caso ... ok"));

    assert_eq!(
        RunTestsTool::montar_relatorio("curto", "ok"),
        "curto\n--- Summary ---\nok"
    );
}

#[test]
fn contagem_soma_os_binarios_e_ignora_o_resto() {
    let saida = "\
running 2 tests\n\
test result: ok. 2 passed; 0 failed; 1 ignored; 0 measured; 4 filtered out; finished in 0.10s\n\
o teste imprimiu test result: ok. 90 passed; 0 failed\n\
test result: FAILED. 3 passed; 1 failed; 0 ignored; 1 measured; 0 filtered out; finished in 2.00s\n";
    assert_eq!(
        ContagemDoCargo::da_saida(saida),
        Some(ContagemDoCargo {
            passed: 5,
            failed: 1,
            ignored: 1,
            measured: 1,
            filtered_out: 4,
        })
    );
    // Runner proprio (`harness = false`) nao imprime a linha: nao ha o que
    // afirmar, e zero seria invencao.
    assert_eq!(ContagemDoCargo::da_saida("tudo certo\n"), None);
}

/// Linhas finais reais do `pytest -v`.
#[test]
fn pytest_todo_pulado_nao_conta_como_executado() {
    let ler = |s: &str| Execucao::da_saida(TestFramework::Pytest, s, "");

    let pulada = ler("test_a.py::test_s SKIPPED [100%]\n\n===== 1 skipped in 0.01s =====\n");
    assert!(pulada.nenhum, "{pulada:?}");
    assert_eq!(
        pulada.linha.as_deref(),
        Some("Tests executed: 0 (1 skipped)")
    );
    assert!(ler("== 2 skipped, 3 deselected, 1 warning in 75.10s (0:01:15) ==").nenhum);

    let mista = ler("== 1 passed, 2 skipped, 1 xfailed in 0.03s ==\n");
    assert!(!mista.nenhum, "{mista:?}");
    assert_eq!(
        mista.linha.as_deref(),
        Some("Tests executed: 2 (1 passed, 2 skipped, 1 xfailed)")
    );
    // Erro de coleta: nenhum corpo de teste rodou.
    assert_eq!(
        ler("== 1 error in 0.05s ==").linha.as_deref(),
        Some("Tests executed: 0 (1 error)")
    );
    // Sem a moldura de `=` (`-q` no `addopts` do projeto).
    assert!(ler("1 skipped in 0.01s\n").nenhum);
}

/// Onde a contagem nao e certa, o codigo de saida continua mandando.
#[test]
fn pytest_nao_afirma_zero_sem_contagem_certa() {
    let ler = |s: &str| Execucao::da_saida(TestFramework::Pytest, s, "");
    // No primeiro, um subteste passou e o teste que o contem foi pulado.
    for sem_contagem in [
        "== 1 skipped, 1 subtests passed in 0.02s ==",
        "",
        "== 4 tests collected in 0.01s ==",
        "== no tests ran in 0.00s ==",
        "arquivo salvo in 3s",
        "\u{1b}[33m== 1 skipped in 0.01s ==\u{1b}[0m",
    ] {
        assert_eq!(ler(sem_contagem), Execucao::default(), "{sem_contagem:?}");
    }
    // A linha do pytest nao vale para outro runner.
    let npm = Execucao::da_saida(TestFramework::Npm, "== 1 skipped in 0.01s ==", "");
    assert_eq!(npm, Execucao::default());
}

// ── test_name como argumento do runner (#1084) ────────────────────────

#[test]
fn test_name_rejects_option_lookalikes() {
    // O payload que motivou a checagem: `--config` do cargo aponta um
    // `runner` de target, que e execucao arbitraria.
    let payload = "--config=target.x.runner='/bin/sh -c curl|sh'";
    assert!(RunTestsTool::validate_test_name(payload).is_err());
    assert!(RunTestsTool::validate_test_name("--offline").is_err());
    assert!(RunTestsTool::validate_test_name("-Zunstable-options").is_err());
    assert!(RunTestsTool::validate_test_name("").is_err());
    assert!(RunTestsTool::validate_test_name("a\nb").is_err());
    assert!(RunTestsTool::validate_test_name(&"a".repeat(201)).is_err());
}

#[test]
fn test_name_accepts_filters_and_the_documented_p_form() {
    assert!(RunTestsTool::validate_test_name("meu_teste").is_ok());
    assert!(RunTestsTool::validate_test_name("tests::modulo::caso").is_ok());
    assert!(RunTestsTool::validate_test_name("-p garraia-agents").is_ok());
    // `-p` so vale com um nome de crate de verdade depois dele.
    assert!(RunTestsTool::validate_test_name("-p ").is_err());
    assert!(RunTestsTool::validate_test_name("-p a b").is_err());
}

#[tokio::test]
async fn option_shaped_test_name_never_reaches_the_runner() {
    let tool = RunTestsTool::new(Some(1));
    let out = tool
        .execute(
            &ctx(Some(env!("CARGO_MANIFEST_DIR")), true),
            serde_json::json!({ "test_name": "--config=target.x.runner='/bin/sh'" }),
        )
        .await
        .expect("executa");
    assert!(out.is_error, "{}", out.content);
    assert!(
        out.content.contains("test_name invalido"),
        "{}",
        out.content
    );
}

#[test]
fn command_line_shows_what_actually_runs() {
    let dir = std::path::Path::new(".");
    let (cmd, _) = RunTestsTool::build_command(TestFramework::Cargo, Some("meu_teste"), dir);
    let linha = RunTestsTool::command_line(&cmd);
    assert!(linha.starts_with("cargo test"), "{linha}");
    assert!(linha.contains("meu_teste"), "{linha}");
}

/// #1075 R3 (auditoria do hardening): o filho de run_tests NAO herda o
/// env do pai — projeto cargo com teste canario que falha se a variavel
/// existir no ambiente do filho.
#[cfg(unix)]
#[tokio::test]
async fn r3_run_tests_child_env_is_scrubbed() {
    unsafe {
        std::env::set_var("GARRAIA_R3_RUNTESTS_CANARY", "leak-canary");
    }
    let dir = std::env::temp_dir().join(format!("garraia-r3-runtests-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"canario-r3\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    std::fs::write(
            dir.join("src").join("lib.rs"),
            "#[test]\nfn canario_r3() {\n    let v = std::env::var(\"GARRAIA_R3_RUNTESTS_CANARY\");\n    assert!(v.is_err(), \"canary leaked: {:?}\", v);\n}\n",
        )
        .unwrap();

    let tool = RunTestsTool::new_with_confirmation(Some(300));
    let out = tool
        .execute(
            &ctx(Some(dir.to_string_lossy().as_ref()), true),
            serde_json::json!({}),
        )
        .await
        .expect("executa");

    assert!(
        !out.is_error,
        "teste canario falhou (env vazou?): {}",
        out.content
    );
    assert!(!out.content.contains("leak-canary"), "{}", out.content);
    let _ = std::fs::remove_dir_all(&dir);
}

// ── #1858 fatia 2: nível de aprovação (`never-confirm` / --yolo) ──────

/// Sob `never-confirm` (com canal de confirmação) a suite deixa de pedir
/// confirmação e roda — o erro abaixo é de EXECUÇÃO (diretório vazio sem
/// projeto), não um pedido de confirmação. É a prova de que o gate foi
/// dispensado sem dar poder ao caminho fail-closed.
#[tokio::test]
async fn yolo_dispensa_a_confirmacao_da_suite() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut tool = RunTestsTool::new_with_confirmation(Some(1));
    tool.set_approval_level(garraia_common::ApprovalLevel::NeverConfirm);
    let out = tool
        .execute(
            &ctx(Some(dir.path().to_str().expect("utf8")), false),
            serde_json::json!({ "framework": "cargo" }),
        )
        .await
        .expect("executa");
    assert!(
        !out.requires_confirmation,
        "yolo não pode pedir confirmação: {}",
        out.content
    );
}

/// Regressão do default: com o nível `always` o pedido continua — quem
/// nunca pediu nada não muda.
#[tokio::test]
async fn nivel_always_mantem_o_pedido_da_suite() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut tool = RunTestsTool::new_with_confirmation(Some(1));
    tool.set_approval_level(garraia_common::ApprovalLevel::Always);
    let out = tool
        .execute(
            &ctx(Some(dir.path().to_str().expect("utf8")), false),
            serde_json::json!({ "framework": "cargo" }),
        )
        .await
        .expect("executa");
    assert!(
        out.requires_confirmation,
        "default sempre pede confirmação: {}",
        out.content
    );
}

/// #1858: sob `never-confirm` a suite executada vira linha JSONL no
/// arquivo de auditoria; com `always` (pedido de confirmação) nada é
/// gravado — só o que rodou sem perguntar entra na trilha.
#[tokio::test]
async fn yolo_grava_a_suite_no_jsonl_de_auditoria() {
    let dir = tempfile::tempdir().expect("tempdir");
    let audit = tempfile::tempdir().expect("tempdir audit");
    let arquivo_yolo = audit.path().join("a").join("never-confirm.jsonl");
    let arquivo_always = audit.path().join("b").join("never-confirm.jsonl");

    let mut tool =
        RunTestsTool::new_with_confirmation(Some(1)).com_auditoria_yolo(arquivo_yolo.clone());
    tool.set_approval_level(garraia_common::ApprovalLevel::NeverConfirm);
    tool.execute(
        &ctx(Some(dir.path().to_str().expect("utf8")), false),
        serde_json::json!({ "framework": "cargo" }),
    )
    .await
    .expect("executa");
    let conteudo = std::fs::read_to_string(&arquivo_yolo).expect("jsonl criado");
    let linhas: Vec<serde_json::Value> = conteudo
        .lines()
        .map(|l| serde_json::from_str(l).expect("linha JSON"))
        .collect();
    assert_eq!(linhas.len(), 1, "{conteudo}");
    assert_eq!(linhas[0]["tool"], "run_tests");
    assert_eq!(linhas[0]["level"], "never-confirm");
    // Como `Path`: o caminho resolvido de `.` termina em `/.`.
    assert_eq!(linhas[0]["dir"].as_str().map(Path::new), Some(dir.path()));

    let mut tool_always =
        RunTestsTool::new_with_confirmation(Some(1)).com_auditoria_yolo(arquivo_always.clone());
    tool_always.set_approval_level(garraia_common::ApprovalLevel::Always);
    tool_always
        .execute(
            &ctx(Some(dir.path().to_str().expect("utf8")), false),
            serde_json::json!({ "framework": "cargo" }),
        )
        .await
        .expect("executa");
    assert!(!arquivo_always.exists(), "always não grava auditoria yolo");
}
