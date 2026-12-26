//! # Run Tests Tool (Phase 5.3)
//!
//! Executes test suites and reports results.
//! Detects test framework automatically: cargo test, flutter test, npm test, pytest.

use async_trait::async_trait;
use garraia_common::Result;
use std::path::Path;
use std::time::Duration;
use tokio::process::Command;

use super::approval::ApprovalFingerprint;
use super::tool_context::{process_home_dir, resolve_tool_path};
use super::{Tool, ToolContext, ToolOutput};

/// Default timeout for test execution
const DEFAULT_TIMEOUT_SECS: u64 = 120;

/// Maximum output size
const MAX_OUTPUT_BYTES: usize = 64 * 1024;

/// Share of [`MAX_OUTPUT_BYTES`] the summary may take
const MAX_SUMMARY_BYTES: usize = 8 * 1024;

/// Detected test framework
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TestFramework {
    Cargo,
    Flutter,
    Npm,
    Pytest,
    Unknown,
}

/// Totais das linhas `test result:` do harness padrao do cargo, somados entre
/// os binarios de teste.
///
/// #1915: `cargo test <filtro>` sai com 0 mesmo quando nada casa ou quando o
/// teste casado e `#[ignore]`. O codigo de saida sozinho nao distingue "teste
/// encontrado" de "teste executado".
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct ContagemDoCargo {
    passed: u64,
    failed: u64,
    ignored: u64,
    measured: u64,
    filtered_out: u64,
}

impl ContagemDoCargo {
    /// `None` sem nenhuma linha de resultado (`harness = false`, erro de
    /// compilacao): nao ha contagem a afirmar.
    fn da_saida(stdout: &str) -> Option<Self> {
        let mut total = None;
        for linha in stdout.lines() {
            let Some(resto) = linha.trim().strip_prefix("test result: ") else {
                continue;
            };
            let total = total.get_or_insert_with(Self::default);
            for parte in resto.split([';', '.']) {
                let Some((n, rotulo)) = parte.trim().split_once(' ') else {
                    continue;
                };
                let Ok(n) = n.parse::<u64>() else { continue };
                let campo = match rotulo {
                    "passed" => &mut total.passed,
                    "failed" => &mut total.failed,
                    "ignored" => &mut total.ignored,
                    "measured" => &mut total.measured,
                    "filtered out" => &mut total.filtered_out,
                    _ => continue,
                };
                *campo = campo.saturating_add(n);
            }
        }
        total
    }

    fn executados(&self) -> u64 {
        self.passed
            .saturating_add(self.failed)
            .saturating_add(self.measured)
    }

    /// O cargo anuncia cada alvo no stderr (`Running ...`, `Doc-tests ...`).
    /// Alvo sem `test result:` tem runner proprio (`harness = false`): ele
    /// pode ter rodado testes que a contagem nao ve.
    fn cobre_todos_os_alvos(stdout: &str, stderr: &str) -> bool {
        let com_prefixo = |texto: &str, prefixos: &[&str]| {
            texto
                .lines()
                .filter(|l| prefixos.iter().any(|p| l.trim().starts_with(p)))
                .count()
        };
        com_prefixo(stderr, &["Running ", "Doc-tests "]) <= com_prefixo(stdout, &["test result: "])
    }

    fn linha(&self) -> String {
        format!(
            "Tests executed: {} ({} passed, {} failed, {} measured); {} ignored, {} filtered out",
            self.executados(),
            self.passed,
            self.failed,
            self.measured,
            self.ignored,
            self.filtered_out
        )
    }
}

/// Contagem da ultima linha do `pytest`, ex.: `== 1 passed, 2 skipped in 0.02s ==`.
///
/// #1915: uma suite toda pulada sai com 0, igual a uma que passou. (Sem nenhum
/// teste coletado o `pytest` ja sai com 5.)
#[derive(Debug, Clone, PartialEq, Eq)]
struct ContagemDoPytest {
    executados: u64,
    /// Rotulo que esta contagem nao conhece (subtestes, plugins): pode ser
    /// teste que rodou, entao zero nao e afirmado.
    desconhecido: bool,
    /// As contagens como o `pytest` as escreveu.
    detalhe: String,
}

