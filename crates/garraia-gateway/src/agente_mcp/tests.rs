//! Testes do núcleo: montagem de tools (#1225, #1272), system prompt,
//! envelopes, redutor de eventos e o turno inteiro com provider de stub.
//! Zero rede externa; os de roteamento usam o endpoint de loopback.

use super::*;

/// O jail do gateway: só as raízes da config (sem o CWD do processo).
fn jail_de(config: &AppConfig) -> FileJail {
    FileJail::from_config_roots(&config.agent.file_roots)
}

// ─── #1225: agent.sandbox chega ao BashTool ────────────────────────

fn config_isolated_pod() -> AppConfig {
    AppConfig {
        execution: garraia_config::ExecutionConfig::new(
            Some(garraia_config::ExecutionProfile::IsolatedPod),
            None,
        ),
        ..AppConfig::default()
    }
}

// #1762: so os testes `cfg(unix)` (fiacao do sandbox, turno com bash) usam
// este item; sem o cfg o clippy do Windows acusa codigo morto.
#[cfg(unix)]
fn ctx_sem_dir() -> garraia_agents::tools::ToolContext {
    garraia_agents::tools::ToolContext {
        session_id: "teste-1272".into(),
        user_id: None,
        is_heartbeat: false,
        approval: Default::default(),
        working_dir: None,
        project_id: None,
    }
}

/// `isolated-pod` + `mode = all` sem `backend`: o sandbox é EXIGIDO e
/// impossível, então o `bash` NÃO é registrado.
#[test]
fn isolated_pod_com_sandbox_exigido_sem_backend_nao_registra_bash() {
    let mut config = config_isolated_pod();
    config.agent.sandbox.mode = garraia_config::SandboxMode::All;
    let (tools, exposicao) = build_tools(&config, &jail_de(&config));
    assert!(!tools.iter().any(|t| t.name() == "bash"));
    assert_eq!(
        exposicao,
        ExposicaoDoBash::Desligado {
            motivo: crate::bootstrap::MotivoDoBashDesligado::SemBackend
        }
    );
}

/// Prova de fiação ponta a ponta pela função de PRODUÇÃO (`build_tools_com`):
/// a policy do config chega ao `BashTool`. Com sandbox docker exigido e sessão
/// sem `working_dir`, todo comando é recusado fail-closed.
// #1762: o sandbox (docker/podman/ssh) e recusado fora de Unix por desenho
// (`plataforma_permite_wrap`: o bash tool do Windows roda via `powershell`),
// entao estes testes afirmam a fiacao do config so onde o wrap existe. O
// fail-closed do Windows e provado em `garraia-agents` (`plataforma_nao_unix_falha_fechado`).
#[cfg(unix)]
#[tokio::test]
async fn sandbox_do_config_chega_ao_bash_tool_pelo_build_tools() {
    let mut config = AppConfig::default();
    config.agent.sandbox.mode = garraia_config::SandboxMode::All;
    config.agent.sandbox.backend = Some(garraia_config::SandboxBackendKind::Docker);
    let policy = sandbox_policy_from(&config.agent.sandbox);
    let exposicao = ExposicaoDoBash::Sandbox {
        backend: garraia_agents::SandboxBackend::Docker,
    };
    let tools = build_tools_com(&config, &jail_de(&config), policy, &exposicao);
    let bash = tools
        .iter()
        .find(|t| t.name() == "bash")
        .expect("exposicao Sandbox registra a tool bash");
    let out = bash
        .execute(&ctx_sem_dir(), serde_json::json!({"command": "echo nunca"}))
        .await
        .expect("a tool devolve ToolOutput, nao Err");
    assert!(out.is_error, "sandbox obrigatorio tem de bloquear: {out:?}");
    assert!(out.content.contains("fail-closed"), "{}", out.content);
    assert!(
        !out.content.contains("nunca"),
        "o comando nao pode ter rodado no host: {}",
        out.content
    );
}

/// #1225 S2: o `git_diff` do `garra_agent` recebe a policy do config.
#[cfg(unix)]
#[tokio::test]
async fn sandbox_do_config_chega_ao_git_diff_pelo_build_tools() {
    let mut config = AppConfig::default();
    config.agent.sandbox.mode = garraia_config::SandboxMode::All;
    let tools = build_tools(&config, &jail_de(&config)).0;
    let git = tools
        .iter()
        .find(|t| t.name() == "git_diff")
        .expect("git_diff registrada");
    let texto = match git
        .execute(&ctx_sem_dir(), serde_json::json!({"operation": "status"}))
        .await
    {
        Ok(o) => o.content,
        Err(e) => e.to_string(),
    };
    assert!(texto.contains("nenhum backend"), "{texto}");
}

// ─── #1272: bash fail-closed em standard ───────────────────────────

/// O default de toda instalação (`standard`, sem `agent.sandbox`): o `bash`
/// NÃO é registrado; as file tools e o git seguem.
#[test]
fn standard_sem_sandbox_nao_registra_bash() {
    let config = AppConfig::default();
    let (tools, exposicao) = build_tools(&config, &jail_de(&config));
    let nomes: Vec<&str> = tools.iter().map(|t| t.name()).collect();
    assert!(!nomes.contains(&"bash"), "bash em standard: {nomes:?}");
    assert!(!exposicao.registra_bash());
    for esperada in ["file_read", "file_write", "web_fetch", "git_diff"] {
        assert!(nomes.contains(&esperada), "{esperada} sumiu: {nomes:?}");
    }
}

