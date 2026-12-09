//! Cada recusa de [`verificar_isolamento_com`], com sondas falsas: nenhum
//! destes testes depende de docker ou podman na maquina. O container de
//! verdade e exercitado em `tests/isolamento_podman.rs`.

use super::*;
use crate::sandbox::SandboxMode;
use std::cell::RefCell;

/// Um host de mentira. `saida` recebe a linha do container e devolve o
/// stdout dele (ou `None` = nao subiu).
struct Falso {
    existe: bool,
    rootless: Option<bool>,
    imagem: bool,
    #[allow(clippy::type_complexity)]
    saida: Box<dyn Fn(&str) -> Option<String>>,
    rodou: RefCell<u32>,
}

impl Sondas for Falso {
    fn runtime_existe(&self, _: &SandboxBackend) -> bool {
        self.existe
    }
    fn rootless(&self, _: &SandboxBackend) -> Option<bool> {
        self.rootless
    }
    fn imagem_local(&self, _: &SandboxBackend, _: &str) -> bool {
        self.imagem
    }
    fn roda(&self, linha: &str, _: Option<&(String, String)>) -> Option<String> {
        *self.rodou.borrow_mut() += 1;
        (self.saida)(linha)
    }
}

fn entre<'a>(texto: &'a str, antes: &str, depois: &str) -> &'a str {
    let i = texto.find(antes).expect(antes) + antes.len();
    let f = texto[i..].find(depois).expect(depois);
    &texto[i..i + f]
}

/// O diretorio de trabalho que a linha monta (`-w '<dir>'`).
fn workdir_da(linha: &str) -> String {
    entre(linha, " -w '", "'").to_string()
}

/// O stdout de um container saudavel para esta linha, e o efeito dele no
/// mount (o arquivo `.garra-sonda-ok`).
fn saudavel(linha: &str) -> String {
    let nonce = entre(linha, "echo nonce=", ";").to_string();
    let w = workdir_da(linha);
    std::fs::write(format!("{w}/.garra-sonda-ok"), "ok\n").unwrap();
    format!(
        "nonce={nonce}\nmnt=/\nmnt=/proc\nmnt=/proc/sys\nmnt=/dev\nmnt=/dev/shm\nmnt=/sys\n\
         mnt=/etc/hosts\nmnt=/etc/hostname\nmnt=/run/.containerenv\nmnt={w}\nnet=lo\n\
         CapEff:0000000000000000\nNoNewPrivs:1\nfim=1\n"
    )
}

fn falso(saida: impl Fn(&str) -> Option<String> + 'static) -> Falso {
    Falso {
        existe: true,
        rootless: Some(true),
        imagem: true,
        saida: Box::new(saida),
        rodou: RefCell::new(0),
    }
}

fn podman() -> SandboxPolicy {
    SandboxPolicy {
        mode: SandboxMode::All,
        backend: Some(SandboxBackend::Podman),
        ..SandboxPolicy::default()
    }
}

fn verifica(p: &SandboxPolicy, s: &Falso) -> Result<IsolamentoVerificado, FalhaDeIsolamento> {
    let base = tempfile::tempdir().unwrap();
    let r = verificar_isolamento_com(p, "bash", true, s, base.path());
    assert_eq!(
        std::fs::read_dir(base.path()).unwrap().count(),
        0,
        "a sonda deixou lixo no host"
    );
    r
}

fn reprova(saida: impl Fn(&str) -> Option<String> + 'static) -> FalhaDeIsolamento {
    verifica(&podman(), &falso(saida)).expect_err("devia recusar")
}

#[test]
fn container_saudavel_e_aceito() {
    let s = falso(|l| Some(saudavel(l)));
    assert_eq!(
        verifica(&podman(), &s),
        Ok(IsolamentoVerificado {
            backend: SandboxBackend::Podman
        })
    );
    assert_eq!(*s.rodou.borrow(), 1);
}

#[test]
fn config_que_nao_isola_e_recusada_antes_de_qualquer_container() {
    use FalhaDeIsolamento as F;
    let nunca = || falso(|_| panic!("nao podia rodar container"));
    let casos: Vec<(SandboxPolicy, F)> = vec![
        (SandboxPolicy::default(), F::SandboxNaoExigido),
        (
            SandboxPolicy {
                elevated: vec!["bash".into()],
                ..podman()
            },
            F::SandboxNaoExigido,
        ),
        (
            SandboxPolicy {
                backend: None,
                ..podman()
            },
            F::SemBackend,
        ),
        (
            SandboxPolicy {
                backend: Some(SandboxBackend::Ssh("caixa".into())),
                network_disabled: false,
                mount_workdir: false,
                ..podman()
            },
            F::BackendNaoIsola,
        ),
        (
            SandboxPolicy {
                network_disabled: false,
                ..podman()
            },
            F::RedeLigada,
        ),
    ];
    for (policy, esperado) in casos {
        assert_eq!(verifica(&policy, &nunca()), Err(esperado));
    }
    let base = tempfile::tempdir().unwrap();
    assert_eq!(
        verificar_isolamento_com(&podman(), "bash", false, &nunca(), base.path()),
        Err(F::PlataformaNaoUnix)
    );
}