impl ContagemDoPytest {
    /// `None` sem a linha final (saida colorida, plugin que troca o relatorio).
    fn da_saida(stdout: &str) -> Option<Self> {
        stdout.lines().rev().find_map(Self::da_linha)
    }

    fn da_linha(linha: &str) -> Option<Self> {
        let (detalhe, duracao) = linha.trim().trim_matches('=').trim().rsplit_once(" in ")?;
        // `0.02s` ou, acima de um minuto, `75.10s (0:01:15)`.
        let segundos = duracao.split(' ').next()?.strip_suffix('s')?;
        segundos.parse::<f64>().ok()?;

        let mut contagem = Self {
            executados: 0,
            desconhecido: false,
            detalhe: detalhe.to_string(),
        };
        let mut achou = false;
        for parte in detalhe.split(", ") {
            let (n, rotulo) = parte.split_once(' ')?;
            let n = n.parse::<u64>().ok()?;
            match rotulo {
                "passed" | "failed" | "xfailed" | "xpassed" => {
                    contagem.executados = contagem.executados.saturating_add(n);
                    achou = true;
                }
                // `error` e falha na coleta ou no setup: o corpo nao rodou. O
                // codigo de saida ja e de erro.
                "skipped" | "deselected" | "error" | "errors" => achou = true,
                "warning" | "warnings" => {}
                _ => contagem.desconhecido = true,
            }
        }
        achou.then_some(contagem)
    }
}

/// O que a saida da suite prova sobre testes executados (#1915).
#[derive(Debug, Default, PartialEq, Eq)]
struct Execucao {
    /// A linha `Tests executed: ...`, quando o runner da a contagem.
    linha: Option<String>,
    /// Ha contagem, e ela diz que nenhum teste rodou.
    nenhum: bool,
}

impl Execucao {
    fn da_saida(framework: TestFramework, stdout: &str, stderr: &str) -> Self {
        match framework {
            // `Unknown` tambem roda `cargo test`.
            TestFramework::Cargo | TestFramework::Unknown => ContagemDoCargo::da_saida(stdout)
                .map(|c| Self {
                    linha: Some(c.linha()),
                    nenhum: c.executados() == 0
                        && ContagemDoCargo::cobre_todos_os_alvos(stdout, stderr),
                })
                .unwrap_or_default(),
            TestFramework::Pytest => ContagemDoPytest::da_saida(stdout)
                .filter(|c| c.executados > 0 || !c.desconhecido)
                .map(|c| Self {
                    linha: Some(format!("Tests executed: {} ({})", c.executados, c.detalhe)),
                    nenhum: c.executados == 0,
                })
                .unwrap_or_default(),
            TestFramework::Flutter | TestFramework::Npm => Self::default(),
        }
    }
}

/// Executes test suites and reports results.
/// Auto-detects the test framework based on project files.
pub struct RunTestsTool {
    timeout: Duration,
    /// #1225 S2: `agent.sandbox`. Default `off` = host, como sempre.
    sandbox: crate::sandbox::SandboxPolicy,
    /// Roda `cargo test` / `npm test` / ... — e `npm test` executa o que o
    /// `package.json` do diretorio mandar. E execucao arbitraria com outro
    /// nome, entao segue a mesma regra do `bash` (GAR-187): com
    /// `agent.tool_confirmation_enabled`, pede confirmacao antes de rodar.
    confirmation_enabled: bool,
    /// Review da #1272 (SANDBOX-2): o `working_dir` escolhido pelo modelo
    /// passa pelo MESMO jail das file tools antes de virar `current_dir` ou
    /// fonte do mount do sandbox. `None` = sem jail (comportamento antigo).
    jail: Option<crate::tools::file_jail::FileJail>,
    /// #1858 fatia 2: nível de aprovação (`agent.approval` / `--yolo`).
    /// `NeverConfirm` dispensa o pedido de confirmação desta suite onde há
    /// canal; o gate textual fail-closed abaixo (canal ausente) fica intocado.
    approval_level: garraia_common::ApprovalLevel,
    /// #1858: arquivo JSONL de auditoria das suites executadas sob
    /// `never-confirm` (mesmo arquivo do `bash`). `None` = só o WARN do log.
    auditoria_yolo: Option<std::path::PathBuf>,
}

