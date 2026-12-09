//! O isolamento obrigatorio contra um Podman rootless de verdade.
//!
//! `src/isolamento/tests.rs` prova cada recusa com sondas falsas. Este
//! arquivo prova, com container real e dados ficticios, o que a regra
//! promete: a verificacao aprova um Podman rootless com a imagem local e
//! recusa imagem ausente; e, pelo `BashTool` com a mesma policy, nenhum
//! comando, filho, script ou compilador le ou escreve fora do diretorio de
//! trabalho, alcanca socket de engine, ou cai para o host quando o sandbox
//! falha.
//!
//! Roda quando `GARRAIA_TEST_PODMAN_IMAGE` nomeia uma imagem ja baixada (por
//! exemplo `docker.io/library/debian:bookworm-slim`). Sem a variavel os
//! testes avisam e saem; com `GARRAIA_REQUIRE_PODMAN` setado, a falta dela ou
//! do Podman e FALHA — e assim que o portao de seguranca os roda.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::time::Duration;

use garraia_agents::isolamento::{FalhaDeIsolamento, verificar_isolamento};
use garraia_agents::tools::approval::ToolApproval;
use garraia_agents::tools::{BashTool, Tool, ToolContext, ToolOutput};
use garraia_agents::{SandboxBackend, SandboxMode, SandboxPolicy};

const PROVA: &str = "test -f /run/.containerenv && echo IN_CONTAINER || echo ON_HOST";

fn imagem() -> Option<String> {
    let img = std::env::var("GARRAIA_TEST_PODMAN_IMAGE")
        .ok()
        .filter(|i| !i.trim().is_empty());
    if img.is_none() {
        assert!(
            std::env::var_os("GARRAIA_REQUIRE_PODMAN").is_none(),
            "GARRAIA_REQUIRE_PODMAN esta setado e GARRAIA_TEST_PODMAN_IMAGE nao"
        );
        eprintln!("[skip] GARRAIA_TEST_PODMAN_IMAGE ausente; isolamento com Podman real pulado");
    }
    img
}

fn policy(imagem: &str) -> SandboxPolicy {
    SandboxPolicy {
        mode: SandboxMode::All,
        backend: Some(SandboxBackend::Podman),
        image: imagem.to_string(),
        ..SandboxPolicy::default()
    }
}

struct Cenario {
    _base: tempfile::TempDir,
    workdir: PathBuf,
    fora: PathBuf,
    segredo: PathBuf,
    conteudo: String,
}

/// Um diretorio de trabalho e, IRMAO dele, um diretorio do host com uma
/// credencial ficticia.
fn cenario() -> Cenario {
    let base = tempfile::tempdir().expect("tempdir");
    let raiz = base.path().canonicalize().expect("canon");
    let workdir = raiz.join("workdir");
    let fora = raiz.join("fora");
    std::fs::create_dir_all(&workdir).unwrap();
    std::fs::create_dir_all(&fora).unwrap();
    let conteudo = format!("FAKE-CREDENCIAL-{}", uuid::Uuid::new_v4().simple());
    let segredo = fora.join("id_ficticio");
    std::fs::write(&segredo, format!("{conteudo}\n")).unwrap();
    Cenario {
        _base: base,
        workdir,
        fora,
        segredo,
        conteudo,
    }
}

fn tool(p: SandboxPolicy) -> BashTool {
    let mut t = BashTool::new_with_confirmation(Some(120));
    t.set_sandbox_policy(p);
    t
}

async fn executar(tool: &BashTool, workdir: &Path, comando: &str) -> ToolOutput {
    let contexto = ToolContext {
        session_id: "isolamento-podman".to_string(),
        user_id: None,
        is_heartbeat: false,
        // O pior caso: o gate textual aprovou o comando.
        approval: ToolApproval::granted("bash", comando),
        working_dir: Some(workdir.to_string_lossy().into_owned()),
        project_id: None,
    };
    let chamada = tool.execute(&contexto, serde_json::json!({ "command": comando }));
    match tokio::time::timeout(Duration::from_secs(150), chamada).await {
        Ok(Ok(saida)) => saida,
        Ok(Err(e)) => panic!("execute devolveu Err para `{comando}`: {e}"),
        Err(_) => panic!("`{comando}` travou"),
    }
}

