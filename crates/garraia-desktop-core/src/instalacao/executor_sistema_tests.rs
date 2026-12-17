//! Testes do executor real do passo de instalação (#2085, S100).
//!
//! O executor de S99 é um trait: a casca decide *o que* fazer e o trait isola
//! a regra. Falta o objeto que fala com o sistema. Ele tem duas obrigações que
//! um teste com `Fake` não prova:
//!
//! - **argv literal, sem shell**: um argumento com `;` não pode virar comando.
//!   O teste roda o próprio binário de teste (caminho absoluto conhecido) com
//!   um argumento que criaria um arquivo marcador se houvesse shell no meio.
//! - **cópia não deixa o produto inutilizável**: o destino ganha o bit de
//!   execução no Unix e a base (`~/.config/garra/bin`) é criada quando não
//!   existe — copiar sem diretório falharia na primeira instalação limpa.

use super::executor_sistema::ExecutorDoSistema;
use super::passo_execucao::Executor;
use std::path::{Path, PathBuf};

/// Diretório de trabalho exclusivo do teste, removido no fim.
struct Area(PathBuf);

impl Area {
    fn nova(nome: &str) -> Self {
        let base = std::env::temp_dir().join(format!(
            "garra-exec-{}-{}-{}",
            std::process::id(),
            nome,
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&base).expect("cria area do teste");
        Area(base)
    }

    fn caminho(&self, rel: &str) -> PathBuf {
        self.0.join(rel)
    }
}

impl Drop for Area {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn copia_cria_a_base_inexistente_e_preserva_os_bytes() {
    let area = Area::nova("copia");
    let origem = area.caminho("Garra_0.6.0_amd64.AppImage");
    let conteudo: Vec<u8> = (0..=255u8).cycle().take(4096).collect();
    std::fs::write(&origem, &conteudo).expect("escreve artefato");

    // Dois níveis que ainda não existem: é o caso da instalação limpa.
    let destino = area.caminho("config/garra/bin/Garra_0.6.0_amd64.AppImage");
    let mut executor = ExecutorDoSistema;
    executor
        .copiar(&origem, &destino, false)
        .expect("copia para base nova");