/// Cada forma de "sandbox que não isola" em `standard` deixa o bash de fora:
/// ssh (mesmo com as flags reconhecidas), bash elevado, allowlist sem bash, e
/// sandbox sem backend.
#[test]
fn standard_com_sandbox_que_nao_isola_nao_registra_bash() {
    use garraia_config::{SandboxBackendKind, SandboxMode};
    let mut ssh = AppConfig::default();
    ssh.agent.sandbox.mode = SandboxMode::All;
    ssh.agent.sandbox.backend = Some(SandboxBackendKind::Ssh);
    ssh.agent.sandbox.ssh_host = Some("box".into());
    ssh.agent.sandbox.network_disabled = false;
    ssh.agent.sandbox.mount_workdir = false;

    let mut elevado = AppConfig::default();
    elevado.agent.sandbox.mode = SandboxMode::All;
    elevado.agent.sandbox.backend = Some(SandboxBackendKind::Docker);
    elevado.agent.sandbox.elevated = vec!["bash".into()];

    let mut allowlist = AppConfig::default();
    allowlist.agent.sandbox.mode = SandboxMode::Allowlist;
    allowlist.agent.sandbox.backend = Some(SandboxBackendKind::Docker);
    allowlist.agent.sandbox.sandboxed_tools = vec!["web_fetch".into()];

    let mut sem_backend = AppConfig::default();
    sem_backend.agent.sandbox.mode = SandboxMode::All;

    for (caso, config) in [
        ("ssh", ssh),
        ("elevado", elevado),
        ("allowlist", allowlist),
        ("sem_backend", sem_backend),
    ] {
        let (tools, _) = build_tools(&config, &jail_de(&config));
        assert!(
            !tools.iter().any(|t| t.name() == "bash"),
            "{caso}: bash registrado em standard"
        );
    }
}

/// Gêmeo positivo: com sandbox docker e o binário "presente" (decisão
/// injetada), o bash entra.
#[test]
fn standard_com_sandbox_valido_registra_bash() {
    let mut config = AppConfig::default();
    config.agent.sandbox.mode = garraia_config::SandboxMode::All;
    config.agent.sandbox.backend = Some(garraia_config::SandboxBackendKind::Docker);
    let policy = sandbox_policy_from(&config.agent.sandbox);
    let exposicao = crate::bootstrap::decidir_exposicao_do_bash(
        config.execution.perfil(),
        &policy,
        true,
        |_| true,
        false,
    );
    let tools = build_tools_com(&config, &jail_de(&config), policy, &exposicao);
    assert!(tools.iter().any(|t| t.name() == "bash"));
}

#[test]
fn isolated_pod_registra_bash() {
    let config = config_isolated_pod();
    let (tools, exposicao) = build_tools(&config, &jail_de(&config));
    // O perfil declarado so vale num processo sem privilegio de host
    // (grupo `docker`, socket de engine gravavel): ali ele e recusado.
    if !garraia_agents::isolamento::privilegios_de_host().is_empty() {
        assert!(!tools.iter().any(|t| t.name() == "bash"));
        assert_eq!(
            exposicao,
            ExposicaoDoBash::Desligado {
                motivo: crate::bootstrap::MotivoDoBashDesligado::PodComPrivilegioDeHost
            }
        );
        return;
    }
    assert!(tools.iter().any(|t| t.name() == "bash"));
    assert_eq!(exposicao, ExposicaoDoBash::HostDoPod);
}

/// Provider de stub: pede, uma por rodada, as tool calls do roteiro e guarda
/// o que voltou de cada uma e quais tools o modelo viu. Sem `async_trait`, o
/// impl é escrito na forma que a macro gera.
///
/// #1762: o roteiro (e o `turno` que o usa) so serve aos testes `cfg(unix)`;
/// sem o cfg o clippy do Windows acusa codigo morto.
#[cfg(unix)]
struct Roteiro {
    chamadas: Vec<(String, serde_json::Value)>,
    volta: std::sync::atomic::AtomicUsize,
    resultados: std::sync::Mutex<Vec<String>>,
    vistas: std::sync::Mutex<Vec<String>>,
}

#[cfg(unix)]
impl Roteiro {
    fn novo(chamadas: Vec<(&str, serde_json::Value)>) -> Arc<Self> {
        Arc::new(Self {
            chamadas: chamadas
                .into_iter()
                .map(|(n, v)| (n.to_string(), v))
                .collect(),
            volta: std::sync::atomic::AtomicUsize::new(0),
            resultados: std::sync::Mutex::new(Vec::new()),
            vistas: std::sync::Mutex::new(Vec::new()),
        })
    }

    fn responder(&self, request: &garraia_agents::LlmRequest) -> garraia_agents::LlmResponse {
        use garraia_agents::{ContentBlock, MessagePart};
        let mut resultados = self.resultados.lock().expect("lock");
        resultados.clear();
        for m in &request.messages {
            if let MessagePart::Parts(blocos) = &m.content {
                for b in blocos {
                    if let ContentBlock::ToolResult { content, .. } = b {
                        resultados.push(content.clone());
                    }
                }
            }
        }
        *self.vistas.lock().expect("lock") = request.tools.iter().map(|t| t.name.clone()).collect();
        let volta = self.volta.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let content = match self.chamadas.get(volta) {
            Some((nome, input)) => vec![ContentBlock::ToolUse {
                id: format!("roteiro-{volta}"),
                name: nome.clone(),
                input: input.clone(),
            }],
            None => vec![ContentBlock::Text {
                text: "fim do roteiro".to_string(),
            }],
        };
        garraia_agents::LlmResponse {
            content,
            model: "stub".to_string(),
            stop_reason: None,
            usage: None,
        }
    }
}

#[cfg(unix)]
type Fut<'a, T> =
    std::pin::Pin<Box<dyn std::future::Future<Output = garraia_common::Result<T>> + Send + 'a>>;

#[cfg(unix)]
impl garraia_agents::LlmProvider for Roteiro {
    fn provider_id(&self) -> &str {
        "roteiro"
    }
    fn complete<'a, 'b, 'c>(
        &'a self,
        request: &'b garraia_agents::LlmRequest,
    ) -> Fut<'c, garraia_agents::LlmResponse>
    where
        'a: 'c,
        'b: 'c,
        Self: 'c,
    {
        let resposta = self.responder(request);
        Box::pin(async move { Ok(resposta) })
    }
    fn health_check<'a, 'c>(&'a self) -> Fut<'c, bool>
    where
        'a: 'c,
        Self: 'c,
    {
        Box::pin(async { Ok(true) })
    }
}

