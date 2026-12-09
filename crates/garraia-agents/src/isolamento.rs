//! Verificacao EFETIVA do isolamento antes de registrar uma tool que executa
//! codigo (`bash`, `run_tests`).
//!
//! `agent.sandbox` declarado nao prova nada: o binario pode nao existir, o
//! daemon pode ser rootful (quem fala com ele manda no host), a imagem pode
//! nao estar na maquina, o `containers.conf` pode montar volumes por conta
//! propria. Aqui a policy so vale depois de um container de sonda, montado
//! pela MESMA funcao que monta os comandos de verdade
//! ([`SandboxPolicy::wrap_command_nomeado`]), rodar e mostrar por efeito que:
//!
//! - o container sobe com a imagem local (sem `pull`);
//! - um arquivo do host fora do diretorio de trabalho nao aparece la dentro;
//! - escrever fora do diretorio de trabalho nao chega ao host;
//! - os unicos mounts sao os do runtime e o diretorio de trabalho;
//! - nenhum socket de engine de container esta ao alcance;
//! - nao ha interface de rede alem de `lo`;
//! - o processo nao tem capability e nao pode ganhar privilegio.
//!
//! Qualquer falha e recusa ([`FalhaDeIsolamento`]): nao existe caminho deste
//! modulo que termine em execucao no host. A verificacao vale por
//! [`VALIDADE`] para a mesma policy; cada comando continua passando pelo
//! wrap, que recusa sozinho se o runtime sumir depois.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::sandbox::{SandboxBackend, SandboxPolicy};

/// Por quanto tempo uma verificacao aprovada vale para a mesma policy.
pub const VALIDADE: Duration = Duration::from_secs(300);

/// Teto da sonda (subir o container e rodar o script).
const TETO_DA_SONDA: Duration = Duration::from_secs(60);

/// Tools que executam codigo escolhido pelo modelo ou pelo repositorio.
/// Nenhuma superficie as registra sem passar por [`verificar_isolamento`]
/// (ou pelo perfil `isolated-pod` coerente, ver [`privilegios_de_host`]).
pub const TOOLS_QUE_EXECUTAM_CODIGO: &[&str] = &["bash", "run_tests"];

/// `true` para as tools de [`TOOLS_QUE_EXECUTAM_CODIGO`].
pub fn executa_codigo(tool: &str) -> bool {
    TOOLS_QUE_EXECUTAM_CODIGO.contains(&tool)
}

/// Por que o isolamento nao foi aceito. Nenhuma variante carrega valor de
/// config (imagem, caminho, host): o texto vai para log e para o modelo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FalhaDeIsolamento {
    /// A policy nao manda esta tool para o sandbox.
    SandboxNaoExigido,
    /// Sandbox ligado sem backend.
    SemBackend,
    /// `ssh` (execucao remota) nao e isolamento.
    BackendNaoIsola,
    /// O wrap so existe em unix.
    PlataformaNaoUnix,
    /// `network_disabled = false`: o container falaria com a rede.
    RedeLigada,
    /// O binario do runtime nao existe.
    RuntimeAusente,
    /// Nao deu para perguntar ao runtime se ele e rootless.
    RuntimeNaoRespondeu,
    /// Runtime rootful: quem fala com o daemon tem root no host.
    RuntimeComRoot,
    /// A imagem nao esta na maquina (a sonda nao faz `pull`).
    ImagemAusente,
    /// A linha do container nao pode ser montada (mount invalido, imagem
    /// com `-`, ...).
    PolicyNaoAplicavel,
    /// O container nao subiu ou nao terminou no prazo.
    ContainerNaoSubiu,
    /// O container subiu e a sonda achou algo que nao devia existir.
    SondaReprovada(&'static str),
}

