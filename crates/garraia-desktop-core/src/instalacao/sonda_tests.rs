//! Testes da sondagem do sistema (#2085, S02).
//!
//! O executor real é substituído por um falso que devolve saídas gravadas; a
//! única exceção é a recusa de programa não permitido, que é verificada no
//! executor real sem iniciar processo nenhum.

use super::sonda::*;
use crate::instalacao::{Origem, classificar};
use crate::locate::Platform;
use std::cell::RefCell;
use std::path::Path;

type Chave = (String, Vec<String>);
type Resposta = (Chave, Result<Saida, ErroSonda>);

struct Fake {
    respostas: Vec<Resposta>,
    chamadas: RefCell<Vec<(String, Vec<String>)>>,
}

impl Fake {
    fn new() -> Self {
        Self {
            respostas: Vec::new(),
            chamadas: RefCell::new(Vec::new()),
        }
    }

    fn respondendo(
        mut self,
        programa: &str,
        args: &[&str],
        saida: Result<Saida, ErroSonda>,
    ) -> Self {
        self.respostas.push((
            (
                programa.to_string(),
                args.iter().map(|a| a.to_string()).collect(),
            ),
            saida,
        ));
        self
    }

    fn chamadas(&self) -> Vec<(String, Vec<String>)> {
        self.chamadas.borrow().clone()
    }
}

impl Executor for Fake {
    fn executar(&self, programa: &str, args: &[&str]) -> Result<Saida, ErroSonda> {
        let chave = (
            programa.to_string(),
            args.iter().map(|a| a.to_string()).collect::<Vec<_>>(),
        );
        self.chamadas.borrow_mut().push(chave.clone());
        self.respostas
            .iter()
            .find(|(k, _)| *k == chave)
            .map(|(_, v)| v.clone())
            .unwrap_or_else(|| panic!("comando nao previsto no teste: {programa} {args:?}"))
    }
}

fn ok(codigo: i32) -> Result<Saida, ErroSonda> {
    Ok(Saida {
        codigo: Some(codigo),
        stdout: String::new(),
        stderr: String::new(),
    })
}

const EXE: &str = "/usr/bin/garraia-desktop";

// ---------------------------------------------------------------------------
// Tradução do código de saída
// ---------------------------------------------------------------------------

#[test]
fn codigo_zero_e_propriedade_e_codigo_um_e_ausencia() {
    assert!(matches!(
        interpretar_pertence("dpkg", &ok(0).unwrap()),
        Ok(true)
    ));
    assert!(matches!(
        interpretar_pertence("dpkg", &ok(1).unwrap()),
        Ok(false)
    ));
}

#[test]
fn codigo_diferente_de_zero_e_um_e_indeterminado() {
    let saida = Saida {
        codigo: Some(2),
        stdout: String::new(),
        stderr: "dpkg: erro ao ler a base\n".into(),
    };
    match interpretar_pertence("dpkg", &saida) {
        Err(ErroSonda::CodigoInesperado {
            programa,
            codigo,
            stderr,
        }) => {
            assert_eq!(programa, "dpkg");
            assert_eq!(codigo, Some(2));
            assert!(stderr.contains("erro ao ler a base"));
        }
        outro => panic!("esperava indeterminado, veio {outro:?}"),
    }
}

#[test]
fn processo_morto_por_sinal_e_indeterminado() {
    let saida = Saida {
        codigo: None,
        stdout: String::new(),
        stderr: String::new(),
    };
    assert!(matches!(
        interpretar_pertence("rpm", &saida),
        Err(ErroSonda::CodigoInesperado { codigo: None, .. })
    ));
}

// ---------------------------------------------------------------------------
// Linux: dpkg + rpm
// ---------------------------------------------------------------------------