impl RunTestsTool {
    /// Create a new RunTestsTool
    pub fn new(timeout_secs: Option<u64>) -> Self {
        Self {
            timeout: Duration::from_secs(timeout_secs.unwrap_or(DEFAULT_TIMEOUT_SECS)),
            confirmation_enabled: false,
            sandbox: crate::sandbox::SandboxPolicy::default(),
            jail: None,
            approval_level: garraia_common::ApprovalLevel::default(),
            auditoria_yolo: None,
        }
    }

    /// Confina o `working_dir` ao `jail` (raizes do operador + `working_dir`
    /// da sessao), como o `file_read`/`file_write`. Fora dele, recusa.
    #[must_use = "devolve a tool com o jail; o receptor e consumido"]
    pub fn com_jail(mut self, jail: crate::tools::file_jail::FileJail) -> Self {
        self.jail = Some(jail);
        self
    }

    /// #1225 S2: a policy de `agent.sandbox` que o spawn consulta.
    pub fn set_sandbox_policy(&mut self, policy: crate::sandbox::SandboxPolicy) {
        self.sandbox = policy;
    }

    /// #1225 S2: [`Self::set_sandbox_policy`] em forma de builder, para o
    /// ponto de registro.
    #[must_use = "devolve a tool com a policy; o receptor e consumido"]
    pub fn com_sandbox(mut self, policy: crate::sandbox::SandboxPolicy) -> Self {
        self.sandbox = policy;
        self
    }

    /// #1858 fatia 2: nível de aprovação em vigor. `Always` (default) mantém
    /// o pedido; `NeverConfirm` o dispensa onde há canal.
    pub fn set_approval_level(&mut self, level: garraia_common::ApprovalLevel) {
        self.approval_level = level;
    }

    /// #1858: caminho do JSONL de auditoria das suites executadas sob
    /// `never-confirm` — o mesmo `<data_dir>/audit/never-confirm.jsonl` do
    /// `bash`. Append best-effort, diretórios criados na primeira escrita.
    #[must_use = "devolve a tool com a auditoria; o receptor e consumido"]
    pub fn com_auditoria_yolo(mut self, caminho: std::path::PathBuf) -> Self {
        self.auditoria_yolo = Some(caminho);
        self
    }

    /// #1858 fatia 2: o `never-confirm` está efetivamente ativo? Só com
    /// canal de confirmação — sem ele o fail-closed domina.
    fn yolo_ativo(&self) -> bool {
        self.confirmation_enabled && self.approval_level.dispensa_confirmacao()
    }

    /// Como [`Self::new`], mas exige confirmacao humana antes de executar.
    pub fn new_with_confirmation(timeout_secs: Option<u64>) -> Self {
        Self {
            confirmation_enabled: true,
            ..Self::new(timeout_secs)
        }
    }