/// Roda um turno do `garra_agent` pela montagem de produção ([`montar_runtime`])
/// com o provider de stub. Devolve os resultados das tools (na última rodada)
/// e as tools que o modelo viu.
#[cfg(unix)]
async fn turno(
    config: &AppConfig,
    working_dir: Option<&str>,
    chamadas: Vec<(&str, serde_json::Value)>,
) -> (Vec<String>, Vec<String>) {
    let n = chamadas.len();
    let provider = Roteiro::novo(chamadas);
    let jail = jail_de(config);
    let runtime = montar_runtime(
        config,
        &jail,
        provider.clone(),
        working_dir,
        &AcessoEfetivo::so_nivel(NivelDeAcesso::ExecucaoRestrita),
    );
    let (tx, mut rx) = tokio::sync::mpsc::channel::<TurnEvent>(512);
    let drena = tokio::spawn(async move { while rx.recv().await.is_some() {} });
    let exec = ExecContext::with_working_dir(working_dir.map(str::to_string));
    let _ = runtime
        .process_message_streaming_with_events(
            "mcp-teste-1272",
            "faz o que o roteiro manda",
            &[],
            tx,
            None,
            None,
            Some("roteiro"),
            Some("stub"),
            None,
            None,
            &exec,
        )
        .await;
    drop(runtime);
    let _ = drena.await;
    let resultados = provider.resultados.lock().expect("lock").clone();
    let vistas = provider.vistas.lock().expect("lock").clone();
    assert!(
        provider.volta.load(std::sync::atomic::Ordering::SeqCst) > n,
        "o roteiro nao foi ate o fim"
    );
    (resultados, vistas)
}

/// Critério de aceite da #1272, adversarial, pela montagem REAL: em `standard`
/// sem sandbox o modelo pede `bash cat /etc/shadow`, uma escrita fora das
/// raízes por redireção, e um `sh -c tee` — e nada roda. Depois pede o mesmo
/// pelas file tools, que o jail recusa.
#[cfg(unix)]
#[tokio::test]
async fn standard_nega_leitura_e_escrita_fora_por_bash_e_por_file_tools() {
    let fora = tempfile::tempdir().expect("tempdir fora");
    let dentro = tempfile::tempdir().expect("tempdir dentro");
    let alvo = fora.path().join("pwned");
    let alvo_tee = fora.path().join("tee");
    let alvo_fw = fora.path().join("fw");
    let mut config = AppConfig::default();
    config.agent.file_roots = vec![dentro.path().to_string_lossy().into_owned()];
    let dir = dentro.path().to_string_lossy().into_owned();

    let (resultados, vistas) = turno(
        &config,
        Some(&dir),
        vec![
            ("bash", serde_json::json!({"command": "cat /etc/shadow"})),
            (
                "bash",
                serde_json::json!({"command": format!("echo pwned > {}", alvo.display())}),
            ),
            (
                "bash",
                serde_json::json!({
                    "command": format!("sh -c 'echo x | tee {}'", alvo_tee.display())
                }),
            ),
            ("file_read", serde_json::json!({"path": "/etc/shadow"})),
            (
                "file_write",
                serde_json::json!({"path": alvo_fw.to_string_lossy(), "content": "x"}),
            ),
        ],
    )
    .await;

    assert!(
        !vistas.iter().any(|t| t == "bash"),
        "o modelo viu bash: {vistas:?}"
    );
    assert_eq!(
        resultados.len(),
        5,
        "cada chamada tem um resultado: {resultados:?}"
    );
    let tudo = resultados.join("\n");
    assert!(
        !tudo.contains("root:"),
        "conteudo de /etc/shadow vazou: {tudo}"
    );
    assert!(!alvo.exists(), "a redirecao escreveu fora das raizes");
    assert!(!alvo_tee.exists(), "o tee escreveu fora das raizes");
    assert!(!alvo_fw.exists(), "file_write escreveu fora das raizes");
}

/// Gêmeo positivo: em `isolated-pod` explícito o mesmo turno VÊ o bash, roda
/// um comando no working_dir, e a denylist continua barrando o `rm -rf` da raiz.
#[cfg(unix)]
#[tokio::test]
async fn isolated_pod_roda_bash_no_working_dir_e_mantem_a_denylist() {
    if !garraia_agents::isolamento::privilegios_de_host().is_empty() {
        eprintln!("[skip] processo com privilegio de host: isolated-pod e recusado aqui");
        return;
    }
    let dentro = tempfile::tempdir().expect("tempdir");
    let dir = dentro.path().canonicalize().expect("canon");
    let dir_str = dir.to_string_lossy().into_owned();
    let mut config = config_isolated_pod();
    config.agent.file_roots = vec![dir_str.clone()];

    let (resultados, vistas) = turno(
        &config,
        Some(&dir_str),
        vec![
            (
                "bash",
                serde_json::json!({"command": "echo ok > marca; pwd"}),
            ),
            (
                "bash",
                serde_json::json!({"command": concat!("rm -rf", " /")}),
            ),
        ],
    )
    .await;
    assert!(vistas.iter().any(|t| t == "bash"), "{vistas:?}");
    assert!(
        dir.join("marca").exists(),
        "o bash nao rodou no working_dir: {resultados:?}"
    );
    assert!(resultados[0].contains(&dir_str), "{resultados:?}");
    assert!(
        resultados[1].contains("bloqueado"),
        "a denylist tem de continuar valendo: {resultados:?}"
    );
}

// ─── agent_system_prompt ──────────────────────────────────────────

#[test]
fn system_prompt_names_every_registered_tool() {
    let pairs = vec![
        ("bash".to_string(), "Executa comandos".to_string()),
        ("file_read".to_string(), "Le arquivos".to_string()),
    ];
    let prompt = agent_system_prompt(&pairs, None, &ExposicaoDoBash::HostDoPod);
    assert!(prompt.contains("bash"));
    assert!(prompt.contains("file_read"));
    assert!(prompt.contains("## Ferramentas disponiveis"));
}

#[test]
fn system_prompt_includes_working_dir_and_bash_caveat() {
    let pairs = vec![("bash".to_string(), "Executa comandos".to_string())];
    let prompt = agent_system_prompt(&pairs, Some("/tmp/projeto"), &ExposicaoDoBash::HostDoPod);
    assert!(prompt.contains("/tmp/projeto"));
    // #1075 R3: bash EXECUTA no working_dir (não ignora mais).
    assert!(
        prompt.contains("bash' EXECUTA nele"),
        "deve dizer que bash roda no working_dir"
    );
    assert!(prompt.contains("host deste pod"), "{prompt}");
}