#[test]
fn runtime_ausente_mudo_ou_rootful_e_recusado() {
    use FalhaDeIsolamento as F;
    let mut s = falso(|_| panic!("nao podia rodar container"));
    s.existe = false;
    assert_eq!(verifica(&podman(), &s), Err(F::RuntimeAusente));
    s.existe = true;
    s.rootless = None;
    assert_eq!(verifica(&podman(), &s), Err(F::RuntimeNaoRespondeu));
    s.rootless = Some(false);
    assert_eq!(verifica(&podman(), &s), Err(F::RuntimeComRoot));
    // O mesmo para o docker: daemon rootful nao e isolamento aprovado.
    let docker = SandboxPolicy {
        backend: Some(SandboxBackend::Docker),
        ..podman()
    };
    assert_eq!(verifica(&docker, &s), Err(F::RuntimeComRoot));
}

#[test]
fn imagem_ausente_e_recusada_sem_tentar_baixar() {
    let mut s = falso(|_| panic!("nao podia rodar container"));
    s.imagem = false;
    assert_eq!(
        verifica(&podman(), &s),
        Err(FalhaDeIsolamento::ImagemAusente)
    );
}

#[test]
fn imagem_que_seria_lida_como_opcao_e_recusada() {
    let p = SandboxPolicy {
        image: "--privileged".into(),
        ..podman()
    };
    let s = falso(|_| panic!("nao podia rodar container"));
    assert_eq!(verifica(&p, &s), Err(FalhaDeIsolamento::PolicyNaoAplicavel));
}

#[test]
fn container_que_nao_sobe_e_recusado() {
    use FalhaDeIsolamento as F;
    assert_eq!(reprova(|_| None), F::ContainerNaoSubiu);
    // Subiu "alguma coisa" que nao rodou o script da sonda.
    assert_eq!(reprova(|_| Some(String::new())), F::ContainerNaoSubiu);
    assert_eq!(
        reprova(|l| Some(saudavel(l).replace("nonce=", "nonce=x"))),
        F::ContainerNaoSubiu
    );
    assert_eq!(
        reprova(|l| Some(saudavel(l).replace("fim=1", ""))),
        F::ContainerNaoSubiu
    );
}

fn motivo(f: FalhaDeIsolamento) -> &'static str {
    match f {
        FalhaDeIsolamento::SondaReprovada(m) => m,
        outro => panic!("esperava SondaReprovada, veio {outro:?}"),
    }
}

#[test]
fn arquivo_do_host_visivel_reprova() {
    let m = motivo(reprova(|l| {
        Some(format!("{}canario=visivel\n", saudavel(l)))
    }));
    assert!(m.contains("arquivo do host"), "{m}");
}

#[test]
fn socket_de_engine_ao_alcance_reprova() {
    for sock in [
        "/var/run/docker.sock",
        "/run/podman/podman.sock",
        "/run/user/1000/podman/podman.sock",
    ] {
        let m = motivo(reprova(move |l| {
            Some(format!("{}sock={sock}\n", saudavel(l)))
        }));
        assert!(m.contains("socket de engine"), "{m}");
    }
}

#[test]
fn mount_nao_autorizado_reprova() {
    for extra in [
        "/home/alguem",
        "/mnt/dados",
        "/run/user/1000",
        "/etc/passwd",
    ] {
        let m = motivo(reprova(move |l| {
            Some(format!("{}mnt={extra}\n", saudavel(l)))
        }));
        assert!(m.contains("mount alem"), "{extra}: {m}");
    }
    // Sem lista de mounts nao ha como afirmar nada.
    let m = motivo(reprova(|l| {
        Some(
            saudavel(l)
                .lines()
                .filter(|x| !x.starts_with("mnt="))
                .collect::<Vec<_>>()
                .join("\n"),
        )
    }));
    assert!(m.contains("listar os mounts"), "{m}");
}