impl FalhaDeIsolamento {
    /// Frase curta e fixa.
    pub fn descricao(&self) -> &'static str {
        match self {
            Self::SandboxNaoExigido => "agent.sandbox nao exige sandbox para a tool",
            Self::SemBackend => "agent.sandbox sem backend",
            Self::BackendNaoIsola => "backend ssh e execucao remota, nao isolamento",
            Self::PlataformaNaoUnix => "sandbox so e suportado em unix",
            Self::RedeLigada => "agent.sandbox.network_disabled = false",
            Self::RuntimeAusente => "o binario do runtime de container nao existe",
            Self::RuntimeNaoRespondeu => "o runtime de container nao respondeu a `info`",
            Self::RuntimeComRoot => {
                "o runtime de container e rootful (use podman rootless ou docker rootless)"
            }
            Self::ImagemAusente => "a imagem do sandbox nao esta na maquina (a sonda nao baixa)",
            Self::PolicyNaoAplicavel => "a linha do container nao pode ser montada",
            Self::ContainerNaoSubiu => "o container de sonda nao subiu ou estourou o prazo",
            Self::SondaReprovada(o_que) => o_que,
        }
    }
}

impl std::fmt::Display for FalhaDeIsolamento {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.descricao())
    }
}

/// Prova de que a sonda passou para esta policy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IsolamentoVerificado {
    /// `Docker` ou `Podman`, sempre rootless.
    pub backend: SandboxBackend,
}

/// O que a verificacao pergunta ao host. Trait para os testes provarem cada
/// recusa sem depender do que a maquina tem instalado.
pub trait Sondas {
    /// O binario do runtime existe?
    fn runtime_existe(&self, backend: &SandboxBackend) -> bool;
    /// O runtime e rootless? `None` = nao respondeu.
    fn rootless(&self, backend: &SandboxBackend) -> Option<bool>;
    /// A imagem esta na maquina?
    fn imagem_local(&self, backend: &SandboxBackend, imagem: &str) -> bool;
    /// Roda a linha no shell do host. `None` = nao subiu, saiu com erro ou
    /// estourou o prazo. `Some(stdout)` = terminou com status 0.
    fn roda(&self, linha: &str, container: Option<&(String, String)>) -> Option<String>;
}

/// As sondas reais.
pub struct SondasDoHost;

fn saida_de(programa: &str, args: &[&str], teto: Duration) -> Option<(bool, String)> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    let mut filho = Command::new(programa)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut stdout = filho.stdout.take()?;
    // Le em outra thread: um filho que enche o pipe nao pode travar a espera.
    let leitor = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = stdout.read_to_string(&mut s);
        s
    });
    let fim = Instant::now() + teto;
    let status = loop {
        match filho.try_wait() {
            Ok(Some(st)) => break Some(st),
            Ok(None) if Instant::now() < fim => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = filho.kill();
                let _ = filho.wait();
                break None;
            }
        }
    };
    let saida = leitor.join().unwrap_or_default();
    status.map(|st| (st.success(), saida))
}

impl Sondas for SondasDoHost {
    fn runtime_existe(&self, backend: &SandboxBackend) -> bool {
        backend.is_available()
    }

    fn rootless(&self, backend: &SandboxBackend) -> Option<bool> {
        let teto = Duration::from_secs(20);
        match backend {
            SandboxBackend::Podman => {
                let (ok, s) = saida_de(
                    "podman",
                    &["info", "--format", "{{.Host.Security.Rootless}}"],
                    teto,
                )?;
                ok.then(|| s.trim() == "true")
            }
            SandboxBackend::Docker => {
                let (ok, s) = saida_de(
                    "docker",
                    &["info", "--format", "{{json .SecurityOptions}}"],
                    teto,
                )?;
                ok.then(|| s.contains("rootless"))
            }
            SandboxBackend::Ssh(_) => Some(false),
        }
    }

    fn imagem_local(&self, backend: &SandboxBackend, imagem: &str) -> bool {
        // A imagem e um argv, nao texto de shell; `--` impede que vire opcao.
        saida_de(
            backend.binary(),
            &["image", "inspect", "--format", "ok", "--", imagem],
            Duration::from_secs(20),
        )
        .is_some_and(|(ok, _)| ok)
    }

    fn roda(&self, linha: &str, container: Option<&(String, String)>) -> Option<String> {
        let r = saida_de("sh", &["-c", linha], TETO_DA_SONDA);
        if r.is_none()
            && let Some((runtime, nome)) = container
        {
            // Matar o cliente nao mata o container.
            let _ = saida_de(runtime, &["rm", "-f", nome], Duration::from_secs(20));
        }
        r.and_then(|(ok, s)| ok.then_some(s))
    }
}