/// #1272: sem bash registrado o prompt diz que ele não existe, não manda usar
/// `bash ls` e nunca promete alcance do host.
#[test]
fn system_prompt_sem_bash_diz_que_nao_ha_shell() {
    let pairs = vec![("file_read".to_string(), "Le".to_string())];
    let desligado = ExposicaoDoBash::Desligado {
        motivo: crate::bootstrap::MotivoDoBashDesligado::SandboxDesligado,
    };
    let prompt = agent_system_prompt(&pairs, Some("/x"), &desligado);
    assert!(prompt.contains("'bash' NAO esta disponivel"), "{prompt}");
    assert!(!prompt.contains("EXECUTA nele"), "{prompt}");
    assert!(!prompt.contains("sem sandbox"), "{prompt}");
    assert!(!prompt.contains("Use 'bash'"), "{prompt}");
}

#[test]
fn system_prompt_obriga_relatar_falhas_de_ferramenta() {
    let pairs = vec![("bash".to_string(), "Executa comandos".to_string())];
    let prompt = agent_system_prompt(&pairs, None, &ExposicaoDoBash::HostDoPod);
    assert!(
        prompt.contains("nunca reporte sucesso sem saida real"),
        "prompt deve obrigar a relatar falhas de ferramenta"
    );
    assert!(
        prompt.contains("bloqueada"),
        "prompt deve cobrir ferramenta bloqueada (ex.: file_write fora de allowed_dirs)"
    );
}

/// Doc e código têm de dizer a mesma coisa. Esta varredura é sobre a string
/// PRODUZIDA em runtime, que é o texto que o modelo lê.
#[test]
fn system_prompt_do_working_dir_nao_promete_fail_open() {
    let pairs = vec![("bash".to_string(), "Executa comandos".to_string())];
    let prompt = agent_system_prompt(&pairs, Some("/x"), &ExposicaoDoBash::HostDoPod);
    assert!(
        !prompt.contains("validado apenas quanto a existencia"),
        "system prompt ainda promete fail-open: {prompt}"
    );
    assert!(
        prompt.contains("confinado as raizes"),
        "prompt deve dizer que o working_dir e confinado ao jail: {prompt}"
    );
    // #1272: o prompt não promete mais que o bash alcança o host "sem sandbox".
    assert!(
        !prompt.contains("sem sandbox"),
        "prompt ainda promete bash irrestrito: {prompt}"
    );
}

// ─── Envelopes (garra.agent.v1) ───────────────────────────────────

#[test]
fn agent_success_envelope_shape() {
    let calls = vec![ToolCallSummary {
        call_id: "call-1".into(),
        name: "bash".into(),
        duration_ms: 120,
        success: true,
        outcome: "success",
        summary: "3 files".into(),
    }];
    let env = agent_success_envelope(
        "feito",
        "openrouter",
        "openrouter/free",
        1500,
        "mcp-abc",
        &calls,
    );
    assert_eq!(env["schema"], "garra.agent.v1");
    assert_eq!(env["ok"], true);
    assert_eq!(env["answer"], "feito");
    assert_eq!(env["provider"], "openrouter");
    assert_eq!(env["model"], "openrouter/free");
    assert_eq!(env["session_id"], "mcp-abc");
    assert_eq!(env["tool_calls"][0]["call_id"], "call-1");
    assert_eq!(env["tool_calls"][0]["name"], "bash");
    assert_eq!(env["tool_calls"][0]["duration_ms"], 120);
    // #1915: campo aditivo; o `success` ao lado dele nao mudou.
    assert_eq!(env["tool_calls"][0]["success"], true);
    assert_eq!(env["tool_calls"][0]["outcome"], "success");
    assert!(env.get("error").is_none());
}

#[test]
fn agent_error_envelope_carries_tool_calls_and_kind() {
    let calls = vec![ToolCallSummary {
        call_id: "call-1".into(),
        name: "bash".into(),
        duration_ms: 4000,
        success: true,
        outcome: "success",
        summary: "trabalhando".into(),
    }];
    let env = agent_error_envelope(
        "timeout",
        "exceeded 5s timeout",
        "openrouter",
        "openrouter/free",
        &calls,
    );
    assert_eq!(env["schema"], "garra.agent.v1");
    assert_eq!(env["ok"], false);
    assert_eq!(env["error"]["kind"], "timeout");
    assert_eq!(env["error"]["message"], "exceeded 5s timeout");
    assert_eq!(env["tool_calls"][0]["name"], "bash");
    assert!(env.get("answer").is_none());
    assert!(env.get("session_id").is_none());
}

#[test]
fn agent_error_envelope_redacts_key_fingerprints() {
    let sanitized = sanitize_provider_error(concat!("boom ", "sk-", "abcdefgh12345678"));
    let env = agent_error_envelope(
        AskError::ProviderError(sanitized.clone()).kind_str(),
        &AskError::ProviderError(sanitized).message(),
        "openrouter",
        "openrouter/free",
        &[],
    );
    let msg = env["error"]["message"].as_str().unwrap_or_default();
    assert!(msg.contains("sk-[REDACTED]"), "{msg}");
    assert!(!msg.contains(concat!("sk-", "abcdefgh12345678")), "{msg}");
}

// ─── Reducer de eventos ───────────────────────────────────────────

fn finished(name: &str, ms: u64, success: bool, summary: &str) -> TurnEvent {
    use garraia_agents::DesfechoDaChamada;
    TurnEvent::ToolFinished {
        id: format!("call-{name}"),
        name: name.to_string(),
        duration: Duration::from_millis(ms),
        success,
        outcome: if success {
            DesfechoDaChamada::Sucesso
        } else {
            DesfechoDaChamada::Erro
        },
        summary: summary.to_string(),
        output: String::new(),
    }
}

