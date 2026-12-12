//! Testes da execução do passo de instalação (#2085, S99).
//!
//! A tela já sabe *qual* ação executar (`passo_instalacao`) e a casca já
//! recusa instalar sem assinatura válida. Falta o passo que **executa** — e é
//! ali que mora o risco: um `Rodar { eleva: true }` despachado pelo executor
//! comum viraria `dpkg` sem privilégio (falha confusa) ou uma elevação
//! silenciosa (pior). Estes testes fixam três coisas que a casca não pode
//! decidir sozinha:
//!
//! - ação que eleva **não** é executada pelo executor comum — devolve
//!   `ElevacaoNecessaria` sem tocar em processo nenhum;
//! - argv é literal: caminho com espaço e Unicode chega ao processo como UM
//!   argumento, sem shell no meio;
//! - cópia exige destino absoluto com nome de arquivo; destino ausente ou
//!   relativo recusa antes de copiar.

use super::aplicacao::Acao;
use super::passo_execucao::*;
use std::path::{Path, PathBuf};

/// Executor falso: registra o que a casca mandaria fazer, sem executar nada.
#[derive(Default)]
struct Fake {
    rodados: Vec<(String, Vec<String>)>,
    copiados: Vec<(PathBuf, PathBuf, bool)>,
    falha: Option<String>,
}

impl Executor for Fake {
    fn rodar(&mut self, programa: &str, argumentos: &[String]) -> Result<(), String> {
        if let Some(e) = &self.falha {
            return Err(e.clone());
        }
        self.rodados
            .push((programa.to_string(), argumentos.to_vec()));
        Ok(())
    }

    fn copiar(&mut self, origem: &Path, destino: &Path, executavel: bool) -> Result<(), String> {
        if let Some(e) = &self.falha {
            return Err(e.clone());
        }
        self.copiados
            .push((origem.to_path_buf(), destino.to_path_buf(), executavel));
        Ok(())
    }
}

fn deb_elevando() -> Acao {
    Acao::Rodar {
        programa: "dpkg".into(),
        argumentos: vec!["-i".into(), "/tmp/garra.deb".into()],
        eleva: true,
    }
}

#[test]
fn acao_que_eleva_nao_e_executada_pelo_executor_comum() {
    // Elevar é decisão do passo aprovado, não do executor: aqui a resposta é
    // recusa, e nenhum processo pode ter sido chamado.
    let artefato = Path::new("/tmp/garra.deb");
    let mut fake = Fake::default();
    let erro = executar(artefato, &deb_elevando(), None, &mut fake);
    assert_eq!(erro, Err(ErroPassoExecucao::ElevacaoNecessaria));
    assert!(fake.rodados.is_empty(), "nada pode ser executado");
    assert!(fake.copiados.is_empty());
}

#[test]
fn nsis_roda_com_caminho_com_espaco_e_unicode_como_um_argumento() {
    // O nome do asset oficial pode vir de um diretório com acento e espaço.
    // Se a casca montasse linha de shell, isso viraria dois argumentos.
    let caminho = "/home/michel/Área de Trabalho/Garra Setup/Garra_0.6.0-setup.exe";
    let acao = Acao::Rodar {
        programa: caminho.into(),
        argumentos: vec!["/S".into()],
        eleva: false,
    };
    let mut fake = Fake::default();
    let saida = executar(Path::new(caminho), &acao, None, &mut fake).expect("nsis roda");
    assert_eq!(
        fake.rodados,
        vec![(caminho.to_string(), vec!["/S".to_string()])]
    );
    assert_eq!(
        saida,
        Executado::Rodado {
            programa: caminho.to_string(),
            argumentos: vec!["/S".into()],
        }
    );
}