#[test]
fn dpkg_proprietario_e_rpm_nao_classifica_deb() {
    let fake = Fake::new()
        .respondendo("dpkg", &["-S", EXE], ok(0))
        .respondendo("rpm", &["-qf", EXE], ok(1));
    let dicas = dicas_linux(&fake, Path::new(EXE), None).expect("sondagem completa");
    assert!(dicas.dpkg_dono);
    assert!(!dicas.rpm_dono);
    assert_eq!(
        classificar(Platform::Linux, Path::new(EXE), &dicas),
        Origem::Deb
    );
}

#[test]
fn dois_gerenciadores_reivindicando_vira_origem_desconhecida_fail_closed() {
    let fake = Fake::new()
        .respondendo("dpkg", &["-S", EXE], ok(0))
        .respondendo("rpm", &["-qf", EXE], ok(0));
    let dicas = dicas_linux(&fake, Path::new(EXE), None).expect("sondagem completa");
    assert_eq!(
        classificar(Platform::Linux, Path::new(EXE), &dicas),
        Origem::Desconhecida
    );
}

#[test]
fn nenhum_gerenciador_reivindica_e_instalacao_direta() {
    let fake = Fake::new()
        .respondendo("dpkg", &["-S", EXE], ok(1))
        .respondendo("rpm", &["-qf", EXE], ok(1));
    let dicas = dicas_linux(&fake, Path::new(EXE), None).expect("sondagem completa");
    assert_eq!(
        classificar(Platform::Linux, Path::new(EXE), &dicas),
        Origem::InstalacaoDireta
    );
}

#[test]
fn dpkg_indisponivel_nao_vira_nao_proprietario() {
    let fake = Fake::new()
        .respondendo(
            "dpkg",
            &["-S", EXE],
            Err(ErroSonda::Indisponivel {
                programa: "dpkg".into(),
                detalhe: "not found".into(),
            }),
        )
        .respondendo("rpm", &["-qf", EXE], ok(1));
    match dicas_linux(&fake, Path::new(EXE), None) {
        Err(ErroSonda::Indisponivel { programa, .. }) => assert_eq!(programa, "dpkg"),
        outro => panic!("esperava Indisponivel, veio {outro:?}"),
    }
}

#[test]
fn gerenciador_ausente_conta_como_nao_proprietario() {
    // Debian nao traz `rpm`: um gerenciador que nao existe nao pode ser dono.
    // Isso e diferente de um gerenciador presente que falhou (indeterminado).
    let fake = Fake::new()
        .respondendo("dpkg", &["-S", EXE], ok(0))
        .respondendo(
            "rpm",
            &["-qf", EXE],
            Err(ErroSonda::NaoInstalado {
                programa: "rpm".into(),
            }),
        );
    let dicas = dicas_linux(&fake, Path::new(EXE), None).expect("sondagem completa");
    assert!(dicas.dpkg_dono);
    assert!(!dicas.rpm_dono);
    assert_eq!(
        classificar(Platform::Linux, Path::new(EXE), &dicas),
        Origem::Deb
    );
}

#[test]
fn erro_de_um_gerenciador_nao_consulta_o_outro_como_se_soubesse() {
    let fake = Fake::new().respondendo(
        "dpkg",
        &["-S", EXE],
        Err(ErroSonda::CodigoInesperado {
            programa: "dpkg".into(),
            codigo: Some(2),
            stderr: "base corrompida".into(),
        }),
    );
    assert!(dicas_linux(&fake, Path::new(EXE), None).is_err());
    // A sonda parou no primeiro erro em vez de inventar o resultado do rpm.
    assert_eq!(fake.chamadas().len(), 1);
}

#[test]
fn appimage_exportado_vence_os_gerenciadores() {
    let fake = Fake::new()
        .respondendo("dpkg", &["-S", EXE], ok(1))
        .respondendo("rpm", &["-qf", EXE], ok(1));
    let dicas = dicas_linux(
        &fake,
        Path::new(EXE),
        Some(Path::new("/home/u/Garra-0.6.0.AppImage")),
    )
    .expect("sondagem completa");
    assert_eq!(
        classificar(Platform::Linux, Path::new(EXE), &dicas),
        Origem::AppImage
    );
}