    assert_eq!(
        std::fs::read(&destino).expect("le destino"),
        conteudo,
        "bytes do artefato tem de chegar intactos"
    );
}

#[cfg(unix)]
#[test]
fn copia_marca_executavel_quando_pedido() {
    use std::os::unix::fs::PermissionsExt;

    let area = Area::nova("modo");
    let origem = area.caminho("garra.AppImage");
    std::fs::write(&origem, b"#!/bin/sh\necho ok\n").expect("escreve artefato");
    let destino = area.caminho("bin/garra.AppImage");

    let mut executor = ExecutorDoSistema;
    executor
        .copiar(&origem, &destino, true)
        .expect("copia executavel");
    let modo = std::fs::metadata(&destino)
        .expect("metadata")
        .permissions()
        .mode();
    assert_ne!(
        modo & 0o111,
        0,
        "bit de execucao tem de estar ligado: {modo:o}"
    );

    // E o pedido oposto não liga o bit: copiar não é chmod cego.
    let sem_bit = area.caminho("bin/nao-executavel.AppImage");
    executor
        .copiar(&origem, &sem_bit, false)
        .expect("copia comum");
    let modo = std::fs::metadata(&sem_bit)
        .expect("metadata")
        .permissions()
        .mode();
    assert_eq!(
        modo & 0o111,
        0,
        "sem pedido, nada de bit de execucao: {modo:o}"
    );
}

#[test]
fn rodar_executa_o_proprio_binario_de_teste_sem_shell() {
    let exe = std::env::current_exe().expect("binario de teste");
    let mut executor = ExecutorDoSistema;
    // `--list` é aceito pelo harness de teste: exit 0 prova que o processo
    // rodou de verdade, com argv passado pelo sistema.
    executor
        .rodar(&exe.to_string_lossy(), &["--list".to_string()])
        .expect("roda o proprio binario");
}

#[test]
fn argumento_com_separador_de_comando_nao_e_interpretado_por_shell() {
    let area = Area::nova("shell");
    let marcador = area.caminho("marcador");
    let exe = std::env::current_exe().expect("binario de teste");

    // Se houver shell no caminho, isso vira `... ; /usr/bin/touch marcador` e
    // o arquivo aparece. Sem shell, é UM argumento inválido e o processo falha.
    let perigoso = format!(
        "--list; /usr/bin/touch {}",
        marcador.to_string_lossy().replace(' ', "\\ ")
    );
    let mut executor = ExecutorDoSistema;
    let resultado = executor.rodar(&exe.to_string_lossy(), &[perigoso]);

    assert!(
        !marcador.exists(),
        "argumento virou comando: houve shell no caminho"
    );
    assert!(
        resultado.is_err(),
        "argumento desconhecido tem de virar erro de execucao, veio {resultado:?}"
    );
}

#[test]
fn programa_inexistente_vira_erro_sem_panico() {
    let mut executor = ExecutorDoSistema;
    let erro = executor
        .rodar("/caminho/que/nao/existe/garra", &[])
        .expect_err("programa ausente tem de falhar");
    assert!(
        erro.contains("nao foi possivel iniciar"),
        "mensagem tem de dizer que o processo nao iniciou: {erro}"
    );
}

#[test]
fn copia_de_origem_ausente_nao_cria_destino_vazio() {
    let area = Area::nova("origem-ausente");
    let origem = area.caminho("nao-existe.AppImage");
    let destino = area.caminho("bin/garra.AppImage");

    let mut executor = ExecutorDoSistema;
    assert!(executor.copiar(&origem, &destino, true).is_err());
    assert!(
        !Path::new(&destino).exists(),
        "nao pode sobrar destino vazio"
    );
}

#[test]
fn executar_instalacao_copia_de_verdade_para_o_destino_do_usuario() {
    let area = Area::nova("executa-copia");
    let origem = area.caminho("downloads/Garra_0.6.0_amd64.AppImage");
    std::fs::create_dir_all(origem.parent().expect("pai")).expect("cria downloads");
    std::fs::write(&origem, b"appimage-bytes").expect("escreve artefato");
    let destino = area.caminho("config/garra/bin/Garra_0.6.0_amd64.AppImage");

    let saida = super::executor_sistema::executar_instalacao(
        &origem,
        &super::aplicacao::Acao::Copiar { executavel: true },
        Some(&destino),
    )
    .expect("executa a copia");

    assert_eq!(
        saida,
        super::passo_execucao::Executado::Copiado {
            destino: destino.clone(),
            executavel: true,
        }
    );
    assert_eq!(
        std::fs::read(&destino).expect("le destino"),
        b"appimage-bytes"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let modo = std::fs::metadata(&destino)
            .expect("metadata")
            .permissions()
            .mode();
        assert_ne!(modo & 0o111, 0, "instalado tem de ser executavel: {modo:o}");
    }
}

#[test]
fn executar_instalacao_recusa_elevacao_antes_de_chamar_o_sistema() {
    let area = Area::nova("executa-eleva");
    let origem = area.caminho("garra.deb");
    std::fs::write(&origem, b"deb").expect("escreve");
    let acao = super::aplicacao::Acao::Rodar {
        programa: "/bin/false".into(),
        argumentos: vec![],
        eleva: true,
    };
    let erro = super::executor_sistema::executar_instalacao(&origem, &acao, None)
        .expect_err("elevacao nao passa pelo executor comum");
    assert_eq!(
        erro,
        super::passo_execucao::ErroPassoExecucao::ElevacaoNecessaria
    );
}

#[test]
fn a_acao_chega_da_tela_no_mesmo_formato_que_a_casca_serializa() {
    // O contrato IPC do Setup usa `tipo` + snake_case. Se o comando aceitar um
    // formato e a tela mandar outro, a execução nunca começa — e o teste de
    // unidade do núcleo não cobriria isso porque o shell não compila no host.
    let json = r#"{"tipo":"copiar","executavel":true}"#;
    let acao: super::aplicacao::Acao = serde_json::from_str(json).expect("acao da tela");
    assert_eq!(acao, super::aplicacao::Acao::Copiar { executavel: true });

    let rodar =
        r#"{"tipo":"rodar","programa":"dpkg","argumentos":["-i","/tmp/g.deb"],"eleva":true}"#;
    let acao: super::aplicacao::Acao = serde_json::from_str(rodar).expect("rodar da tela");
    assert!(acao.eleva(), "elevacao da tela tem de sobreviver ao parse");

    let saida = super::passo_execucao::Executado::Rodado {
        programa: "dpkg".into(),
        argumentos: vec!["-i".into()],
    };
    let texto = serde_json::to_string(&saida).expect("saida serializavel");
    assert!(
        texto.contains("\"tipo\":\"rodado\""),
        "saida para a tela: {texto}"
    );
}