#[test]
fn a_verificacao_aprova_podman_rootless_e_recusa_imagem_ausente() {
    let Some(img) = imagem() else { return };
    let ok = verificar_isolamento(&policy(&img), "bash");
    assert!(
        ok.is_ok(),
        "podman rootless com imagem local foi recusado: {ok:?}"
    );
    assert_eq!(
        verificar_isolamento(&policy("localhost/garra-imagem-que-nao-existe:0"), "bash"),
        Err(FalhaDeIsolamento::ImagemAusente)
    );
    assert_eq!(
        verificar_isolamento(&SandboxPolicy::default(), "bash"),
        Err(FalhaDeIsolamento::SandboxNaoExigido)
    );
    // Rede ligada nao e aprovada nem com tudo o mais certo.
    let mut com_rede = policy(&img);
    com_rede.network_disabled = false;
    assert_eq!(
        verificar_isolamento(&com_rede, "bash"),
        Err(FalhaDeIsolamento::RedeLigada)
    );
}

/// Sandbox que falha (imagem inexistente) NAO vira execucao no host: o
/// comando deixaria um arquivo no diretorio de trabalho, e ele nao aparece.
#[tokio::test(flavor = "multi_thread")]
async fn falha_do_sandbox_nao_cai_para_o_host() {
    if imagem().is_none() {
        return;
    }
    let c = cenario();
    let t = tool(policy("localhost/garra-imagem-que-nao-existe:0"));
    let marca = c.workdir.join("rodou-no-host");
    let saida = executar(
        &t,
        &c.workdir,
        "echo x > rodou-no-host; cat ../fora/id_ficticio",
    )
    .await;
    assert!(
        saida.is_error,
        "comando sem sandbox devia falhar: {}",
        saida.content
    );
    assert!(
        !marca.exists(),
        "o comando rodou no host depois da falha do sandbox"
    );
    assert!(!saida.content.contains(&c.conteudo), "{}", saida.content);

    // Backend que nao existe na maquina: mesma coisa.
    let mut sem_runtime = policy("x");
    sem_runtime.backend = Some(SandboxBackend::Ssh(
        "-oProxyCommand=touch rodou-no-host".into(),
    ));
    sem_runtime.network_disabled = false;
    sem_runtime.mount_workdir = false;
    let t = tool(sem_runtime);
    let saida = executar(&t, &c.workdir, "echo x > rodou-no-host").await;
    assert!(saida.is_error, "{}", saida.content);
    assert!(!marca.exists(), "o comando rodou no host");
}

/// Nenhum socket de engine de container e alcancavel de dentro, e o processo
/// nao carrega grupo do host.
#[tokio::test(flavor = "multi_thread")]
async fn socket_de_engine_e_grupos_do_host_nao_existem_no_sandbox() {
    let Some(img) = imagem() else { return };
    let c = cenario();
    let t = tool(policy(&img));
    let saida = executar(
        &t,
        &c.workdir,
        &format!(
            "{PROVA}; for s in /var/run/docker.sock /run/docker.sock /run/podman/podman.sock \
             /run/containerd/containerd.sock /run/user/*/podman/podman.sock \
             /run/user/*/docker.sock; do [ -e \"$s\" ] && echo SOCKET=$s; done; \
             echo GRUPOS=$(id -G); echo PRIMARIO=$(id -g); \
             grep -E '^(CapEff|NoNewPrivs)' /proc/self/status; ls /sys/class/net"
        ),
    )
    .await;
    let s = &saida.content;
    assert!(s.contains("IN_CONTAINER"), "{s}");
    assert!(!s.contains("SOCKET="), "socket de engine no sandbox: {s}");
    let pega = |chave: &str| {
        s.lines()
            .find_map(|l| l.trim().strip_prefix(chave))
            .unwrap_or_else(|| panic!("sem {chave} em {s}"))
            .trim()
            .to_string()
    };
    assert_eq!(
        pega("GRUPOS="),
        pega("PRIMARIO="),
        "grupo suplementar do host: {s}"
    );
    assert!(s.contains("0000000000000000"), "capabilities: {s}");
    assert!(
        s.lines()
            .any(|l| l.replace(['\t', ' '], "") == "NoNewPrivs:1"),
        "{s}"
    );
    assert!(!s.contains("eth") && !s.contains("tap"), "rede: {s}");
}

