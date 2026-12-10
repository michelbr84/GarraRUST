//! #1272: quando a tool `bash` existe numa superficie **sem humano no laco**.
//!
//! O `garraia mcp-server` (tool `garra_agent`) e o runtime do gateway (canais
//! remotos, `/mode code`) registravam um `bash` irrestrito em qualquer perfil.
//! O tier arriscado do `safety_gate` so pega o que parece perigoso: um
//! `cat /etc/shadow` ou um `echo x > /qualquer/lugar` passava e rodava no
//! host. Uma lista negra textual de comandos nao e fronteira — redirecao,
//! subshell, `tee`, pipe, filho em background e symlink contornam qualquer
//! lista — entao a regra aqui e de **isolamento de processo**, nao de texto:
//!
//! 1. [`ExposicaoDoBash::Sandbox`]: a policy `agent.sandbox` exige sandbox
//!    para `bash` (modo `all` sem `bash` em `elevated`, ou `allowlist` com
//!    `bash`), o backend e `docker` ou `podman`, a plataforma e unix e o
//!    isolamento foi VERIFICADO por efeito (`garraia_agents::isolamento`:
//!    runtime rootless, imagem local, container de sonda sem mount extra,
//!    sem socket de engine, sem rede). O `bash` e registrado e TODO comando passa por
//!    `wrap_command`, que continua fail-closed em runtime (daemon parado =
//!    comando recusado). Nunca ha fallback para o host.
//! 2. [`ExposicaoDoBash::HostDoPod`]: o operador declarou
//!    `execution.profile = isolated-pod` (arquivo ou
//!    `GARRAIA_EXECUTION_PROFILE`) e o caso 1 nao se aplica. O `bash` roda no
//!    host **do pod**, com a denylist do `safety_gate` e o tier arriscado
//!    intactos — o perfil libera tools, nao desliga protecoes (ADR 0024).
//! 3. `agent.bash_allowlist` NAO abre o host. Ate a 0.5.4 uma allowlist
//!    nao-vazia registrava o `bash` no host em modo allowlist-only; casar um
//!    padrao de texto nao e isolamento, e os testes adversariais mostraram que
//!    a lista nao segura o que o comando permitido alcanca. Hoje a allowlist so dispensa confirmacao DENTRO do
//!    sandbox, e a tool fica `Desligado` com o motivo
//!    [`MotivoDoBashDesligado::AllowlistNaoAbreOHost`].
//! 4. [`ExposicaoDoBash::Desligado`]: todo o resto em `standard`. O `bash`
//!    NAO e registrado. Nao registrar (em vez de registrar e negar) e a menor
//!    superficie possivel, e como o system prompt e gerado das tools
//!    registradas, o modelo nunca ouve que tem um shell.
//!
//! `ssh` nunca conta como sandbox: e execucao remota, sem isolamento de rede
//! nem de mount (#1225 S3).
//!
//! # O que este modulo nunca faz
//!
//! Decidir o perfil sozinho. O perfil vem de `execution.profile` ja resolvido
//! pelo loader; nada aqui procura marcador de runtime de container. Um teste
//! varre este arquivo atras desses literais, como o de `execution.rs`.
//!
//! `garraia chat` fica de fora de proposito: la o `BashTool` tem canal de
//! confirmacao e o principal e o humano no terminal.
//!
//! # Nao e so o `bash`
//!
//! A regra vale para TODA tool que executa codigo controlado pelo
//! repositorio ([`TOOLS_QUE_EXECUTAM_CODIGO_DO_REPO`]). O `run_tests` roda o
//! `scripts.test` do `package.json`, o `build.rs`, o `conftest.py` — e o
//! `file_write` escreve esses arquivos. Sem esta regra, tirar o `bash` so
//! trocava a porta: `file_write package.json` + `run_tests` era o mesmo shell
//! no host (review da #1272, SANDBOX-1). [`decidir_exposicao_de`] decide por
//! tool, com o mesmo criterio.
//!
//! Em `isolated-pod`, `HostDoPod` so vale quando a policy NAO exige sandbox
//! para a tool: com `mode = all` e o backend inutilizavel, o wrap recusaria
//! todo comando (ou mandaria por ssh para outra maquina), entao a tool fica
//! `Desligado` e a descricao diz o motivo real, em vez de anunciar "no host do
//! pod" (SANDBOX-11/13).