// ---------------------------------------------------------------------------
// macOS
// ---------------------------------------------------------------------------

#[test]
fn executavel_dentro_de_componente_app_e_dmg() {
    let dicas = dicas_macos(Path::new(
        "/Applications/Garra.app/Contents/MacOS/garraia-desktop",
    ));
    assert!(dicas.dentro_de_app_macos);
}

#[test]
fn nome_com_app_no_meio_nao_e_bundle() {
    // `/x/Garra.app.d/bin` não está DENTRO de um bundle: só o componente
    // inteiro `*.app` conta. `contains(".app")` erraria aqui.
    let dicas = dicas_macos(Path::new("/x/Garra.app.d/garraia-desktop"));
    assert!(!dicas.dentro_de_app_macos);
    // Qualquer componente que TERMINE em `.app` é um bundle no macOS, mesmo
    // com hífen no nome: `/Applications/garraia-desktop.app` é um bundle.
    let dicas = dicas_macos(Path::new("/x/garraia-desktop.app/garraia-desktop"));
    assert!(dicas.dentro_de_app_macos);
}

// ---------------------------------------------------------------------------
// Windows
// ---------------------------------------------------------------------------

#[test]
fn registro_de_maquina_encontrado_marca_msi() {
    let fake = Fake::new().respondendo(
        "reg",
        &[
            "query",
            r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
            "/s",
            "/f",
            "Garra",
        ],
        ok(0),
    );
    let dicas = dicas_windows(&fake, "Garra").expect("sondagem completa");
    assert!(dicas.msi_registrado);
    assert_eq!(
        classificar(Platform::Windows, Path::new(r"C:\Garra\garra.exe"), &dicas),
        Origem::Msi
    );
}

#[test]
fn registro_ausente_nao_marca_msi_e_classifica_nsis() {
    let fake = Fake::new().respondendo(
        "reg",
        &[
            "query",
            r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
            "/s",
            "/f",
            "Garra",
        ],
        ok(1),
    );
    let dicas = dicas_windows(&fake, "Garra").expect("sondagem completa");
    assert!(!dicas.msi_registrado);
    assert_eq!(
        classificar(Platform::Windows, Path::new(r"C:\Garra\garra.exe"), &dicas),
        Origem::Nsis
    );
}

#[test]
fn nome_do_produto_com_espaco_vai_como_um_argumento_so() {
    let fake = Fake::new().respondendo(
        "reg",
        &[
            "query",
            r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
            "/s",
            "/f",
            "Garra Desktop",
        ],
        ok(1),
    );
    dicas_windows(&fake, "Garra Desktop").expect("sondagem completa");
    let chamadas = fake.chamadas();
    assert_eq!(chamadas.len(), 1);
    assert_eq!(chamadas[0].1.len(), 5);
    assert_eq!(chamadas[0].1[4], "Garra Desktop");
}

// ---------------------------------------------------------------------------
// Executor real
// ---------------------------------------------------------------------------

#[test]
fn executor_real_recusa_programa_fora_da_lista_sem_iniciar_processo() {
    let erro = ExecutorProcesso
        .executar("sh", &["-c", "echo nao-deveria-rodar"])
        .expect_err("programa fora da lista tem de ser recusado");
    match erro {
        ErroSonda::NaoAutorizado { programa } => assert_eq!(programa, "sh"),
        outro => panic!("esperava NaoAutorizado, veio {outro:?}"),
    }
}

#[test]
fn appimage_vazio_no_ambiente_nao_conta() {
    // Função de ambiente lê `$APPIMAGE` de verdade; aqui só provamos o
    // contrato documentado quando a variável não está presente.
    if std::env::var_os("APPIMAGE").is_none() {
        assert_eq!(appimage_do_ambiente(), None);
    }
}
