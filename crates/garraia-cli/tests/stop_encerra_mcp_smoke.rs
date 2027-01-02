//! #1913 ponta a ponta: `garra start -d` com um servidor MCP stdio de verdade,
//! e depois `garra stop`.
//!
//! As outras provas olham um pedaco de cada vez: `mcp_arvore_da_chamada`
//! encerra a arvore chamando o `McpManager`, `stop_tests` para um gateway de
//! mentira, e os testes do `server.rs` medem o dreno HTTP sem servidor MCP.
//! Nenhuma delas veria o `SIGTERM` da CLI deixar de chegar na limpeza de
//! MCP, nem o `SIGKILL` da CLI cortar essa limpeza no meio.
//!
//! So Linux: a contencao de quem abre sessao nova depende de
//! `/proc/<pid>/environ` + `pidfd`, e o teste segue os processos por `pidfd`.
#![cfg(target_os = "linux")]

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use tempfile::TempDir;

/// Um processo seguido por `pidfd`: o handle nunca passa a nomear outro
/// processo, mesmo que o PID seja reciclado.
struct Processo {
    pid: u32,
    pidfd: OwnedFd,
}

impl Processo {
    fn abrir(pid: u32) -> Self {
        // SAFETY: syscall simples; o resultado e conferido antes de virar fd.
        let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid as libc::pid_t, 0) };
        assert!(
            fd >= 0,
            "pidfd_open({pid}): {}",
            std::io::Error::last_os_error()
        );
        // SAFETY: descritor recem-criado, sem outro dono.
        let pidfd = unsafe { OwnedFd::from_raw_fd(fd as libc::c_int) };
        Self { pid, pidfd }
    }

    /// O processo terminou dentro do prazo? O `pidfd` fica legivel na saida,
    /// inclusive de um zumbi que ninguem colheu.
    fn saiu_em(&self, prazo: Duration) -> bool {
        let fim = Instant::now() + prazo;
        loop {
            let resta = fim.saturating_duration_since(Instant::now());
            let mut pfd = libc::pollfd {
                fd: self.pidfd.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            // SAFETY: um pollfd valido, prazo finito.
            let n = unsafe { libc::poll(&mut pfd, 1, resta.as_millis() as libc::c_int) };
            if n >= 0 {
                return n > 0;
            }
            let erro = std::io::Error::last_os_error();
            assert_eq!(erro.kind(), std::io::ErrorKind::Interrupted, "poll: {erro}");
        }
    }

    fn vivo(&self) -> bool {
        !self.saiu_em(Duration::ZERO)
    }
}

impl Drop for Processo {
    /// Nada do que o teste subiu sobrevive a ele, passe ou falhe.
    fn drop(&mut self) {
        // SAFETY: sinal por um pidfd nosso; ESRCH (ja saiu) e o caso normal.
        unsafe {
            libc::syscall(
                libc::SYS_pidfd_send_signal,
                self.pidfd.as_raw_fd(),
                libc::SIGKILL,
                std::ptr::null::<libc::siginfo_t>(),
                0,
            );
        }
    }
}

/// `comm` e PID do pai, de `/proc/<pid>/stat`.
fn comando_e_pai(pid: u32) -> (String, u32) {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).expect("stat");
    let (antes, depois) = stat.rsplit_once(')').expect("comm entre parenteses");
    let comm = antes.split_once('(').expect("comm").1.to_string();
    let pai = depois.split_whitespace().nth(1).expect("ppid");
    (comm, pai.parse().expect("ppid numerico"))
}

/// Um daemon com config propria e um servidor MCP que lanca filho, neto e um
/// descendente em sessao nova; `arvore` tem os tres e o proprio servidor. A ordem dos campos e a ordem do `Drop`: o
/// daemon cai antes da arvore, para nao reconectar o servidor morto.
struct Gateway {
    daemon: Processo,
    arvore: HashMap<String, Processo>,
    porta: u16,
    dir: TempDir,
}