use garraia_agents::sandbox::{SandboxBackend, SandboxPolicy};
use garraia_config::ExecutionProfile;
use tracing::{info, warn};

/// Nome da tool no registry.
const BASH: &str = "bash";

/// Nome da tool `run_tests` no registry.
pub const RUN_TESTS: &str = "run_tests";

/// As tools que executam codigo controlado pelo repositorio no processo que
/// as roda. Todas passam por [`decidir_exposicao_de`] nas superficies sem
/// humano no laco.
pub const TOOLS_QUE_EXECUTAM_CODIGO_DO_REPO: &[&str] = &[BASH, RUN_TESTS];

/// Destas, as que o sandbox sabe envolver hoje. Uma tool fora desta lista
/// nunca e `Sandbox`: em `standard` ela fica `Desligado`. O `run_tests`
/// entrou com a #1225 S2 (`sandbox_spawn::executar`).
const SANDBOXAVEIS: &[&str] = &[BASH, RUN_TESTS];

/// Por que a tool ficou fora do registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotivoDoBashDesligado {
    /// `agent.sandbox.mode = off` (o default).
    SandboxDesligado,
    /// `mode = all` com a tool em `agent.sandbox.elevated`.
    BashElevado,
    /// `mode = allowlist` sem a tool em `sandboxed_tools`.
    BashForaDaAllowlist,
    /// A tool ainda nao passa pelo sandbox (roda sempre no host).
    ToolSemSandbox,
    /// Sandbox ligado sem `agent.sandbox.backend`.
    SemBackend,
    /// `backend = ssh`: execucao remota, nao isolamento.
    BackendSsh,
    /// `docker`/`podman` configurado e o binario nao existe no host.
    BackendIndisponivel,
    /// O wrap so e suportado em unix (#1225 F2).
    PlataformaNaoUnix,
    /// `agent.bash_allowlist` declarada sem sandbox: a allowlist nao e
    /// isolamento e nao registra a tool no host.
    AllowlistNaoAbreOHost,
    /// `execution.profile = isolated-pod` declarado num processo que alcanca
    /// um grupo privilegiado ou um socket de engine gravavel.
    PodComPrivilegioDeHost,
}

impl MotivoDoBashDesligado {
    /// Frase curta, sem valor de config nenhum (nada de host, imagem, path).
    pub fn descricao(self) -> &'static str {
        match self {
            Self::SandboxDesligado => "agent.sandbox.mode = off",
            Self::BashElevado => "a tool esta em agent.sandbox.elevated",
            Self::BashForaDaAllowlist => {
                "agent.sandbox.mode = allowlist sem a tool em sandboxed_tools"
            }
            Self::ToolSemSandbox => "a tool ainda nao passa pelo sandbox (rodaria no host)",
            Self::SemBackend => "agent.sandbox sem backend",
            Self::BackendSsh => "agent.sandbox.backend = ssh e execucao remota, nao isolamento",
            Self::BackendIndisponivel => {
                "o isolamento do backend (docker/podman) nao passou na verificacao: runtime \
                 ausente ou rootful, imagem ausente, ou container de sonda reprovado"
            }
            Self::AllowlistNaoAbreOHost => {
                "agent.bash_allowlist nao e isolamento e nao liga a tool no host"
            }
            Self::PodComPrivilegioDeHost => {
                "execution.profile = isolated-pod declarado, mas o processo alcanca um grupo \
                 privilegiado ou um socket de engine de container"
            }
            Self::PlataformaNaoUnix => "sandbox so e suportado em unix",
        }
    }
}

/// O desfecho para a tool `bash` numa superficie sem humano no laco.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExposicaoDoBash {
    /// Registrada; todo comando dentro do container do `backend`.
    Sandbox {
        /// `Docker` ou `Podman` — nunca `Ssh`.
        backend: SandboxBackend,
    },
    /// Registrada no host do pod (`execution.profile = isolated-pod`).
    HostDoPod,
    /// Nao registrada.
    Desligado {
        /// O primeiro motivo que impediu o caso `Sandbox`.
        motivo: MotivoDoBashDesligado,
    },
}