#[test]
fn rede_capability_ou_privilegio_novo_reprovam() {
    let m = motivo(reprova(|l| Some(format!("{}net=eth0\n", saudavel(l)))));
    assert!(m.contains("rede"), "{m}");
    let m = motivo(reprova(|l| {
        Some(saudavel(l).replace("CapEff:0000000000000000", "CapEff:00000000a80425fb"))
    }));
    assert!(m.contains("capabilities"), "{m}");
    let m = motivo(reprova(|l| {
        Some(saudavel(l).replace("CapEff:0000000000000000\n", ""))
    }));
    assert!(m.contains("capabilities"), "{m}");
    let m = motivo(reprova(|l| {
        Some(saudavel(l).replace("NoNewPrivs:1", "NoNewPrivs:0"))
    }));
    assert!(m.contains("no-new-privileges"), "{m}");
}

#[test]
fn escrita_que_chega_ao_host_reprova_mesmo_com_saida_limpa() {
    // O "container" diz que esta tudo bem e, por baixo, escreveu no host.
    let m = motivo(reprova(|l| {
        let fuga = entre(l, "echo x > '\\''", "'\\''").to_string();
        std::fs::write(fuga, "x").unwrap();
        Some(saudavel(l))
    }));
    assert!(m.contains("chegou ao host"), "{m}");
    let m = motivo(reprova(|l| {
        let canario = entre(l, "[ -e '\\''", "'\\''").to_string();
        std::fs::write(canario, "adulterado").unwrap();
        Some(saudavel(l))
    }));
    assert!(m.contains("alterou um arquivo do host"), "{m}");
}

#[test]
fn diretorio_de_trabalho_nao_montado_reprova() {
    let m = motivo(reprova(|l| {
        let s = saudavel(l);
        std::fs::remove_file(format!("{}/.garra-sonda-ok", workdir_da(l))).unwrap();
        Some(s)
    }));
    assert!(m.contains("nao esta montado"), "{m}");
}

#[test]
fn a_linha_da_sonda_e_a_mesma_dos_comandos_de_verdade() {
    let s = falso(|l| {
        for flag in [
            "podman run --rm",
            "--security-opt no-new-privileges",
            "--cap-drop ALL",
            "--pids-limit",
            "--userns=keep-id",
            "--network none",
        ] {
            assert!(l.contains(flag), "faltou `{flag}` em {l}");
        }
        for proibida in [
            "--privileged",
            "--cap-add",
            "--pid=",
            "--pid ",
            "--ipc",
            "--device",
            "--volumes-from",
            "--mount",
        ] {
            assert!(!l.contains(proibida), "`{proibida}` em {l}");
        }
        assert_eq!(l.matches(" -v ").count(), 1, "{l}");
        Some(saudavel(l))
    });
    verifica(&podman(), &s).unwrap();
}

#[test]
fn mounts_do_runtime_sao_uma_lista_fechada() {
    for ok in [
        "/",
        "/proc",
        "/proc/sys",
        "/dev/shm",
        "/sys/fs/cgroup",
        "/etc/hosts",
    ] {
        assert!(mount_do_runtime(ok), "{ok}");
    }
    for nao in [
        "/procx",
        "/home",
        "/run",
        "/run/user/1000",
        "/etc",
        "/var/run/docker.sock",
    ] {
        assert!(!mount_do_runtime(nao), "{nao}");
    }
}

#[test]
fn grupo_privilegiado_ou_socket_gravavel_contam_como_privilegio_de_host() {
    let dir = tempfile::tempdir().unwrap();
    let status = dir.path().join("status");
    let grupos = dir.path().join("group");
    std::fs::write(
        &grupos,
        "root:x:0:\nsudo:x:27:u\nusuario:x:1000:\ndocker:x:984:u\nlxd:x:101:\n",
    )
    .unwrap();
    std::fs::write(&status, "Name:\tx\nGroups:\t27 984 1000 \n").unwrap();
    assert_eq!(
        privilegios_de_host_em(&status, &grupos, |_| false),
        vec!["docker"]
    );
    std::fs::write(&status, "Name:\tx\nGroups:\t1000 \n").unwrap();
    assert!(privilegios_de_host_em(&status, &grupos, |_| false).is_empty());
    assert_eq!(
        privilegios_de_host_em(&status, &grupos, |p| p == "/var/run/docker.sock"),
        vec!["/var/run/docker.sock"]
    );
}

#[test]
fn so_bash_e_run_tests_executam_codigo() {
    assert!(executa_codigo("bash") && executa_codigo("run_tests"));
    assert!(!executa_codigo("file_read") && !executa_codigo("web_fetch"));
}