#[test]
fn appimage_copia_para_o_destino_pedido_marcando_executavel() {
    let artefato = Path::new("/tmp/downloads/Garra_0.6.0_amd64.AppImage");
    let destino = Path::new("/home/michel/.local/bin/Garra_0.6.0_amd64.AppImage");
    let mut fake = Fake::default();
    let saida = executar(
        artefato,
        &Acao::Copiar { executavel: true },
        Some(destino),
        &mut fake,
    )
    .expect("copia appimage");
    assert_eq!(
        fake.copiados,
        vec![(artefato.to_path_buf(), destino.to_path_buf(), true)]
    );
    assert_eq!(
        saida,
        Executado::Copiado {
            destino: destino.to_path_buf(),
            executavel: true,
        }
    );
}

#[test]
fn copia_sem_destino_recusa_antes_de_tocar_em_arquivo() {
    let artefato = Path::new("/tmp/garra.AppImage");
    let mut fake = Fake::default();
    let erro = executar(
        artefato,
        &Acao::Copiar { executavel: true },
        None,
        &mut fake,
    );
    assert_eq!(erro, Err(ErroPassoExecucao::CopiaSemDestino));
    assert!(fake.copiados.is_empty());
}

#[test]
fn copia_para_destino_relativo_ou_sem_nome_recusa() {
    let artefato = Path::new("/tmp/garra.AppImage");
    for destino in ["relativo/garra.AppImage", "/"] {
        let mut fake = Fake::default();
        let erro = executar(
            artefato,
            &Acao::Copiar { executavel: true },
            Some(Path::new(destino)),
            &mut fake,
        );
        assert!(
            matches!(erro, Err(ErroPassoExecucao::DestinoInvalido(_))),
            "destino {destino:?} tinha de ser recusado, veio {erro:?}"
        );
        assert!(fake.copiados.is_empty());
    }
}

#[test]
fn montar_dmg_chama_o_programa_sem_elevar() {
    let argumentos = vec![
        "attach".to_string(),
        "/tmp/Garra_0.6.0.dmg".to_string(),
        "-nobrowse".to_string(),
    ];
    let acao = Acao::Montar {
        programa: "hdiutil".into(),
        argumentos: argumentos.clone(),
    };
    let mut fake = Fake::default();
    let saida =
        executar(Path::new("/tmp/Garra_0.6.0.dmg"), &acao, None, &mut fake).expect("monta dmg");
    assert_eq!(
        fake.rodados,
        vec![("hdiutil".to_string(), argumentos.clone())]
    );
    assert_eq!(
        saida,
        Executado::Montado {
            programa: "hdiutil".into(),
            argumentos,
        }
    );
}

#[test]
fn falha_do_executor_nao_vira_sucesso() {
    let acao = Acao::Rodar {
        programa: "dpkg".into(),
        argumentos: vec!["-i".into(), "/tmp/garra.deb".into()],
        eleva: false,
    };
    let mut fake = Fake {
        falha: Some("disco cheio".into()),
        ..Fake::default()
    };
    let erro = executar(Path::new("/tmp/garra.deb"), &acao, None, &mut fake);
    assert_eq!(erro, Err(ErroPassoExecucao::Executor("disco cheio".into())));
}

#[test]
fn destino_padrao_preserva_o_nome_do_artefato_e_um_argumento_so() {
    // A base é o diretório do produto; o nome vem do artefato oficial, com
    // espaço/acento intactos. Renomear perderia a identidade do pacote.
    let base = Path::new("/home/michel/.config/garra/bin");
    let artefato = Path::new("/tmp/Área de downloads/Garra 0.6.0.AppImage");
    let destino = destino_padrao(artefato, base).expect("destino padrao");
    assert_eq!(
        destino,
        Path::new("/home/michel/.config/garra/bin/Garra 0.6.0.AppImage")
    );
}

#[test]
fn destino_padrao_recusa_base_relativa_e_artefato_sem_nome() {
    let artefato = Path::new("/tmp/garra.AppImage");
    assert!(matches!(
        destino_padrao(artefato, Path::new("bin")),
        Err(ErroPassoExecucao::DestinoInvalido(_))
    ));
    assert!(matches!(
        destino_padrao(Path::new("/"), Path::new("/home/michel/.config/garra/bin")),
        Err(ErroPassoExecucao::DestinoInvalido(_))
    ));
}