impl Gateway {
    fn subir(extra: &[&str]) -> Self {
        let dir = tempfile::tempdir().expect("tempdir");
        let eventos = dir.path().join("eventos.log");
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../garraia-agents/tests/fixtures/fake_mcp_tree_server.py");
        let mut args = vec![
            fixture.display().to_string(),
            "--log".to_string(),
            eventos.display().to_string(),
            "--descendentes".to_string(),
            "filho,neto,sessao".to_string(),
        ];
        args.extend(extra.iter().map(|s| s.to_string()));
        let mcp = serde_json::json!({
            "mcpServers": { "arvore": { "command": "python3", "args": args } }
        });
        std::fs::write(dir.path().join("mcp.json"), mcp.to_string()).expect("mcp.json");

        let porta = TcpListener::bind("127.0.0.1:0")
            .and_then(|l| l.local_addr())
            .expect("porta efemera")
            .port();
        let saida = comando(&dir, porta, &["start", "-d", "--port", &porta.to_string()])
            .output()
            .expect("start -d");
        assert!(
            saida.status.success(),
            "start -d: {:?}\n{}",
            saida.status,
            String::from_utf8_lossy(&saida.stderr)
        );

        // O PID file vem antes da porta, entao o daemon ja fica sob guarda
        // se o resto da subida falhar.
        let daemon = Processo::abrir(esperar(&dir, "garraia.pid", || {
            let texto = std::fs::read_to_string(dir.path().join("garraia.pid")).ok()?;
            texto.trim().parse().ok()
        }));
        let pids: Vec<(String, u32)> = esperar(&dir, "os tres descendentes", || {
            let texto = std::fs::read_to_string(&eventos).ok()?;
            let achados: Vec<(String, u32)> = texto
                .split_inclusive('\n')
                .filter_map(|l| l.strip_suffix('\n'))
                .filter_map(|l| l.strip_prefix("descendente "))
                .filter_map(|l| l.split_once(' '))
                .filter_map(|(tipo, pid)| Some((tipo.to_string(), pid.parse().ok()?)))
                .collect();
            (achados.len() >= 3).then_some(achados)
        });
        let mut arvore = HashMap::new();
        for (tipo, pid) in pids {
            // Confere a identidade antes de adotar: o `Drop` manda `SIGKILL`.
            let (comm, pai) = comando_e_pai(pid);
            assert!(
                matches!(comm.as_str(), "sleep" | "sh"),
                "{tipo}: pid {pid} e {comm}"
            );
            if tipo == "filho" {
                // O servidor nao se anuncia no log. Com `--teimoso` so o
                // `SIGKILL` o para, entao ele tambem fica sob guarda.
                arvore.insert("servidor".to_string(), Processo::abrir(pai));
            }
            arvore.insert(tipo, Processo::abrir(pid));
        }
        assert_eq!(arvore.len(), 4, "servidor, filho, neto e sessao");
        esperar(&dir, "a porta", || {
            TcpStream::connect(("127.0.0.1", porta)).ok()
        });

        let gateway = Self {
            daemon,
            arvore,
            porta,
            dir,
        };
        gateway.assert_intacto("logo depois da subida");
        gateway
    }

    /// `garra stop` contra este gateway, e so contra ele: com o daemon morto
    /// a CLI procuraria por porta, que outro processo pode ter pego.
    fn parar(&self) {
        self.assert_intacto("antes do stop");
        let saida = comando(&self.dir, self.porta, &["stop"])
            .stdout(Stdio::piped())
            .output()
            .expect("stop");
        let stdout = String::from_utf8_lossy(&saida.stdout);
        assert!(
            saida.status.success() && stdout.contains(&format!("PID {}...", self.daemon.pid)),
            "stop: {:?}\n{stdout}\n{}",
            saida.status,
            String::from_utf8_lossy(&saida.stderr)
        );
    }

    fn log(&self) -> String {
        log(&self.dir)
    }

    fn assert_intacto(&self, quando: &str) {
        assert!(
            self.daemon.vivo(),
            "{quando}: o gateway caiu\n{}",
            self.log()
        );
        for (tipo, p) in &self.arvore {
            assert!(p.vivo(), "{quando}: {tipo} (pid {}) morreu", p.pid);
        }
    }