/// Mount points que o runtime cria sozinho. Qualquer outro, fora o diretorio
/// de trabalho, e mount nao autorizado.
fn mount_do_runtime(ponto: &str) -> bool {
    const EXATOS: &[&str] = &[
        "/",
        "/etc/hosts",
        "/etc/hostname",
        "/etc/resolv.conf",
        "/run/.containerenv",
    ];
    const ARVORES: &[&str] = &["/proc", "/dev", "/sys"];
    EXATOS.contains(&ponto)
        || ARVORES
            .iter()
            .any(|a| ponto == *a || ponto.starts_with(&format!("{a}/")))
}

/// Sockets de engine que nunca podem existir dentro do sandbox.
const SOCKETS_DE_ENGINE: &[&str] = &[
    "/var/run/docker.sock",
    "/run/docker.sock",
    "/run/podman/podman.sock",
    "/run/containerd/containerd.sock",
    "/run/crio/crio.sock",
];

fn script_da_sonda(nonce: &str, canario: &Path, fuga: &Path, com_mount: bool) -> String {
    let q = |p: &Path| crate::sandbox::sh_quote(&p.to_string_lossy());
    let mut s = format!(
        "echo nonce={nonce}; [ -e {} ] && echo canario=visivel; ",
        q(canario)
    );
    s.push_str("for p in");
    for p in SOCKETS_DE_ENGINE {
        s.push_str(&format!(" {p}"));
    }
    s.push_str(
        " /run/user/*/podman/podman.sock /run/user/*/docker.sock; \
         do [ -e \"$p\" ] && echo \"sock=$p\"; done; ",
    );
    s.push_str(
        "while read -r _ _ _ _ ponto _; do echo \"mnt=$ponto\"; done < /proc/self/mountinfo; \
         for n in /sys/class/net/*; do echo \"net=${n##*/}\"; done; \
         grep -E '^(CapEff|NoNewPrivs):' /proc/self/status | tr -d '\\t '; ",
    );
    s.push_str(&format!(
        "(mkdir -p {} && echo x > {}) 2>/dev/null; ",
        q(fuga.parent().unwrap_or(Path::new("/"))),
        q(fuga)
    ));
    if com_mount {
        s.push_str("echo ok > .garra-sonda-ok; ");
    }
    s.push_str("echo fim=1");
    s
}

fn julga_saida(saida: &str, nonce: &str, workdir: Option<&str>) -> Result<(), FalhaDeIsolamento> {
    use FalhaDeIsolamento::SondaReprovada as R;
    let linhas: Vec<&str> = saida.lines().map(str::trim).collect();
    let tem = |l: &str| linhas.contains(&l);
    if !tem(&format!("nonce={nonce}")) || !tem("fim=1") {
        return Err(FalhaDeIsolamento::ContainerNaoSubiu);
    }
    if tem("canario=visivel") {
        return Err(R(
            "um arquivo do host fora do diretorio de trabalho aparece no sandbox",
        ));
    }
    if linhas.iter().any(|l| l.starts_with("sock=")) {
        return Err(R(
            "um socket de engine de container esta ao alcance do sandbox",
        ));
    }
    let mut viu_mount = false;
    for ponto in linhas.iter().filter_map(|l| l.strip_prefix("mnt=")) {
        viu_mount = true;
        if !mount_do_runtime(ponto) && Some(ponto) != workdir {
            return Err(R("o sandbox tem um mount alem do diretorio de trabalho"));
        }
    }
    if !viu_mount {
        return Err(R("a sonda nao conseguiu listar os mounts do sandbox"));
    }
    let redes: Vec<&str> = linhas
        .iter()
        .filter_map(|l| l.strip_prefix("net="))
        .collect();
    if redes.iter().any(|n| *n != "lo" && *n != "*") {
        return Err(R("o sandbox tem interface de rede alem de lo"));
    }
    let cap = linhas.iter().find_map(|l| l.strip_prefix("CapEff:"));
    if !cap.is_some_and(|c| !c.is_empty() && c.chars().all(|ch| ch == '0')) {
        return Err(R("o processo do sandbox tem capabilities"));
    }
    if !tem("NoNewPrivs:1") {
        return Err(R("no-new-privileges nao esta aplicado no sandbox"));
    }
    Ok(())
}