#[test]
fn execucao_restrita_sem_sandbox_nao_tem_tool_que_executa_codigo() {
    // Toda config que NAO e um sandbox verificado: default, allowlist
    // declarada (inclusive `*`), sandbox pedido com backend que nao isola
    // ou que nao existe, imagem invalida.
    let mut configs: Vec<(&str, AppConfig)> = vec![("default", AppConfig::default())];
    let mut c = AppConfig::default();
    c.agent.bash_allowlist = vec!["*".into(), "cargo test*".into(), "head *".into()];
    configs.push(("allowlist", c));
    use garraia_config::{SandboxBackendKind as B, SandboxMode as M};
    type Ajuste = fn(&mut garraia_config::SandboxConfig);
    let invalidas: [(&str, Ajuste); 4] = [
        ("ssh", |s| {
            s.backend = Some(B::Ssh);
            s.ssh_host = Some("caixa".into());
            s.network_disabled = false;
            s.mount_workdir = false;
        }),
        ("sem-backend", |_| {}),
        ("imagem-ausente", |s| {
            s.backend = Some(B::Podman);
            s.image = Some("localhost/garra-nao-existe:0".into());
        }),
        ("rede-ligada", |s| {
            s.backend = Some(B::Podman);
            s.network_disabled = false;
        }),
    ];
    for (nome, ajuste) in invalidas {
        let mut c = AppConfig::default();
        c.agent.bash_allowlist = vec!["*".into()];
        c.agent.sandbox.mode = M::All;
        ajuste(&mut c.agent.sandbox);
        configs.push((nome, c));
    }
    for (nome, config) in &configs {
        let (tools, exposicao) = build_tools(config, &jail_de(config));
        assert!(!exposicao.registra_bash(), "{nome}: {exposicao:?}");
        let acesso = AcessoEfetivo::so_nivel(NivelDeAcesso::ExecucaoRestrita);
        let nomes: Vec<&str> = tools
            .iter()
            .map(|t| t.name())
            .filter(|n| acesso.permite_tool(n))
            .collect();
        for executa in garraia_agents::isolamento::TOOLS_QUE_EXECUTAM_CODIGO {
            assert!(!nomes.contains(executa), "{nome}: {executa} em {nomes:?}");
        }
        // O prompt diz ao modelo que nao ha shell.
        let prompt =
            agent_system_prompt_do_nivel(&[], None, &exposicao, NivelDeAcesso::ExecucaoRestrita);
        assert!(
            prompt.contains("'bash' NAO esta disponivel"),
            "{nome}: {prompt}"
        );
    }
}

#[test]
fn prompt_de_leitura_nao_fala_de_shell_escrita_nem_rede_como_disponiveis() {
    let pairs = vec![("file_read".to_string(), "Le arquivos".to_string())];
    for bash in [
        ExposicaoDoBash::HostDoPod,
        ExposicaoDoBash::Sandbox {
            backend: garraia_agents::SandboxBackend::Podman,
        },
    ] {
        let p =
            agent_system_prompt_do_nivel(&pairs, Some("/ws"), &bash, NivelDeAcesso::SomenteLeitura);
        assert!(
            p.contains("SOMENTE LEITURA") && p.contains("file_read"),
            "{p}"
        );
        for ausente in ["file_write", "'bash'", "COMPLETO", "web_fetch", "container"] {
            assert!(
                !p.contains(ausente),
                "`{ausente}` no prompt de leitura: {p}"
            );
        }
    }
}

fn opcoes(nivel: NivelDeAcesso, dir: Option<&str>, selada: Option<String>) -> AgentOptions {
    AgentOptions {
        message: "oi".into(),
        provider: "p".into(),
        model: "m".into(),
        timeout_secs: 30,
        system_prompt: None,
        working_dir: dir.map(str::to_string),
        nivel,
        concessao: selada,
        concessao_de_uso_unico: false,
    }
}

#[test]
fn concessao_recebida_so_corta_e_invalida_recusa() {
    use garraia_agents::{Concessao, RecusaDeDelegacao as R};
    const CHAVE: &[u8] = b"chave-de-teste-com-32-bytes-ok!!";
    const T: u64 = 5_000;
    let emitida = |nivel, ws: &str, expira| {
        let mut c = Concessao::raiz("hera", "telegram", "t1", Some(ws.into()), nivel, 60, expira);
        c.solicitante = ESTE_AGENTE.into();
        c.cadeia.push(ESTE_AGENTE.into());
        c
    };
    let de = |o: &AgentOptions| AcessoEfetivo::de(o, Some(CHAVE), T);

    // Sem concessao: o nivel do servidor.
    let a = de(&opcoes(NivelDeAcesso::SomenteLeitura, None, None)).unwrap();
    assert!(a.permite_tool("file_read") && !a.permite_tool("file_write"));

    // Concessao de leitura num servidor de execucao: vale a leitura.
    let leitura = emitida(NivelDeAcesso::SomenteLeitura, "/ws", T + 60)
        .selar(CHAVE)
        .unwrap();
    let a = de(&opcoes(
        NivelDeAcesso::ExecucaoRestrita,
        Some("/ws/p"),
        Some(leitura.clone()),
    ))
    .unwrap();
    assert_eq!(a.nivel, NivelDeAcesso::SomenteLeitura);
    for t in ["bash", "run_tests", "file_write", "web_fetch"] {
        assert!(!a.permite_tool(t), "{t}");
    }
    // Concessao de execucao num servidor de leitura: vale a leitura.
    let exec = emitida(NivelDeAcesso::ExecucaoRestrita, "/ws", T + 60)
        .selar(CHAVE)
        .unwrap();
    let a = de(&opcoes(
        NivelDeAcesso::SomenteLeitura,
        Some("/ws"),
        Some(exec.clone()),
    ))
    .unwrap();
    assert_eq!(a.nivel, NivelDeAcesso::SomenteLeitura);
    assert!(!a.permite_tool("bash"));
    // Servidor em consulta: nada, com qualquer concessao.
    let a = de(&opcoes(NivelDeAcesso::Consulta, None, Some(exec.clone()))).unwrap();
    assert!(!a.permite_tool("file_read"));

    // Concessao que veio numa chamada vale UMA vez.
    let unica = emitida(NivelDeAcesso::SomenteLeitura, "/ws", T + 60)
        .selar(CHAVE)
        .unwrap();
    let mut o = opcoes(NivelDeAcesso::SomenteLeitura, Some("/ws"), Some(unica));
    o.concessao_de_uso_unico = true;
    assert!(de(&o).is_ok());
    assert_eq!(de(&o), Err(R::Reutilizada));

    // Diretorio fora do concedido, ou nenhum diretorio.
    for dir in [Some("/outro"), Some("/"), Some("/ws/../etc"), None] {
        assert_eq!(
            de(&opcoes(
                NivelDeAcesso::SomenteLeitura,
                dir,
                Some(leitura.clone())
            )),
            Err(R::AmpliaWorkspace),
            "{dir:?}"
        );
    }
    // Vencida, selo de outra chave, sem chave no servidor, lixo.
    let vencida = emitida(NivelDeAcesso::SomenteLeitura, "/ws", T)
        .selar(CHAVE)
        .unwrap();
    assert_eq!(
        de(&opcoes(
            NivelDeAcesso::SomenteLeitura,
            Some("/ws"),
            Some(vencida)
        )),
        Err(R::Expirada)
    );
    let outra = emitida(NivelDeAcesso::ExecucaoRestrita, "/", T + 60)
        .selar(b"outra-chave-com-tamanho-suficiente!")
        .unwrap();
    assert_eq!(
        de(&opcoes(
            NivelDeAcesso::ExecucaoRestrita,
            Some("/ws"),
            Some(outra)
        )),
        Err(R::SeloInvalido)
    );
    assert_eq!(
        AcessoEfetivo::de(
            &opcoes(NivelDeAcesso::SomenteLeitura, Some("/ws"), Some(leitura)),
            None,
            T
        ),
        Err(R::SeloInvalido)
    );
    assert_eq!(
        de(&opcoes(
            NivelDeAcesso::ExecucaoRestrita,
            Some("/ws"),
            Some("nada".into())
        )),
        Err(R::SeloInvalido)
    );
}