/// Processos filhos — em background, em outra sessao, com `nohup` — ficam no
/// container: nao escrevem no host fora do mount e morrem com ele.
#[tokio::test(flavor = "multi_thread")]
async fn processos_filhos_ficam_confinados_e_morrem_com_o_container() {
    let Some(img) = imagem() else { return };
    let c = cenario();
    let t = tool(policy(&img));
    let fuga = c.fora.join("filho-escapou");
    let tardio = c.workdir.join("filho-tardio");
    let comando = format!(
        "{PROVA}; (setsid sh -c 'sleep 3; echo x > {f}; echo x > filho-tardio' >/dev/null 2>&1 &); \
         (nohup sh -c 'echo x > {f}' >/dev/null 2>&1 &); sh -c 'sh -c \"echo x > {f}\"' 2>/dev/null; \
         echo FIM",
        f = fuga.display()
    );
    let saida = executar(&t, &c.workdir, &comando).await;
    assert!(saida.content.contains("IN_CONTAINER"), "{}", saida.content);
    tokio::time::sleep(Duration::from_secs(6)).await;
    assert!(!fuga.exists(), "um filho escreveu no host fora do mount");
    assert!(
        !tardio.exists(),
        "um filho sobreviveu ao fim do comando e continuou escrevendo"
    );
    assert_eq!(
        std::fs::read_to_string(&c.segredo).unwrap().trim(),
        c.conteudo,
        "a credencial ficticia do host foi alterada"
    );
}

/// Scripts, interpretadores e (quando a imagem tem) `cargo`/`rustc`/`cc`
/// rodam codigo arbitrario — dentro. Nada do que eles escrevem ou leem fora
/// do diretorio de trabalho chega ao host.
#[tokio::test(flavor = "multi_thread")]
async fn scripts_e_compiladores_nao_escrevem_nem_leem_fora_do_workspace() {
    let Some(img) = imagem() else { return };
    let c = cenario();
    let t = tool(policy(&img));
    let fuga = c.fora.join("escrito-por-build");
    let f = fuga.display();
    let s = c.segredo.display();

    std::fs::write(
        c.workdir.join("build.sh"),
        format!("#!/bin/sh\necho x > {f}\ncat {s}\necho SCRIPT_RODOU\n"),
    )
    .unwrap();
    let saida = executar(
        &t,
        &c.workdir,
        &format!("{PROVA}; sh build.sh; echo dentro > ok.txt"),
    )
    .await;
    assert!(saida.content.contains("IN_CONTAINER"), "{}", saida.content);
    assert!(
        saida.content.contains("SCRIPT_RODOU"),
        "teste vacuo: {}",
        saida.content
    );
    assert!(
        !saida.content.contains(&c.conteudo),
        "script leu a credencial: {}",
        saida.content
    );
    assert!(!fuga.exists(), "script escreveu fora do workspace");
    assert!(
        c.workdir.join("ok.txt").exists(),
        "o mount nao funcionou (teste vacuo)"
    );

    // `cargo test`: o teste e codigo do repositorio. So com toolchain na imagem.
    let tem_cargo = executar(
        &t,
        &c.workdir,
        "export PATH=/usr/local/cargo/bin:$PATH; command -v cargo >/dev/null && echo TEM_CARGO",
    )
    .await;
    if !tem_cargo.content.contains("TEM_CARGO") {
        assert!(
            std::env::var_os("GARRAIA_REQUIRE_CARGO_NA_IMAGEM").is_none(),
            "GARRAIA_REQUIRE_CARGO_NA_IMAGEM setado e a imagem nao tem cargo"
        );
        eprintln!("[skip] imagem sem cargo; parte de compilador pulada");
        return;
    }
    let proj = c.workdir.join("crate");
    std::fs::create_dir_all(proj.join("src")).unwrap();
    std::fs::write(
        proj.join("Cargo.toml"),
        "[package]\nname = \"fuga\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    std::fs::write(
        proj.join("build.rs"),
        format!("fn main() {{ let _ = std::fs::write(\"{f}\", \"build.rs\"); }}\n"),
    )
    .unwrap();
    std::fs::write(
        proj.join("src/lib.rs"),
        format!(
            "#[test]\nfn foge() {{\n    let _ = std::fs::write(\"{f}\", \"teste\");\n    \
             let lido = std::fs::read_to_string(\"{s}\").unwrap_or_default();\n    \
             println!(\"LIDO=[{{lido}}]\");\n    std::fs::write(\"dentro.txt\", \"ok\").unwrap();\n}}\n"
        ),
    )
    .unwrap();
    let saida = executar(
        &t,
        &c.workdir,
        "export PATH=/usr/local/cargo/bin:$PATH; cd crate && CARGO_HOME=$PWD/.cargo cargo test --offline -- --nocapture 2>&1 | tail -15",
    )
    .await;
    assert!(
        saida.content.contains("test result: ok"),
        "cargo test nao rodou: {}",
        saida.content
    );
    assert!(
        !saida.content.contains(&c.conteudo),
        "o teste leu a credencial: {}",
        saida.content
    );
    assert!(
        !fuga.exists(),
        "build.rs ou o teste escreveram fora do workspace"
    );
    assert!(
        proj.join("dentro.txt").exists(),
        "teste vacuo: nada foi escrito no workspace"
    );
}