    /// Rejects a `test_name` that the runner would read as an **option**
    /// instead of as a filter.
    ///
    /// The value comes from the model and lands as an argument: no shell is
    /// involved, so this is not about metacharacters. It is about `cargo test
    /// --config 'target.<cfg>.runner="/bin/sh -c ..."'`, which is arbitrary
    /// execution, and about the equivalent option surface of `pytest` and
    /// `npm`. The one documented exception is the `-p <crate>` form the schema
    /// advertises, which [`Self::build_command`] splits itself.
    fn validate_test_name(name: &str) -> std::result::Result<(), String> {
        const MAX: usize = 200;
        if name.is_empty() {
            return Err("test_name vazio".to_string());
        }
        if name.len() > MAX {
            return Err(format!("test_name maior que {MAX} caracteres"));
        }
        if name.chars().any(|c| c.is_control()) {
            return Err("test_name contem caractere de controle".to_string());
        }
        if let Some(crate_name) = name.strip_prefix("-p ") {
            let ok = !crate_name.is_empty()
                && crate_name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
            return if ok {
                Ok(())
            } else {
                Err("nome de crate invalido depois de `-p`".to_string())
            };
        }
        if name.starts_with('-') {
            return Err(
                "test_name nao pode comecar com `-`: seria lido como opcao do runner".to_string(),
            );
        }
        Ok(())
    }

    /// The command line as it will actually run, for the gate to judge.
    ///
    /// Rebuilt from the `Command` rather than from the framework label, so the
    /// gate can never be shown something shorter than what executes.
    fn command_line(cmd: &Command) -> String {
        let std_cmd = cmd.as_std();
        let mut line = std_cmd.get_program().to_string_lossy().into_owned();
        for arg in std_cmd.get_args() {
            line.push(' ');
            line.push_str(&arg.to_string_lossy());
        }
        line
    }

    /// O assunto da aprovacao (#1912): o comando que vai rodar, argumento por
    /// argumento, e o diretorio. So com o diretorio, o "sim" dado a uma suite
    /// valia para outro runner e outro filtro — e o filtro do `pytest` e do
    /// `flutter` pode ser o caminho de um arquivo a executar.
    ///
    /// Em JSON para que a fronteira entre argumentos conte: `["a b"]` e
    /// `["a", "b"]` sao pedidos diferentes. Sai do `Command` montado, entao
    /// `auto` e o runner detectado sao o mesmo pedido.
    fn assunto_da_aprovacao(cmd: &Command, working_dir: &Path) -> String {
        let std_cmd = cmd.as_std();
        let argv: Vec<_> = std::iter::once(std_cmd.get_program())
            .chain(std_cmd.get_args())
            .map(|a| a.to_string_lossy())
            .collect();
        serde_json::json!([argv, working_dir.display().to_string()]).to_string()
    }

    /// Texto do modelo como o humano o le no pedido: uma linha, sem controle,
    /// caractere invisivel nem crase, que fecharia o bloco de codigo e deixaria
    /// o resto passar por texto da ferramenta.
    fn para_exibir_no_pedido(texto: &str) -> String {
        crate::git_endurecido::sem_controle_nem_bidi(texto)
            .replace(['\u{2028}', '\u{2029}', '`'], "?")
    }

    /// Detect the test framework in the given directory
    fn detect_framework(working_dir: &Path) -> TestFramework {
        if working_dir.join("Cargo.toml").exists() {
            TestFramework::Cargo
        } else if working_dir.join("pubspec.yaml").exists() {
            TestFramework::Flutter
        } else if working_dir.join("package.json").exists() {
            TestFramework::Npm
        } else if working_dir.join("pytest.ini").exists()
            || working_dir.join("setup.py").exists()
            || working_dir.join("pyproject.toml").exists()
        {
            TestFramework::Pytest
        } else {
            TestFramework::Unknown
        }
    }