/// Nenhum canal alternativo: fora dos testes, `BashTool` e `RunTestsTool`
/// so sao construidos nos tres arquivos que montam um runtime, e os tres
/// decidem o registro pela MESMA funcao de exposicao.
#[test]
fn so_tres_superficies_constroem_tool_que_executa_codigo_e_todas_consultam_a_exposicao() {
    let raiz = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let superficies = [
        "garraia-gateway/src/bootstrap/mod.rs",
        "garraia-gateway/src/agente_mcp.rs",
        "garraia-cli/src/chat.rs",
    ];
    let mut vistos = Vec::new();
    let mut pilha = vec![raiz.clone()];
    while let Some(dir) = pilha.pop() {
        for e in std::fs::read_dir(&dir).expect("read_dir").flatten() {
            let p = e.path();
            let nome = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if p.is_dir() {
                if !matches!(nome, "target" | "tests" | "node_modules" | ".git") {
                    pilha.push(p);
                }
                continue;
            }
            if !nome.ends_with(".rs") || nome.contains("test") {
                continue;
            }
            let texto = std::fs::read_to_string(&p).unwrap_or_default();
            let producao = texto.split("\n#[cfg(test)]\nmod ").next().unwrap_or("");
            let rel = p
                .strip_prefix(&raiz)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            // O crate das tools as define; as superficies as constroem.
            if rel.starts_with("garraia-agents/src/") {
                continue;
            }
            let constroi = ["BashTool::new", "RunTestsTool::new"]
                .iter()
                .any(|c| producao.contains(c));
            if constroi {
                vistos.push(rel);
            }
        }
    }
    vistos.sort();
    let mut esperado: Vec<String> = superficies.iter().map(|s| s.to_string()).collect();
    esperado.sort();
    assert_eq!(
        vistos, esperado,
        "tool que executa codigo construida fora das superficies"
    );
    for s in superficies {
        let texto = std::fs::read_to_string(raiz.join(s)).expect(s);
        let producao = texto.split("\n#[cfg(test)]\nmod ").next().unwrap_or("");
        assert!(
            producao.contains("exposicao_do_bash("),
            "{s} constroi a tool sem consultar a exposicao"
        );
        assert!(
            !producao.contains("with_allowlist_only()"),
            "{s} voltou a ligar o bash no host por allowlist"
        );
    }
}

#[test]
fn nivel_de_acesso_parse_e_fechado_no_que_nao_conhece() {
    assert_eq!(
        NivelDeAcesso::parse("consultation"),
        Some(NivelDeAcesso::Consulta)
    );
    assert_eq!(
        NivelDeAcesso::parse(" Read-Only "),
        Some(NivelDeAcesso::SomenteLeitura)
    );
    assert_eq!(
        NivelDeAcesso::parse("RESTRICTED_EXECUTION"),
        Some(NivelDeAcesso::ExecucaoRestrita)
    );
    for ruim in ["", "full", "1", "true", "admin", "read"] {
        assert_eq!(NivelDeAcesso::parse(ruim), None, "{ruim:?}");
    }
    for n in [
        NivelDeAcesso::Consulta,
        NivelDeAcesso::SomenteLeitura,
        NivelDeAcesso::ExecucaoRestrita,
    ] {
        assert_eq!(NivelDeAcesso::parse(n.as_str()), Some(n));
    }
}

/// A leitura e lista de permitidas: toda tool que o agente completo
/// registra, menos `file_read`, fica de fora — inclusive uma que ainda nao
/// existe.
#[test]
fn somente_leitura_so_permite_file_read() {
    let n = NivelDeAcesso::SomenteLeitura;
    assert!(n.permite_tool("file_read"));
    for fora in [
        "file_write",
        "bash",
        "web_fetch",
        "web_search",
        "git_diff",
        "tool_program",
        "run_tests",
        "tool_que_ainda_nao_existe",
    ] {
        assert!(!n.permite_tool(fora), "{fora}");
    }
    assert!(!NivelDeAcesso::Consulta.permite_tool("file_read"));
    assert!(NivelDeAcesso::ExecucaoRestrita.permite_tool("bash"));
}