    /// O gateway saiu sozinho (a ultima linha dele so existe se o `SIGKILL`
    /// da CLI nao cortou a limpeza) e nao deixou ninguem da arvore.
    fn assert_encerrado_por_inteiro(&self) {
        assert!(
            self.daemon.saiu_em(Duration::from_secs(5)),
            "o gateway sobreviveu ao stop\n{}",
            self.log()
        );
        for (tipo, p) in &self.arvore {
            assert!(
                p.saiu_em(Duration::from_secs(5)),
                "{tipo} (pid {}) ficou orfao depois do stop\n{}",
                p.pid,
                self.log()
            );
        }
        assert!(
            self.log().contains("gateway shut down gracefully"),
            "a limpeza foi interrompida\n{}",
            self.log()
        );
    }
}

fn log(dir: &TempDir) -> String {
    std::fs::read_to_string(dir.path().join("garraia.log")).unwrap_or_default()
}

/// `PORT` na porta do teste: sem PID file, o `stop` cai para "quem escuta na
/// porta", e o default dela e a do gateway real de quem roda a suite.
fn comando(dir: &TempDir, porta: u16, args: &[&str]) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_garra"));
    cmd.args(args)
        .env("XDG_CONFIG_HOME", dir.path())
        .env("GARRAIA_CONFIG_DIR", dir.path())
        .env("HOME", dir.path())
        .env("GARRAIA_NO_SPINNER", "1")
        .env("PORT", porta.to_string())
        .env_remove("GARRAIA_ALLOW_INVALID_CONFIG")
        .env_remove("GARRAIA_GATEWAY_API_KEY")
        .env_remove("HOST")
        .current_dir(dir.path())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    cmd
}

fn esperar<T>(dir: &TempDir, o_que: &str, mut olhar: impl FnMut() -> Option<T>) -> T {
    let inicio = Instant::now();
    loop {
        if let Some(valor) = olhar() {
            return valor;
        }
        assert!(
            inicio.elapsed() < Duration::from_secs(60),
            "{o_que} nao apareceu em 60s\n{}",
            log(dir)
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// O caso comum: o `stop` leva a arvore MCP inteira junto com o gateway, e o
/// gateway vizinho segue com a dele.
#[test]
fn stop_encerra_a_arvore_mcp_e_poupa_o_gateway_vizinho() {
    let alvo = Gateway::subir(&[]);
    let vizinho = Gateway::subir(&[]);

    alvo.parar();

    alvo.assert_encerrado_por_inteiro();
    vizinho.assert_intacto("depois do stop do outro gateway");
}

/// O caso caro: uma requisicao que nunca termina segura o dreno HTTP ate o
/// teto, e so entao comeca a limpeza de um servidor MCP que ignora EOF e
/// `SIGTERM`. A soma tem de caber no grace da CLI; se nao couber, o `SIGKILL`
/// chega no meio da limpeza e a arvore fica.
#[test]
fn stop_com_requisicao_presa_e_servidor_teimoso_cabe_no_grace() {
    let alvo = Gateway::subir(&["--teimoso"]);

    // Anuncia um corpo e nao o manda. O `100 Continue` so sai quando o handler
    // comeca a ler o corpo, entao ele prova que a requisicao esta em andamento
    // (uma conexao ociosa seria fechada na hora pelo dreno).
    let mut presa = TcpStream::connect(("127.0.0.1", alvo.porta)).expect("conexao");
    presa
        .set_read_timeout(Some(Duration::from_secs(30)))
        .expect("timeout de leitura");
    write!(
        presa,
        "POST /v1/chat/completions HTTP/1.1\r\nHost: 127.0.0.1:{}\r\n\
         Content-Type: application/json\r\nContent-Length: 64\r\n\
         Expect: 100-continue\r\n\r\n",
        alvo.porta
    )
    .expect("requisicao sem corpo");
    let mut inicio = [0u8; 12];
    presa.read_exact(&mut inicio).expect("100 Continue");
    assert_eq!(&inicio, b"HTTP/1.1 100");

    alvo.parar();

    alvo.assert_encerrado_por_inteiro();
    assert!(
        alvo.log().contains("HTTP connections still open after"),
        "a requisicao nao segurou o dreno: o teste nao provou nada\n{}",
        alvo.log()
    );
    drop(presa);
}