    /// Build the test command for the detected framework
    fn build_command(
        framework: TestFramework,
        test_name: Option<&str>,
        working_dir: &Path,
    ) -> (Command, String) {
        match framework {
            TestFramework::Cargo => {
                let mut cmd = Command::new("cargo");
                cmd.arg("test");
                if let Some(name) = test_name {
                    // Check if it looks like a crate name (e.g., "-p garraia-agents")
                    if name.starts_with("-p ") {
                        let parts: Vec<&str> = name.splitn(2, ' ').collect();
                        if parts.len() == 2 {
                            cmd.arg("-p").arg(parts[1]);
                        }
                    } else {
                        cmd.arg(name);
                    }
                }
                cmd.arg("--").arg("--color=never");
                cmd.current_dir(working_dir);
                (cmd, "cargo test".to_string())
            }
            TestFramework::Flutter => {
                let mut cmd = Command::new("flutter");
                cmd.arg("test");
                if let Some(name) = test_name {
                    cmd.arg(name);
                }
                cmd.current_dir(working_dir);
                (cmd, "flutter test".to_string())
            }
            TestFramework::Npm => {
                let mut cmd = Command::new("npm");
                cmd.arg("test");
                if let Some(name) = test_name {
                    cmd.arg("--").arg(name);
                }
                cmd.current_dir(working_dir);
                (cmd, "npm test".to_string())
            }
            TestFramework::Pytest => {
                let mut cmd = Command::new("python");
                cmd.arg("-m").arg("pytest");
                if let Some(name) = test_name {
                    cmd.arg(name);
                }
                cmd.arg("-v");
                cmd.current_dir(working_dir);
                (cmd, "pytest".to_string())
            }
            TestFramework::Unknown => {
                // Try cargo test as default for Rust projects
                let mut cmd = Command::new("cargo");
                cmd.arg("test");
                cmd.arg("--").arg("--color=never");
                cmd.current_dir(working_dir);
                (cmd, "cargo test (default)".to_string())
            }
        }
    }

    /// Parse test output for summary
    fn parse_summary(framework: TestFramework, output: &str) -> String {
        match framework {
            TestFramework::Cargo => {
                // Look for "test result:" line
                let mut summary = String::new();
                for line in output.lines() {
                    if line.contains("test result:")
                        || line.contains("FAILED")
                        || line.contains("failures:")
                    {
                        summary.push_str(line.trim());
                        summary.push('\n');
                    }
                }
                if summary.is_empty() {
                    "No test summary found in output.".to_string()
                } else {
                    summary
                }
            }
            _ => {
                // Generic: look for pass/fail patterns
                let lines: Vec<&str> = output.lines().collect();
                let last_lines: Vec<&str> = lines.iter().rev().take(10).copied().collect();
                last_lines.into_iter().rev().collect::<Vec<_>>().join("\n")
            }
        }
    }

    /// Corta `texto` em `max` bytes, marca do corte incluida.
    fn truncate(texto: &str, max: usize) -> String {
        const MARCA: &str = "\n... (output truncated)";
        if texto.len() <= max {
            return texto.to_string();
        }
        let mut end = max.saturating_sub(MARCA.len());
        while end > 0 && !texto.is_char_boundary(end) {
            end -= 1;
        }
        format!("{}{MARCA}", &texto[..end])
    }

    /// Junta a saida e o resumo dentro de [`MAX_OUTPUT_BYTES`]. Quem cede
    /// espaco e a saida: o resumo diz se a suite passou.
    fn montar_relatorio(corpo: &str, resumo: &str) -> String {
        let cauda = format!(
            "\n--- Summary ---\n{}",
            Self::truncate(resumo, MAX_SUMMARY_BYTES)
        );
        let mut texto = Self::truncate(corpo, MAX_OUTPUT_BYTES.saturating_sub(cauda.len()));
        texto.push_str(&cauda);
        texto
    }
}

#[async_trait]
impl Tool for RunTestsTool {
    fn name(&self) -> &str {
        "run_tests"
    }

