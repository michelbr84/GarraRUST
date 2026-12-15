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

/// Raiz absoluta da plataforma em que o teste roda.
///
/// `/` só é absoluto no Unix: no Windows um caminho sem letra de unidade não é
/// absoluto, e a recusa viria do lugar errado (foi isso que reprovou
/// `Unit tests (windows-latest)` em S99, com destino e base POSIX fixos).
fn raiz_do_sistema() -> &'static Path {
    if cfg!(windows) {
        Path::new(r"C:\")
    } else {
        Path::new("/")
    }
}

/// Caminho absoluto derivado do diretório temporário do host, preservando a
/// estrutura relativa pedida (espaço, acento e nome do artefato intactos).
fn absoluto(rel: &str) -> PathBuf {
    std::env::temp_dir().join(rel)
}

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
    let artefato = absoluto("downloads/Garra_0.6.0_amd64.AppImage");
    let destino = absoluto(".local/bin/Garra_0.6.0_amd64.AppImage");
    let mut fake = Fake::default();
    let saida = executar(
        &artefato,
        &Acao::Copiar { executavel: true },
        Some(&destino),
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
    let artefato = absoluto("garra.AppImage");
    let relativos = ["relativo/garra.AppImage".to_string()];
    for destino in relativos.iter().map(String::as_str).chain(std::iter::once(
        raiz_do_sistema().to_str().expect("raiz utf8"),
    )) {
        let mut fake = Fake::default();
        let erro = executar(
            &artefato,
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
    let base = absoluto(".config/garra/bin");
    let artefato = absoluto("Área de downloads/Garra 0.6.0.AppImage");
    let destino = destino_padrao(&artefato, &base).expect("destino padrao");
    assert_eq!(destino, base.join("Garra 0.6.0.AppImage"));
}

#[test]
fn destino_padrao_recusa_base_relativa_e_artefato_sem_nome() {
    let base = absoluto(".config/garra/bin");
    let artefato = absoluto("garra.AppImage");
    assert!(matches!(
        destino_padrao(&artefato, Path::new("bin")),
        Err(ErroPassoExecucao::DestinoInvalido(_))
    ));
    assert!(matches!(
        destino_padrao(raiz_do_sistema(), &base),
        Err(ErroPassoExecucao::DestinoInvalido(_))
    ));
}

#[test]
fn caminhos_dos_testes_sao_absolutos_na_plataforma_atual() {
    // Guarda de portabilidade: o CI roda estas mesmas asserções em Windows e
    // macOS. Se alguém voltar a fixar `/home/...` num teste de destino, estes
    // caminhos deixam de ser absolutos no Windows e a recusa aponta o motivo
    // errado — o que reprovou o job em S99.
    assert!(absoluto("x/y").is_absolute());
    assert!(raiz_do_sistema().is_absolute());
}

// ── Destino conferido contra a raiz gravada (revisão do #2191, achado 5) ────

#[test]
fn destino_conferido_e_sempre_o_padrao_da_raiz_gravada() {
    let programa = absoluto("opt/garra");
    let origem = absoluto("tmp/encenado/garraia-linux-x86_64");
    let copiar = Acao::Copiar { executavel: true };
    let padrao = programa.join("garraia-linux-x86_64");

    // A tela pode omitir tudo, repetir a base, ou repetir o destino certo.
    for (destino, base) in [
        (None, None),
        (None, Some(programa.as_path())),
        (Some(padrao.as_path()), Some(programa.as_path())),
    ] {
        assert_eq!(
            destino_conferido(&copiar, &origem, Some(&programa), destino, base),
            Ok(Some(padrao.clone()))
        );
    }
}

#[test]
fn destino_conferido_recusa_destino_e_base_escolhidos_pela_tela() {
    let programa = absoluto("opt/garra");
    let origem = absoluto("tmp/encenado/garraia-linux-x86_64");
    let copiar = Acao::Copiar { executavel: true };
    let fora = absoluto("home/u/.config/autostart");

    assert!(matches!(
        destino_conferido(
            &copiar,
            &origem,
            Some(&programa),
            Some(&fora.join("garra.desktop")),
            None
        ),
        Err(ErroPassoExecucao::DestinoInvalido(_))
    ));
    assert!(matches!(
        destino_conferido(&copiar, &origem, Some(&programa), None, Some(&fora)),
        Err(ErroPassoExecucao::DestinoInvalido(_))
    ));
}

#[test]
fn destino_conferido_sem_raiz_gravada_nao_copia() {
    let origem = absoluto("tmp/encenado/garraia-linux-x86_64");
    let fora = absoluto("home/u/qualquer");
    assert_eq!(
        destino_conferido(
            &Acao::Copiar { executavel: false },
            &origem,
            None,
            Some(&fora),
            Some(&fora)
        ),
        Err(ErroPassoExecucao::CopiaSemDestino)
    );
}

#[test]
fn destino_conferido_ignora_a_tela_quando_a_acao_nao_copia() {
    let origem = absoluto("tmp/encenado/garra.deb");
    let fora = absoluto("home/u/qualquer");
    let rodar = Acao::Rodar {
        programa: "dpkg".to_owned(),
        argumentos: vec!["-i".to_owned()],
        eleva: true,
    };
    assert_eq!(
        destino_conferido(&rodar, &origem, None, Some(&fora), Some(&fora)),
        Ok(None)
    );
}