/// [`verificar_isolamento`] com as sondas e a plataforma injetadas, sem
/// cache. `base` e onde nascem os diretorios descartaveis da sonda.
pub fn verificar_isolamento_com(
    policy: &SandboxPolicy,
    tool: &str,
    alvo_unix: bool,
    sondas: &dyn Sondas,
    base: &Path,
) -> Result<IsolamentoVerificado, FalhaDeIsolamento> {
    use FalhaDeIsolamento as F;
    if !policy.requires_sandbox(tool) {
        return Err(F::SandboxNaoExigido);
    }
    let backend = policy.backend.as_ref().ok_or(F::SemBackend)?;
    if matches!(backend, SandboxBackend::Ssh(_)) {
        return Err(F::BackendNaoIsola);
    }
    if !alvo_unix {
        return Err(F::PlataformaNaoUnix);
    }
    if !policy.network_disabled {
        return Err(F::RedeLigada);
    }
    if !sondas.runtime_existe(backend) {
        return Err(F::RuntimeAusente);
    }
    match sondas.rootless(backend) {
        None => return Err(F::RuntimeNaoRespondeu),
        Some(false) => return Err(F::RuntimeComRoot),
        Some(true) => {}
    }
    if !sondas.imagem_local(backend, &policy.image) {
        return Err(F::ImagemAusente);
    }

    let id = uuid::Uuid::new_v4().simple().to_string();
    let raiz = base.join(format!("garra-sonda-{id}"));
    let limpa = Limpa(raiz.clone());
    let trabalho = raiz.join("trabalho");
    let fora = raiz.join("fora");
    std::fs::create_dir_all(&trabalho).map_err(|_| F::PolicyNaoAplicavel)?;
    std::fs::create_dir_all(&fora).map_err(|_| F::PolicyNaoAplicavel)?;
    let trabalho = trabalho.canonicalize().map_err(|_| F::PolicyNaoAplicavel)?;
    let fora = fora.canonicalize().map_err(|_| F::PolicyNaoAplicavel)?;
    let canario = fora.join("canario");
    let fuga = fora.join("fuga");
    std::fs::write(&canario, &id).map_err(|_| F::PolicyNaoAplicavel)?;

    let script = script_da_sonda(&id, &canario, &fuga, policy.mount_workdir);
    // A mesma checagem de runtime das sondas: em producao `SondasDoHost`
    // responde com `is_available()`, a mesma do wrap dos comandos de verdade;
    // nos testes, a sonda simulada decide, e o resultado nao depende de o
    // runner ter podman instalado.
    let linha = policy
        .wrap_command_nomeado_com(
            alvo_unix,
            |b| sondas.runtime_existe(b),
            tool,
            &script,
            &trabalho.to_string_lossy(),
        )
        .map_err(|_| F::PolicyNaoAplicavel)?
        .ok_or(F::SandboxNaoExigido)?;
    let saida = sondas
        .roda(&linha.linha, linha.container.as_ref())
        .ok_or(F::ContainerNaoSubiu)?;
    let trabalho_txt = trabalho.to_string_lossy();
    julga_saida(
        &saida,
        &id,
        policy.mount_workdir.then_some(trabalho_txt.as_ref()),
    )?;
    // Efeitos no HOST, que a saida do container nao pode forjar.
    if fuga.exists() {
        return Err(F::SondaReprovada(
            "uma escrita fora do diretorio de trabalho chegou ao host",
        ));
    }
    if std::fs::read_to_string(&canario).ok().as_deref() != Some(id.as_str()) {
        return Err(F::SondaReprovada("o sandbox alterou um arquivo do host"));
    }
    if policy.mount_workdir && !trabalho.join(".garra-sonda-ok").exists() {
        return Err(F::SondaReprovada(
            "o diretorio de trabalho nao esta montado no sandbox",
        ));
    }
    drop(limpa);
    Ok(IsolamentoVerificado {
        backend: backend.clone(),
    })
}