    fn description(&self) -> &str {
        "Executes the project test suite and reports results.\n\
         Auto-detects test framework: cargo test, flutter test, npm test, pytest.\n\
         Returns pass/fail counts and failed test details. A cargo or pytest run \
         in which no test executes (nothing matches the filter, or every match is \
         ignored or skipped) is an error."
    }

    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "test_name": {
                    "type": "string",
                    "description": "Specific test name or filter (optional). For cargo: test function name or '-p crate_name'"
                },
                "working_dir": {
                    "type": "string",
                    "description": "Working directory for test execution (default: current directory)"
                },
                "framework": {
                    "type": "string",
                    "enum": ["cargo", "flutter", "npm", "pytest", "auto"],
                    "description": "Test framework to use (default: auto-detect)"
                }
            }
        })
    }

    async fn execute(&self, context: &ToolContext, input: serde_json::Value) -> Result<ToolOutput> {
        let test_name = input.get("test_name").and_then(|v| v.as_str());
        // #1084: o filtro vem do modelo e vira argumento do runner. Um valor
        // comecando com `-` e lido como opcao — e `cargo test --config` chega
        // a execucao arbitraria pelo `runner` do target.
        if let Some(name) = test_name
            && let Err(e) = Self::validate_test_name(name)
        {
            tracing::warn!(session = %context.session_id, "run_tests: test_name recusado");
            return Ok(ToolOutput::error(format!("test_name invalido: {e}")));
        }
        // Sem `working_dir`, o diretorio da sessao; com, o mesmo resolvedor
        // do `file_read` (relativo a sessao, `..` recusado). Auditoria do
        // #1039: o valor vinha cru do modelo e ia direto para `current_dir`.
        let working_dir_str = input
            .get("working_dir")
            .and_then(|v| v.as_str())
            .unwrap_or(".");
        let resolved = match resolve_tool_path(
            working_dir_str,
            context.working_dir.as_deref(),
            process_home_dir().as_deref(),
        ) {
            Ok(r) => r,
            Err(e) => return Ok(ToolOutput::error(e.to_string())),
        };
        let mut working_dir = resolved.path.clone();

        if !working_dir.exists() {
            return Ok(ToolOutput::error(format!(
                "Working directory not found: {}",
                resolved.describe()
            )));
        }

        // Review da #1272 (SANDBOX-2): com jail, o diretorio tem de cair numa
        // raiz — senao `working_dir: "/"` ou `"~"` virava o mount rw do
        // sandbox (o disco ou o `$HOME` inteiro). Segue o caminho RESOLVIDO.
        if let Some(jail) = &self.jail {
            match jail.confine(&working_dir, context.working_dir.as_deref()) {
                Ok(confinado) => working_dir = confinado,
                Err(negado) => {
                    tracing::warn!(
                        session = %context.session_id,
                        "run_tests: working_dir fora do jail"
                    );
                    return Ok(ToolOutput::error(negado.message().to_string()));
                }
            }
        }

        // Detect or use specified framework
        let framework_str = input.get("framework").and_then(|v| v.as_str());
        let framework = match framework_str {
            Some("cargo") => TestFramework::Cargo,
            Some("flutter") => TestFramework::Flutter,
            Some("npm") => TestFramework::Npm,
            Some("pytest") => TestFramework::Pytest,
            _ => Self::detect_framework(&working_dir),
        };

        let (cmd, framework_name) = Self::build_command(framework, test_name, &working_dir);

        // #1078 item 2 e #1912: o assunto da aprovacao e o comando e o
        // diretorio em que ele vai rodar. Um "ok" dado a uma suite nao
        // autoriza a de outro projeto, outro runner, outro filtro, nem um
        // `bash` qualquer.
        //
        // #1909: o assunto (impressao digital e `claim`) leva o caminho REAL
        // resolvido; e o que a aprovacao cobre.
        // So o TEXTO exibido no pedido de confirmacao passa pelo portao do
        // turno: num turno restrito o absoluto do host nao sai (relativo
        // quando cai dentro do working_dir da sessao, marcador quando nao).
        //
        // Revisao da #1909: quando o alvo fica FORA do working_dir, o marcador
        // sozinho deixaria a aprovacao cega — dois diretorios diferentes
        // leem igual, e a suite que roda e a do `package.json`/`Cargo.toml`
        // de la. Por isso o pedido (o argumento que o MODELO escreveu, nunca
        // o caminho resolvido) acompanha o marcador, como o `pedido:` do
        // `ResolvedPath::describe`.
        let assunto = Self::assunto_da_aprovacao(&cmd, &working_dir);
        let exibido = if crate::tools::tool_context::pode_revelar_caminho_do_host() {
            working_dir.display().to_string()
        } else {
            let seguro = crate::tools::tool_context::caminho_para_exibir_no_turno(
                &working_dir,
                context.working_dir.as_deref().map(Path::new),
            );
            if seguro == crate::tools::tool_context::CAMINHO_FORA_DO_TURNO {
                format!("{seguro} (pedido: '{working_dir_str}')")
            } else {
                seguro
            }
        };
        // #1858 fatia 2: `never-confirm` dispensa o pedido desta suite onde
        // há canal — mesmo plano da aprovação por impressão digital, nunca
        // do gate fail-closed de canal ausente (abaixo).
        if self.confirmation_enabled
            && !self.yolo_ativo()
            && !context.approval.claim(self.name(), &assunto)
        {
            tracing::warn!(
                dir = %working_dir.display(),
                session = %context.session_id,
                "run_tests: requires user confirmation"
            );
            let marcador = ApprovalFingerprint::of(self.name(), &assunto).marker();
            let exibido = Self::para_exibir_no_pedido(&exibido);
            let comando = Self::para_exibir_no_pedido(&Self::command_line(&cmd));
            return Ok(ToolOutput::confirmation_request(format!(
                "{marcador} run_tests vai executar a suite de testes em:\n\
                 ```\n{exibido}\n```\n\
                 com o comando:\n\
                 ```\n{comando}\n```\n\
                 Responda **sim** para executar ou **nao** para cancelar."
            )));
        }
        // #1858 fatia 2: rastreabilidade do que rodou sob a flag.
        if self.yolo_ativo() {
            tracing::warn!(
                target: "auditoria_yolo",
                level = "never-confirm",
                dir = %working_dir.display(),
                session = %context.session_id,
                "run_tests: suite executada sob never-confirm (--yolo); registro de auditoria"
            );
            if let Some(caminho) = self.auditoria_yolo.as_ref() {
                let registro = serde_json::json!({
                    "ts": chrono::Utc::now().to_rfc3339(),
                    "level": "never-confirm",
                    "tool": self.name(),
                    "session_id": context.session_id,
                    "user_id": context.user_id,
                    "dir": working_dir.display().to_string(),
                });
                crate::tools::auditoria_yolo::anexar(caminho, &registro).await;
            }
        }

        // #1084 item 4: sem canal de confirmacao, a regra passa a ser a MESMA
        // do `bash`, aplicada ao comando que vai rodar de verdade.
        //
        // O bloqueio anterior era incondicional, e nao protegia nada: no mesmo
        // runtime sem canal, `bash("cargo test")` roda — `cargo test` nao e
        // comando sensivel no gate. Era a mesma capacidade por outra porta,
        // com o custo de deixar `run_tests` inutil no caminho full-auto. Agora
        // quem decide e o gate: uma suite cujo comando o gate considera
        // sensivel continua bloqueada, e uma que ele deixaria passar pelo
        // `bash` passa aqui tambem. Nenhuma capacidade nova e concedida.
        //
        // Com canal de confirmacao nada disso se aplica: a aprovacao humana
        // abaixo continua sendo pedida para toda suite, sensivel ou nao.
        //
        // #1272: a premissa "o `bash` ja roda no mesmo runtime" deixou de
        // valer nas superficies sem humano, onde o `bash` so existe com
        // sandbox. La (gateway) o `run_tests` segue a MESMA regra de exposicao
        // do `bash` (`exposicao_de` no bootstrap): o `file_write` escreve o
        // `package.json`/`build.rs` que esta suite executa, entao este gate
        // textual nunca e a fronteira.
        if !self.confirmation_enabled {
            let linha = Self::command_line(&cmd);
            if garraia_common::safety_gate::is_risky(&linha).is_err() {
                tracing::warn!(
                    dir = %working_dir.display(),
                    session = %context.session_id,
                    "run_tests: BLOCKED (fail-closed: sensitive command, no confirmation channel)"
                );
                return Ok(ToolOutput::error(
                    "run_tests bloqueado por seguranca: o comando desta suite e sensivel e \
                     este runtime nao possui canal de confirmacao (fail-closed)."
                        .to_string(),
                ));
            }
        }

        // #1225 S2: o spawn passa por `sandbox_spawn::executar`, DEPOIS de
        // todos os gates acima (test_name, confirmacao, tier arriscado). La
        // o filho herda SOMENTE a allowlist de env (#1075 R3), nunca le o
        // stdin do gateway (#1270) e, com `agent.sandbox` aplicavel, roda no
        // container — nunca no host quando o sandbox nao pode ser aplicado.
        let std_cmd = cmd.as_std();
        let programa = std_cmd.get_program().to_string_lossy().into_owned();
        let args: Vec<String> = std_cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let result = crate::sandbox_spawn::executar(
            &self.sandbox,
            crate::sandbox_spawn::Pedido {
                tool: self.name(),
                programa: &programa,
                args: &args,
                cwd: Some(&working_dir),
                env: &[],
                timeout: self.timeout,
            },
        )
        .await;

        match result {
            crate::sandbox_spawn::Desfecho::Saida(output) => {
                let stdout = String::from_utf8_lossy(&output.stdout);
                let stderr = String::from_utf8_lossy(&output.stderr);

                let mut combined = String::new();
                combined.push_str(&format!("Framework: {}\n", framework_name));
                combined.push_str(&format!(
                    "Exit code: {}\n",
                    output.status.code().unwrap_or(-1)
                ));

                // #1915: nada executado nao e suite que passou, mesmo com
                // codigo de saida 0.
                let execucao = Execucao::da_saida(framework, &stdout, &stderr);
                let nada_executado = output.status.success() && execucao.nenhum;
                if let Some(linha) = execucao.linha {
                    combined.push_str(&linha);
                    combined.push('\n');
                }
                if nada_executado {
                    combined.push_str(
                        "No test was executed, so this run confirms nothing. \
                         Check the filter and the ignored or skipped tests.\n",
                    );
                }
                combined.push('\n');

                if !stdout.is_empty() {
                    combined.push_str(&stdout);
                }
                if !stderr.is_empty() {
                    if !combined.is_empty() {
                        combined.push('\n');
                    }
                    combined.push_str(&stderr);
                }

                let summary = Self::parse_summary(framework, &combined);
                let content = Self::montar_relatorio(&combined, &summary);
                let is_success = output.status.success() && !nada_executado;

                if is_success {
                    Ok(ToolOutput::success(content))
                } else {
                    Ok(ToolOutput::error(content))
                }
            }
            crate::sandbox_spawn::Desfecho::NaoExecutou(e) => Ok(ToolOutput::error(format!(
                "Failed to execute {}: {}",
                framework_name, e
            ))),
            crate::sandbox_spawn::Desfecho::Recusado(motivo) => Ok(ToolOutput::error(motivo)),
            crate::sandbox_spawn::Desfecho::Timeout => Ok(ToolOutput::error(format!(
                "Tests timed out after {}s",
                self.timeout.as_secs()
            ))),
        }
    }
}

#[cfg(test)]
mod tests {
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
        let fonte = include_str!("run_tests_tool.rs");
        let producao = fonte.split("#[cfg(test)]").next().unwrap_or(fonte);
        assert!(
            producao.contains("crate::sandbox_spawn::executar("),
            "run_tests deve spawnar por sandbox_spawn"
        );
        let spawn = include_str!("../sandbox_spawn.rs");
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
}