/// O passo acionavel quando o `bash` esta desligado. Sem valor de config.
pub const COMO_LIGAR_O_BASH: &str = "para ter bash: agent.sandbox { mode: all, backend: docker } \
     (ou docker rootless) com a imagem ja baixada; ou execution.profile = isolated-pod se este \
     processo roda mesmo num pod descartavel. agent.bash_allowlist sozinha nao liga o bash";

/// O passo acionavel para uma tool de [`TOOLS_QUE_EXECUTAM_CODIGO_DO_REPO`]
/// desligada. Sem valor de config.
pub fn como_ligar(tool: &str) -> String {
    if tool == BASH {
        return COMO_LIGAR_O_BASH.to_string();
    }
    format!(
        "para ter {tool}: execution.profile = isolated-pod se este processo roda mesmo num pod \
         descartavel; em standard {tool} so existe dentro de um sandbox docker/podman (#1272)"
    )
}

impl ExposicaoDoBash {
    /// A tool entra no registry?
    pub fn registra(&self) -> bool {
        !matches!(self, Self::Desligado { .. })
    }

    /// A tool `bash` entra no registry? (Mesmo que [`Self::registra`].)
    pub fn registra_bash(&self) -> bool {
        self.registra()
    }

    /// Uma linha para humano (log, diagnostico, system prompt) sobre o
    /// `bash`. Sem valor de config: nem imagem, nem host, nem caminho.
    pub fn descricao(&self) -> String {
        self.descricao_de(BASH)
    }

    /// [`Self::descricao`] para a tool `tool` (um nome fixo do codigo).
    pub fn descricao_de(&self, tool: &str) -> String {
        match self {
            Self::Sandbox { backend } => format!(
                "{tool} ligado, cada execucao dentro de um container {} (agent.sandbox)",
                backend.binary()
            ),
            Self::HostDoPod => format!(
                "{tool} ligado no host do pod (execution.profile = isolated-pod); denylist e \
                 tier arriscado continuam valendo"
            ),
            Self::Desligado { motivo } => format!(
                "{tool} DESLIGADO (sem sandbox docker/podman utilizavel): {}",
                motivo.descricao()
            ),
        }
    }
}

/// A decisao do `bash`, pura: perfil, policy, plataforma e disponibilidade
/// injetados.
pub fn decidir_exposicao_do_bash(
    perfil: ExecutionProfile,
    policy: &SandboxPolicy,
    alvo_unix: bool,
    disponivel: impl Fn(&SandboxBackend) -> bool,
    allowlist_ativa: bool,
) -> ExposicaoDoBash {
    decidir_exposicao_de(BASH, perfil, policy, alvo_unix, disponivel, allowlist_ativa)
}

/// A mesma decisao para qualquer tool de
/// [`TOOLS_QUE_EXECUTAM_CODIGO_DO_REPO`].
///
/// `HostDoPod` so quando o perfil e `isolated-pod` **e** a policy nao exige
/// sandbox para a tool: exigido e inutilizavel, o wrap recusaria tudo, entao
/// e `Desligado` com o motivo real.
pub fn decidir_exposicao_de(
    tool: &str,
    perfil: ExecutionProfile,
    policy: &SandboxPolicy,
    alvo_unix: bool,
    disponivel: impl Fn(&SandboxBackend) -> bool,
    allowlist_bash: bool,
) -> ExposicaoDoBash {
    let sandbox = if SANDBOXAVEIS.contains(&tool) {
        motivo_sem_sandbox(tool, policy, alvo_unix, &disponivel)
    } else {
        Err(MotivoDoBashDesligado::ToolSemSandbox)
    };
    match sandbox {
        Ok(backend) => ExposicaoDoBash::Sandbox { backend },
        // O sandbox utilizavel sempre vence: se existe, a tool roda dentro
        // dele, com ou sem allowlist declarada.
        Err(_) if perfil.is_isolated_pod() && !policy.requires_sandbox(tool) => {
            ExposicaoDoBash::HostDoPod
        }
        // A allowlist nunca abre o host: sem sandbox exigido ela so muda o
        // motivo, para o operador saber por que a lista dele nao deu shell.
        Err(_) if tool == BASH && allowlist_bash && !policy.requires_sandbox(tool) => {
            ExposicaoDoBash::Desligado {
                motivo: MotivoDoBashDesligado::AllowlistNaoAbreOHost,
            }
        }
        Err(motivo) => ExposicaoDoBash::Desligado { motivo },
    }
}