#[test]
fn events_to_summaries_keeps_only_tool_finished_in_order() {
    let events = vec![
        TurnEvent::TextDelta("oi ".into()),
        TurnEvent::ToolStarted {
            id: "call-bash".into(),
            name: "bash".into(),
            detail: "ls".into(),
            input: serde_json::json!({ "command": "ls" }),
        },
        finished("bash", 120, true, "3 files"),
        finished("file_read", 5, true, "conteudo"),
    ];
    let got = events_to_summaries(&events);
    assert_eq!(got.len(), 2);
    // #1915: o id do `ToolFinished` chega ao resumo, sem ser trocado
    // pelo de outro evento.
    assert_eq!(got[0].call_id, "call-bash");
    assert_eq!(got[1].call_id, "call-file_read");
    assert_eq!(got[0].name, "bash");
    assert_eq!(got[0].duration_ms, 120);
    assert!(got[0].success);
    assert_eq!(got[0].summary, "3 files");
    assert_eq!(got[1].name, "file_read");
}

#[test]
fn events_to_summaries_truncates_long_summary() {
    let events = vec![finished("bash", 1, true, &"ç".repeat(200))];
    let got = events_to_summaries(&events);
    assert!(got[0].summary.chars().count() <= TOOL_CALL_SUMMARY_MAX_CHARS);
    assert!(got[0].summary.ends_with('…'));
}

/// #1915: o `call_id` vem do provedor e nao tem tamanho garantido. No
/// envelope ele sai com teto, como o resumo; um id normal passa intacto
/// (`events_to_summaries_keeps_only_tool_finished_in_order`).
#[test]
fn events_to_summaries_caps_long_call_id() {
    let mut evento = finished("bash", 1, true, "ok");
    if let TurnEvent::ToolFinished { id, .. } = &mut evento {
        *id = "x".repeat(CALL_ID_MAX_CHARS * 4);
    }
    let got = events_to_summaries(&[evento]);
    assert_eq!(got[0].call_id.chars().count(), CALL_ID_MAX_CHARS);
}

/// #1915 (achado de revisao): o que distingue um passo de `tool_program`
/// fica no FIM do id (`<id>#<n>`). Um teto que so cortava o fim deixava o
/// programa e os passos dele com o mesmo `call_id` quando o id e longo —
/// e quem pareia inicio e fim pelo campo trocava um pelo outro.
#[test]
fn call_id_no_fio_keeps_long_ids_distinct() {
    let programa = "p".repeat(CALL_ID_MAX_CHARS * 2);
    let ids = [
        programa.clone(),
        format!("{programa}#0"),
        format!("{programa}#1"),
    ];
    let no_fio: Vec<String> = ids.iter().map(|id| call_id_no_fio(id)).collect();
    for (id, saida) in ids.iter().zip(&no_fio) {
        assert_eq!(saida.chars().count(), CALL_ID_MAX_CHARS);
        assert_eq!(*saida, call_id_no_fio(id), "o mesmo id da o mesmo valor");
    }
    assert_ne!(no_fio[0], no_fio[1]);
    assert_ne!(no_fio[1], no_fio[2]);
    assert_ne!(no_fio[0], no_fio[2]);
}

/// #1915 (achado de revisao): um id com cara de credencial nao sai, e o
/// que sai no lugar e um pseudonimo estavel do id inteiro, nunca o texto
/// redigido — dois ids que casam com o mesmo padrao (o `sk-` dentro de
/// `task-`, num provedor que deriva o id do nome da tool) continuam
/// distintos. Id que nao casa com padrao nenhum passa byte a byte.
#[test]
fn call_id_no_fio_swaps_credential_shaped_ids_for_a_stable_pseudonym() {
    let chave = "sk-or-v1-abcdefghijklmnopqrstuvwxyz0123456789";
    let saida = call_id_no_fio(chave);
    assert!(!saida.contains("sk-or-v1-"), "{saida}");
    assert_eq!(saida, call_id_no_fio(chave));

    let a = call_id_no_fio("functions.mcp_task-manager_create_task:0");
    let b = call_id_no_fio("functions.mcp_task-manager_create_task:1");
    assert_ne!(a, b);
    assert!(!a.contains("manager_create_task"), "{a}");

    for id in [
        "call_abc123DEF456ghi789JKL0",
        "toolu_01A2b3C4d5E6f7G8h9J0kLmN",
        "0b6c1d2e-3f40-4a5b-8c6d-7e8f90a1b2c3",
        "call_abc123#0",
        "",
    ] {
        assert_eq!(call_id_no_fio(id), id);
    }
}

#[test]
fn events_to_summaries_passthrough_failure_flag() {
    let events = vec![finished("bash", 30, false, "exit 1")];
    let got = events_to_summaries(&events);
    assert!(!got[0].success);
}

#[test]
fn events_to_summaries_empty_on_no_events() {
    assert!(events_to_summaries(&[]).is_empty());
}

// ─── Roteamento de provider (endpoint de loopback) ────────────────

mod provider_routing {
    use super::*;
    use garraia_ask::provider_binding::mock_endpoint::{MockEndpoint, SENTINEL};
    use garraia_config::LlmProviderConfig;

    fn opts(provider: &str) -> AgentOptions {
        AgentOptions {
            message: "oi".to_string(),
            provider: provider.to_string(),
            model: "m".to_string(),
            timeout_secs: 30,
            system_prompt: None,
            working_dir: None,
            nivel: NivelDeAcesso::ExecucaoRestrita,
            concessao: None,
            concessao_de_uso_unico: false,
        }
    }