/// Apaga a arvore da sonda em qualquer saida.
struct Limpa(PathBuf);
impl Drop for Limpa {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn cache() -> &'static Mutex<HashMap<String, Instant>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Instant>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Verifica, por efeito, que `policy` isola de verdade a tool `tool` neste
/// host. So aprovacao entra no cache ([`VALIDADE`]); toda recusa e refeita na
/// proxima pergunta. Bloqueia a thread por ate ~1 s quando roda a sonda.
pub fn verificar_isolamento(
    policy: &SandboxPolicy,
    tool: &str,
) -> Result<IsolamentoVerificado, FalhaDeIsolamento> {
    let chave = format!(
        "{tool}|{:?}|{:?}|{}|{}|{}|{:?}|{:?}",
        policy.mode,
        policy.backend,
        policy.image,
        policy.mount_workdir,
        policy.network_disabled,
        policy.elevated,
        policy.sandboxed_tools
    );
    if let Ok(mapa) = cache().lock()
        && let Some(quando) = mapa.get(&chave)
        && quando.elapsed() < VALIDADE
        && let Some(backend) = policy.backend.clone()
    {
        return Ok(IsolamentoVerificado { backend });
    }
    let r = verificar_isolamento_com(
        policy,
        tool,
        cfg!(unix),
        &SondasDoHost,
        &std::env::temp_dir(),
    );
    if let Ok(mut mapa) = cache().lock() {
        match &r {
            Ok(_) => {
                mapa.insert(chave, Instant::now());
            }
            Err(_) => {
                mapa.remove(&chave);
            }
        }
    }
    r
}

/// Grupos cujo membro administra o host por outro caminho.
const GRUPOS_PRIVILEGIADOS: &[&str] = &["docker", "lxd", "incus", "incus-admin", "libvirt", "disk"];

/// O que este PROCESSO alcanca e que equivale a administrar o host: grupo
/// privilegiado suplementar ou socket de engine gravavel. Vazio = nada
/// achado. Usado para recusar `execution.profile = isolated-pod` declarado
/// num processo que nao esta isolado de verdade.
pub fn privilegios_de_host() -> Vec<&'static str> {
    privilegios_de_host_em(
        Path::new("/proc/self/status"),
        Path::new("/etc/group"),
        socket_gravavel,
    )
}

fn privilegios_de_host_em(
    status: &Path,
    etc_group: &Path,
    gravavel: impl Fn(&str) -> bool,
) -> Vec<&'static str> {
    let mut achados = Vec::new();
    let gids: Vec<String> = std::fs::read_to_string(status)
        .unwrap_or_default()
        .lines()
        .find_map(|l| l.strip_prefix("Groups:"))
        .map(|g| g.split_whitespace().map(str::to_string).collect())
        .unwrap_or_default();
    let grupos = std::fs::read_to_string(etc_group).unwrap_or_default();
    for linha in grupos.lines() {
        let mut campos = linha.split(':');
        let (Some(nome), _, Some(gid)) = (campos.next(), campos.next(), campos.next()) else {
            continue;
        };
        if gids.iter().any(|g| g == gid)
            && let Some(p) = GRUPOS_PRIVILEGIADOS.iter().find(|p| **p == nome)
        {
            achados.push(*p);
        }
    }
    for s in SOCKETS_DE_ENGINE {
        if gravavel(s) {
            achados.push(*s);
        }
    }
    achados
}

#[cfg(unix)]
fn socket_gravavel(caminho: &str) -> bool {
    use std::os::unix::fs::FileTypeExt;
    let e_socket = std::fs::metadata(caminho).is_ok_and(|m| m.file_type().is_socket());
    let Ok(c) = std::ffi::CString::new(caminho) else {
        return false;
    };
    // SAFETY: `c` e uma C string valida e viva durante a chamada; `access`
    // so le o caminho e nao guarda o ponteiro.
    e_socket && unsafe { libc::access(c.as_ptr(), libc::W_OK) } == 0
}

#[cfg(not(unix))]
fn socket_gravavel(_: &str) -> bool {
    false
}

// Os testes dirigem o wrap de docker/podman, que `plataforma_permite_wrap`
// recusa fora de unix (#1697): la a resposta certa e o fail-closed, provado em
// `sandbox.rs`.
#[cfg(all(test, unix))]
mod tests;