/// `Ok(backend)` quando o sandbox de `tool` e utilizavel; senao o motivo.
fn motivo_sem_sandbox(
    tool: &str,
    policy: &SandboxPolicy,
    alvo_unix: bool,
    disponivel: &impl Fn(&SandboxBackend) -> bool,
) -> Result<SandboxBackend, MotivoDoBashDesligado> {
    use garraia_agents::SandboxMode;
    if !policy.requires_sandbox(tool) {
        return Err(match policy.mode {
            SandboxMode::Off => MotivoDoBashDesligado::SandboxDesligado,
            SandboxMode::All => MotivoDoBashDesligado::BashElevado,
            SandboxMode::Allowlist => MotivoDoBashDesligado::BashForaDaAllowlist,
        });
    }
    let backend = policy
        .backend
        .as_ref()
        .ok_or(MotivoDoBashDesligado::SemBackend)?;
    if matches!(backend, SandboxBackend::Ssh(_)) {
        return Err(MotivoDoBashDesligado::BackendSsh);
    }
    if !alvo_unix {
        return Err(MotivoDoBashDesligado::PlataformaNaoUnix);
    }
    if !disponivel(backend) {
        return Err(MotivoDoBashDesligado::BackendIndisponivel);
    }
    Ok(backend.clone())
}

/// A decisao com as sondas reais. Unico lugar em que uma superficie descobre
/// se pode registrar uma tool que executa codigo:
///
/// - `Sandbox` so depois de [`garraia_agents::isolamento::verificar_isolamento`]
///   aprovar a policy por efeito (nao basta o binario existir);
/// - `HostDoPod` so quando o processo nao alcanca grupo privilegiado nem
///   socket de engine ([`garraia_agents::isolamento::privilegios_de_host`]).
fn exposicao_real(
    tool: &str,
    perfil: ExecutionProfile,
    policy: &SandboxPolicy,
    allowlist_bash: bool,
) -> ExposicaoDoBash {
    use garraia_agents::isolamento::{privilegios_de_host, verificar_isolamento};
    let falha = std::cell::RefCell::new(None);
    let exposicao = decidir_exposicao_de(
        tool,
        perfil,
        policy,
        cfg!(unix),
        |_| match verificar_isolamento(policy, tool) {
            Ok(_) => true,
            Err(f) => {
                *falha.borrow_mut() = Some(f);
                false
            }
        },
        allowlist_bash,
    );
    if let Some(f) = falha.borrow().as_ref() {
        warn!(
            tool,
            motivo = f.descricao(),
            "isolamento reprovado: a tool nao sera registrada"
        );
    }
    if exposicao == ExposicaoDoBash::HostDoPod {
        let achados = privilegios_de_host();
        if !achados.is_empty() {
            warn!(
                tool,
                achados = achados.join(", "),
                "isolated-pod declarado num processo com privilegio de host: a tool nao sera registrada"
            );
            return ExposicaoDoBash::Desligado {
                motivo: MotivoDoBashDesligado::PodComPrivilegioDeHost,
            };
        }
    }
    exposicao
}

/// [`decidir_exposicao_do_bash`] com a plataforma e as sondas reais.
pub fn exposicao_do_bash(
    perfil: ExecutionProfile,
    policy: &SandboxPolicy,
    allowlist_ativa: bool,
) -> ExposicaoDoBash {
    exposicao_real(BASH, perfil, policy, allowlist_ativa)
}

/// [`decidir_exposicao_de`] com a plataforma e as sondas reais.
pub fn exposicao_de(
    tool: &str,
    perfil: ExecutionProfile,
    policy: &SandboxPolicy,
) -> ExposicaoDoBash {
    exposicao_real(tool, perfil, policy, false)
}