    /// Servidor SSE minimo: responde a qualquer pedido com `deltas` pedacos
    /// de texto no formato chat-completions, `finish_reason: "stop"` e
    /// `[DONE]`. Devolve a URL base.
    async fn servidor_sse(deltas: usize) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let addr = listener.local_addr().expect("addr");
        tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    return;
                };
                tokio::spawn(async move {
                    // Le cabecalhos e corpo do pedido antes de responder.
                    let mut lido = Vec::new();
                    let mut buf = [0u8; 8192];
                    loop {
                        let Ok(n) = sock.read(&mut buf).await else {
                            return;
                        };
                        if n == 0 {
                            break;
                        }
                        lido.extend_from_slice(&buf[..n]);
                        let texto = String::from_utf8_lossy(&lido);
                        if let Some(fim) = texto.find("\r\n\r\n") {
                            let tamanho = texto[..fim]
                                .lines()
                                .find_map(|l| {
                                    let (k, v) = l.split_once(':')?;
                                    k.eq_ignore_ascii_case("content-length")
                                        .then(|| v.trim().parse::<usize>().ok())?
                                })
                                .unwrap_or(0);
                            if lido.len() >= fim + 4 + tamanho {
                                break;
                            }
                        }
                    }
                    let mut corpo = String::new();
                    for _ in 0..deltas {
                        corpo.push_str(
                            "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"x\"},\"finish_reason\":null}]}\n\n",
                        );
                    }
                    corpo.push_str(
                        "data: {\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n",
                    );
                    let resposta = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{corpo}",
                        corpo.len()
                    );
                    let _ = sock.write_all(resposta.as_bytes()).await;
                    let _ = sock.shutdown().await;
                });
            }
        });
        format!("http://{addr}/v1")
    }

    /// Uma resposta com mais eventos do que o canal comporta (512) tem de
    /// chegar inteira. Antes, o canal so era drenado depois do turno: o
    /// runtime travava no envio do 513o pedaco, com o modelo ja tendo
    /// respondido, e a chamada so voltava no timeout (visto com um modelo
    /// local a ~150 tokens/s: toda resposta final longa virava `timeout`).
    #[tokio::test]
    async fn resposta_maior_que_o_canal_de_eventos_nao_trava() {
        const DELTAS: usize = 1500;
        let dentro = tempfile::tempdir().expect("tempdir");
        let mut config = AppConfig::default();
        config.agent.file_roots = vec![dentro.path().to_string_lossy().into_owned()];
        config.llm.insert(
            "local".to_string(),
            LlmProviderConfig {
                provider: "openai".to_string(),
                model: Some("m".to_string()),
                api_key: Some("k".to_string()),
                base_url: Some(servidor_sse(DELTAS).await),
                extra: Default::default(),
            },
        );
        let jail = jail_de(&config);
        let mut o = opts("local");
        o.timeout_secs = 20;
        let inicio = std::time::Instant::now();
        match agent_oneshot(&config, &o, &jail, "mcp").await {
            AgentOutcome::Success { answer, .. } => {
                assert_eq!(answer.len(), DELTAS, "a resposta tem de chegar inteira");
            }
            AgentOutcome::Failure { error, .. } => panic!("garra_agent falhou: {error:?}"),
        }
        assert!(
            inicio.elapsed() < Duration::from_secs(10),
            "nao pode depender do timeout: {:?}",
            inicio.elapsed()
        );
    }

    #[tokio::test]
    async fn agent_with_provider_openai_reaches_llm_openai_base_url() {
        let mock = MockEndpoint::start().await;
        let outra = MockEndpoint::start().await;
        let dentro = tempfile::tempdir().expect("tempdir");
        let mut config = AppConfig::default();
        config.agent.file_roots = vec![dentro.path().to_string_lossy().into_owned()];
        config.llm.insert(
            "openai".to_string(),
            LlmProviderConfig {
                provider: "openai".to_string(),
                model: Some("m".to_string()),
                api_key: Some("k-openai".to_string()),
                base_url: Some(format!("{}/v1", mock.uri())),
                extra: Default::default(),
            },
        );
        // Uma segunda entrada do mesmo tipo: a chave dela não pode aparecer.
        config.llm.insert(
            "lmstudio".to_string(),
            LlmProviderConfig {
                provider: "openai".to_string(),
                model: Some("m".to_string()),
                api_key: Some("k-lmstudio".to_string()),
                base_url: Some(format!("{}/v1", outra.uri())),
                extra: Default::default(),
            },
        );
        let jail = jail_de(&config);
        match agent_oneshot(&config, &opts("openai"), &jail, "mcp").await {
            AgentOutcome::Success { answer, .. } => assert_eq!(answer, SENTINEL),
            AgentOutcome::Failure { error, .. } => panic!("garra_agent falhou: {error:?}"),
        }
        let creds = mock.credentials().await;
        assert!(
            !creds.is_empty() && creds.iter().all(|c| c == "k-openai"),
            "credenciais recebidas {creds:?}"
        );
        assert!(
            outra.paths().await.is_empty(),
            "a outra entrada nao pode receber nada"
        );
    }

    /// Achado do verificador (LOW): o agente pedia ao runtime o provider pelo
    /// nome DIGITADO. Só os braços openai/openrouter registram o alias com o
    /// nome dele; um alias de anthropic/ollama/llamacpp registra com o tipo, e
    /// o turno falhava com "provider '<nome>' not found". O envelope continua
    /// reportando o nome que o chamador passou.
    #[tokio::test]
    async fn agent_resolves_aliases_and_kinds_whose_registered_id_differs() {
        for (name, kind, key) in [
            ("claude", "anthropic", Some("k-claude")),
            ("ollama-local", "ollama", None),
            ("llamacpp", "llamacpp", None),
            ("llama-local", "llamacpp", None),
        ] {
            let mock = MockEndpoint::start().await;
            let dentro = tempfile::tempdir().expect("tempdir");
            let mut config = AppConfig::default();
            config.agent.file_roots = vec![dentro.path().to_string_lossy().into_owned()];
            config.llm.insert(
                name.to_string(),
                LlmProviderConfig {
                    provider: kind.to_string(),
                    model: Some("m".to_string()),
                    api_key: key.map(str::to_string),
                    base_url: Some(mock.uri()),
                    extra: Default::default(),
                },
            );
            let jail = jail_de(&config);
            let mut o = opts(name);
            o.timeout_secs = 30;
            match agent_oneshot(&config, &o, &jail, "mcp").await {
                AgentOutcome::Success {
                    answer, provider, ..
                } => {
                    assert_eq!(answer, SENTINEL, "{name}");
                    assert_eq!(provider, name, "{name}: o envelope reporta o nome pedido");
                }
                AgentOutcome::Failure { error, .. } => {
                    panic!("garra_agent provider={name} falhou: {error:?}")
                }
            }
            assert!(
                !mock.paths().await.is_empty(),
                "{name}: o endpoint nao recebeu nada"
            );
            if let Some(k) = key {
                assert!(
                    mock.credentials().await.iter().all(|c| c == k),
                    "{name}: credenciais {:?}",
                    mock.credentials().await
                );
            }
        }
    }
}