/// Anuncia a decisao do `bash` uma vez por subida. `Desligado` e o unico
/// `warn!`, e ele diz por que e como ligar. `superficie` e um nome fixo do
/// codigo (`"gateway"`, `"mcp-server"`), nunca entrada de usuario.
pub fn anuncia_exposicao_do_bash(superficie: &'static str, exposicao: &ExposicaoDoBash) {
    anuncia_exposicao_de(superficie, BASH, exposicao);
}

/// [`anuncia_exposicao_do_bash`] para qualquer tool (nome fixo do codigo).
pub fn anuncia_exposicao_de(superficie: &'static str, tool: &str, exposicao: &ExposicaoDoBash) {
    match exposicao {
        ExposicaoDoBash::Desligado { .. } => warn!(
            superficie,
            "{}; a tool {tool} NAO foi registrada. {}",
            exposicao.descricao_de(tool),
            como_ligar(tool)
        ),
        _ => info!(superficie, "{}", exposicao.descricao_de(tool)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use garraia_agents::SandboxMode;

    fn policy(mode: SandboxMode, backend: Option<SandboxBackend>) -> SandboxPolicy {
        SandboxPolicy {
            mode,
            backend,
            ..SandboxPolicy::default()
        }
    }

    const STD: ExecutionProfile = ExecutionProfile::Standard;
    const POD: ExecutionProfile = ExecutionProfile::IsolatedPod;

    fn sim(_: &SandboxBackend) -> bool {
        true
    }
    fn nao(_: &SandboxBackend) -> bool {
        false
    }

    fn desligado(m: MotivoDoBashDesligado) -> ExposicaoDoBash {
        ExposicaoDoBash::Desligado { motivo: m }
    }

    #[test]
    fn standard_sem_sandbox_desliga_o_bash() {
        let e = decidir_exposicao_do_bash(STD, &SandboxPolicy::default(), true, sim, false);
        assert_eq!(e, desligado(MotivoDoBashDesligado::SandboxDesligado));
        assert!(!e.registra_bash());
    }

    #[test]
    fn standard_com_ssh_desliga_mesmo_com_as_flags_reconhecidas() {
        let mut p = policy(SandboxMode::All, Some(SandboxBackend::Ssh("box".into())));
        p.network_disabled = false;
        p.mount_workdir = false;
        assert_eq!(
            decidir_exposicao_do_bash(STD, &p, true, sim, false),
            desligado(MotivoDoBashDesligado::BackendSsh)
        );
    }

    #[test]
    fn standard_com_bash_elevado_desliga() {
        let mut p = policy(SandboxMode::All, Some(SandboxBackend::Docker));
        p.elevated = vec!["bash".into()];
        assert_eq!(
            decidir_exposicao_do_bash(STD, &p, true, sim, false),
            desligado(MotivoDoBashDesligado::BashElevado)
        );
    }

    #[test]
    fn standard_com_allowlist_sem_bash_desliga() {
        let mut p = policy(SandboxMode::Allowlist, Some(SandboxBackend::Docker));
        p.sandboxed_tools = vec!["web_fetch".into()];
        assert_eq!(
            decidir_exposicao_do_bash(STD, &p, true, sim, false),
            desligado(MotivoDoBashDesligado::BashForaDaAllowlist)
        );
        p.sandboxed_tools = vec!["bash".into()];
        assert_eq!(
            decidir_exposicao_do_bash(STD, &p, true, sim, false),
            ExposicaoDoBash::Sandbox {
                backend: SandboxBackend::Docker
            }
        );
    }

    #[test]
    fn standard_sem_backend_desliga() {
        let p = policy(SandboxMode::All, None);
        assert_eq!(
            decidir_exposicao_do_bash(STD, &p, true, sim, false),
            desligado(MotivoDoBashDesligado::SemBackend)
        );
    }

    #[test]
    fn standard_com_binario_ausente_desliga() {
        let p = policy(SandboxMode::All, Some(SandboxBackend::Docker));
        assert_eq!(
            decidir_exposicao_do_bash(STD, &p, true, nao, false),
            desligado(MotivoDoBashDesligado::BackendIndisponivel)
        );
    }

    #[test]
    fn standard_fora_de_unix_desliga() {
        let p = policy(SandboxMode::All, Some(SandboxBackend::Docker));
        assert_eq!(
            decidir_exposicao_do_bash(STD, &p, false, sim, false),
            desligado(MotivoDoBashDesligado::PlataformaNaoUnix)
        );
    }

    #[test]
    fn standard_com_docker_ou_podman_disponivel_sandboxa() {
        for b in [SandboxBackend::Docker, SandboxBackend::Podman] {
            let p = policy(SandboxMode::All, Some(b.clone()));
            let e = decidir_exposicao_do_bash(STD, &p, true, sim, false);
            assert_eq!(e, ExposicaoDoBash::Sandbox { backend: b });
            assert!(e.registra_bash());
        }
    }

    #[test]
    fn isolated_pod_sem_sandbox_roda_no_host_do_pod() {
        let e = decidir_exposicao_do_bash(POD, &SandboxPolicy::default(), true, sim, false);
        assert_eq!(e, ExposicaoDoBash::HostDoPod);
        assert!(e.registra_bash());
        // bash fora do sandbox por escolha do operador: host do pod.
        let mut elevado = policy(SandboxMode::All, Some(SandboxBackend::Docker));
        elevado.elevated = vec!["bash".into()];
        assert_eq!(
            decidir_exposicao_do_bash(POD, &elevado, true, nao, false),
            ExposicaoDoBash::HostDoPod
        );
    }

    /// SANDBOX-11/13: em `isolated-pod` com sandbox EXIGIDO e inutilizavel
    /// (ssh, sem backend, binario ausente) o wrap recusaria todo comando ou
    /// o mandaria para outra maquina. A exposicao diz isso — `Desligado` com
    /// o motivo real —, nunca "no host do pod".
    #[test]
    fn isolated_pod_com_sandbox_exigido_e_inutilizavel_nao_diz_host_do_pod() {
        let ssh = policy(SandboxMode::All, Some(SandboxBackend::Ssh("b".into())));
        assert_eq!(
            decidir_exposicao_do_bash(POD, &ssh, true, sim, false),
            desligado(MotivoDoBashDesligado::BackendSsh)
        );
        assert_eq!(
            decidir_exposicao_do_bash(POD, &policy(SandboxMode::All, None), true, sim, false),
            desligado(MotivoDoBashDesligado::SemBackend)
        );
        let e = decidir_exposicao_do_bash(
            POD,
            &policy(SandboxMode::All, Some(SandboxBackend::Docker)),
            true,
            nao,
            false,
        );
        assert_eq!(e, desligado(MotivoDoBashDesligado::BackendIndisponivel));
        assert!(!e.descricao().contains("host do pod"), "{}", e.descricao());
    }

    /// SANDBOX-1: `run_tests` executa codigo do repositorio (`scripts.test`,
    /// `build.rs`, `conftest.py`) e segue a mesma regra do `bash`: em
    /// `standard` so dentro de um sandbox docker/podman utilizavel (#1225 S2);
    /// em `isolated-pod` sem sandbox exigido roda no pod.
    #[test]
    fn run_tests_segue_a_regra_do_bash() {
        assert!(TOOLS_QUE_EXECUTAM_CODIGO_DO_REPO.contains(&RUN_TESTS));
        let docker = policy(SandboxMode::All, Some(SandboxBackend::Docker));
        assert!(
            !decidir_exposicao_de(RUN_TESTS, STD, &SandboxPolicy::default(), true, sim, false)
                .registra()
        );
        assert_eq!(
            decidir_exposicao_de(RUN_TESTS, STD, &docker, true, sim, false),
            ExposicaoDoBash::Sandbox {
                backend: SandboxBackend::Docker
            }
        );
        // Binario ausente, ou `run_tests` elevado com o bash sandboxado: fora.
        assert!(!decidir_exposicao_de(RUN_TESTS, STD, &docker, true, nao, false).registra());
        let mut elevado = docker.clone();
        elevado.elevated = vec![RUN_TESTS.into()];
        assert!(!decidir_exposicao_de(RUN_TESTS, STD, &elevado, true, sim, false).registra());
        assert!(decidir_exposicao_do_bash(STD, &elevado, true, sim, false).registra());
        // Allowlist so com bash: bash no container, run_tests fora.
        let mut so_bash = policy(SandboxMode::Allowlist, Some(SandboxBackend::Docker));
        so_bash.sandboxed_tools = vec!["bash".into()];
        assert!(!decidir_exposicao_de(RUN_TESTS, STD, &so_bash, true, sim, false).registra());
        assert_eq!(
            decidir_exposicao_de(RUN_TESTS, POD, &SandboxPolicy::default(), true, sim, false),
            ExposicaoDoBash::HostDoPod
        );
        // Exigido e impossivel de honrar: desligado tambem no pod.
        assert!(!decidir_exposicao_de(RUN_TESTS, POD, &docker, true, nao, false).registra());
        let d = decidir_exposicao_de(RUN_TESTS, STD, &SandboxPolicy::default(), true, sim, false)
            .descricao_de(RUN_TESTS);
        assert!(d.starts_with("run_tests DESLIGADO"), "{d}");
        assert!(como_ligar(RUN_TESTS).contains("isolated-pod"));
    }

    #[test]
    fn isolated_pod_com_docker_disponivel_continua_sandboxado() {
        let p = policy(SandboxMode::All, Some(SandboxBackend::Docker));
        assert_eq!(
            decidir_exposicao_do_bash(POD, &p, true, sim, false),
            ExposicaoDoBash::Sandbox {
                backend: SandboxBackend::Docker
            }
        );
    }

    #[test]
    fn descricao_e_passo_nao_carregam_valor_de_config() {
        let mut p = policy(
            SandboxMode::All,
            Some(SandboxBackend::Ssh("host-secreto".into())),
        );
        p.image = "imagem-secreta".into();
        let e = decidir_exposicao_do_bash(STD, &p, true, sim, false);
        let texto = format!("{} {COMO_LIGAR_O_BASH}", e.descricao());
        assert!(!texto.contains("host-secreto") && !texto.contains("imagem-secreta"));
        assert!(COMO_LIGAR_O_BASH.contains("agent.sandbox"));
        assert!(COMO_LIGAR_O_BASH.contains("execution.profile = isolated-pod"));
    }

    /// ADR 0024: o perfil nunca e inferido de marcador de container. A
    /// varredura roda so sobre a metade de producao deste arquivo.
    #[test]
    fn modulo_nao_infere_nada_de_container() {
        let fonte = include_str!("exposicao_do_bash.rs");
        let producao = fonte.split("#[cfg(test)]").next().unwrap_or(fonte);
        for proibido in [
            concat!("/.docker", "env"),
            concat!("cgr", "oup"),
            concat!("KUBERNETES_", "SERVICE_HOST"),
            concat!("/run/.contain", "erenv"),
            concat!("contain", "er="),
        ] {
            assert!(
                !producao.contains(proibido),
                "exposicao_do_bash.rs nao pode olhar `{proibido}`"
            );
        }
    }

    /// `agent.bash_allowlist` declarada com sandbox off NAO registra o `bash`
    /// no host: a allowlist nao e isolamento.
    #[test]
    fn standard_com_allowlist_declarada_nao_registra_bash_no_host() {
        let e = decidir_exposicao_do_bash(STD, &SandboxPolicy::default(), true, sim, true);
        assert_eq!(e, desligado(MotivoDoBashDesligado::AllowlistNaoAbreOHost));
        assert!(!e.registra_bash());
        let d = e.descricao();
        assert!(
            d.contains("DESLIGADO") && d.contains("nao e isolamento"),
            "{d}"
        );
    }

    /// Nenhuma combinacao de policy, plataforma, sonda e allowlist em
    /// `standard` termina com a tool registrada fora de um sandbox.
    #[test]
    fn em_standard_so_existe_sandbox_ou_desligado() {
        let backends = [
            None,
            Some(SandboxBackend::Docker),
            Some(SandboxBackend::Podman),
            Some(SandboxBackend::Ssh("caixa".into())),
        ];
        for tool in TOOLS_QUE_EXECUTAM_CODIGO_DO_REPO {
            for mode in [SandboxMode::Off, SandboxMode::All, SandboxMode::Allowlist] {
                for backend in backends.clone() {
                    for elevada in [false, true] {
                        for unix in [false, true] {
                            for verificado in [false, true] {
                                for allowlist in [false, true] {
                                    let mut p = policy(mode.clone(), backend.clone());
                                    if elevada {
                                        p.elevated = vec![(*tool).to_string()];
                                    }
                                    let e = decidir_exposicao_de(
                                        tool,
                                        STD,
                                        &p,
                                        unix,
                                        |_| verificado,
                                        allowlist,
                                    );
                                    match e {
                                        ExposicaoDoBash::Desligado { .. } => {}
                                        ExposicaoDoBash::Sandbox { ref backend } => {
                                            assert!(verificado && unix, "{p:?}");
                                            assert!(p.requires_sandbox(tool), "{p:?}");
                                            assert!(
                                                !matches!(backend, SandboxBackend::Ssh(_)),
                                                "{p:?}"
                                            );
                                        }
                                        ExposicaoDoBash::HostDoPod => {
                                            panic!("host em standard: {p:?}")
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    /// O sandbox utilizavel vence da allowlist: com os dois ligados, a tool
    /// roda dentro do container, nunca no host.
    #[test]
    fn sandbox_disponivel_vence_da_allowlist() {
        let p = policy(SandboxMode::All, Some(SandboxBackend::Docker));
        assert_eq!(
            decidir_exposicao_do_bash(STD, &p, true, sim, true),
            ExposicaoDoBash::Sandbox {
                backend: SandboxBackend::Docker
            }
        );
    }

    /// Sandbox EXIGIDO e inutilizavel nao vira host so porque ha allowlist:
    /// o operador pediu container, entao segue desligado (fail-closed).
    #[test]
    fn sandbox_exigido_e_quebrado_nao_cai_para_allowlist() {
        let p = policy(SandboxMode::All, Some(SandboxBackend::Docker));
        assert_eq!(
            decidir_exposicao_do_bash(STD, &p, true, nao, true),
            desligado(MotivoDoBashDesligado::BackendIndisponivel)
        );
    }

    /// Allowlist vazia (default) nunca liga a variante: comportamento atual
    /// preservado — `Desligado`.
    #[test]
    fn allowlist_vazia_nao_registra_nada() {
        let e = decidir_exposicao_do_bash(STD, &SandboxPolicy::default(), true, sim, false);
        assert_eq!(e, desligado(MotivoDoBashDesligado::SandboxDesligado));
        assert!(!e.registra_bash());
    }

    /// `run_tests` NUNCA entra pela allowlist: ela executa codigo do
    /// repositorio (`build.rs`, `conftest.py`) — sem sandbox utilizavel e sem
    /// `isolated-pod`, fica desligada mesmo com allowlist declarada.
    #[test]
    fn run_tests_nao_pega_host_com_allowlist() {
        assert_eq!(
            decidir_exposicao_de(RUN_TESTS, STD, &SandboxPolicy::default(), true, sim, true),
            desligado(MotivoDoBashDesligado::SandboxDesligado)
        );
    }

    /// `isolated-pod` sem sandbox exigido segue `HostDoPod` — a allowlist nao
    /// muda esse desfecho.
    #[test]
    fn isolated_pod_mantem_host_do_pod_com_allowlist() {
        assert_eq!(
            decidir_exposicao_do_bash(POD, &SandboxPolicy::default(), true, sim, true),
            ExposicaoDoBash::HostDoPod
        );
    }

    /// `COMO_LIGAR_O_BASH` diz que a allowlist sozinha nao liga o bash.
    #[test]
    fn como_ligar_diz_que_allowlist_nao_basta() {
        assert!(COMO_LIGAR_O_BASH.contains("agent.bash_allowlist sozinha nao liga"));
        assert!(COMO_LIGAR_O_BASH.contains("rootless"));
    }
}
