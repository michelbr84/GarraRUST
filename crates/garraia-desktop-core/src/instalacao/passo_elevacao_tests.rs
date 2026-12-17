//! Testes do passo aprovado de elevação (#2085, S104).
//!
//! O executor comum já recusa `Rodar { eleva: true }` (`ElevacaoNecessaria`).
//! Falta o outro lado: **quem** eleva, com que argv e depois de qual gesto.
//! Estes testes fixam o contrato que a casca não pode decidir sozinha:
//!
//! - ação que **não** pede elevação nunca chega ao elevador (senha pedida onde
//!   não é necessária ensina a digitar senha sem ler);
//! - o argv da ação chega ao processo elevado **idêntico**, sem passar por
//!   concatenação de shell: o caminho do artefato vira um argumento só;
//! - macOS e Windows citam cada argumento antes de entregar ao mecanismo
//!   elevado (osascript / PowerShell), com teste de ida-e-volta do
//!   tokenizador — argumento hostil continua dado, nunca comando;
//! - achado de revisão: nada do texto da ação é interpolado no script
//!   (osascript) — os argumentos vão por `argv`, citados em runtime.

use super::aplicacao::Acao;
use super::passo_elevacao::*;

/// Elevador falso: registra o que seria entregue ao sistema, sem elevar nada.
#[derive(Default)]
struct FakeElevador {
    chamadas: Vec<Elevacao>,
    falha: Option<String>,
}

impl Elevador for FakeElevador {
    fn elevar(&mut self, elevacao: &Elevacao) -> Result<(), String> {
        self.chamadas.push(elevacao.clone());
        match &self.falha {
            Some(e) => Err(e.clone()),
            None => Ok(()),
        }
    }
}

fn rodar_que_eleva(programa: &str, argumentos: &[&str]) -> Acao {
    Acao::Rodar {
        programa: programa.to_string(),
        argumentos: argumentos.iter().map(|s| s.to_string()).collect(),
        eleva: true,
    }
}

/// Tokenizador POSIX mínimo, só para conferir a ida-e-volta da citação do
/// AppleScript: devolve os palavras como o shell as entenderia, ou `None` se
/// houver aspas abertas (o que já seria falha de citação).
fn palavras_posix(linha: &str) -> Option<Vec<String>> {
    let mut palavras = Vec::new();
    let mut atual = String::new();
    let mut tem = false;
    let mut dentro = false;
    let mut chars = linha.chars().peekable();
    while let Some(c) = chars.next() {
        if dentro {
            if c == '\'' {
                dentro = false;
            } else {
                atual.push(c);
            }
        } else {
            match c {
                '\'' => {
                    dentro = true;
                    tem = true;
                }
                ' ' | '\t' | '\n' => {
                    if tem {
                        palavras.push(std::mem::take(&mut atual));
                        tem = false;
                    }
                }
                '\\' => {
                    if let Some(prox) = chars.next() {
                        atual.push(prox);
                        tem = true;
                    }
                }
                _ => {
                    atual.push(c);
                    tem = true;
                }
            }
        }
    }
    if dentro {
        return None;
    }
    if tem {
        palavras.push(atual);
    }
    Some(palavras)
}

/// `quoted form of` do AppleScript: `'` vira `'\''`, o resto fica literal
/// entre aspas simples.
fn quoted_form(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

#[test]
fn acao_que_nao_pede_elevacao_nao_chega_ao_elevador() {
    let mut fake = FakeElevador::default();
    for acao in [
        Acao::Rodar {
            programa: "/usr/bin/dpkg".into(),
            argumentos: vec!["-i".into(), "/tmp/x.deb".into()],
            eleva: false,
        },
        Acao::Copiar { executavel: true },
        Acao::Montar {
            programa: "hdiutil".into(),
            argumentos: vec!["attach".into(), "/tmp/g.dmg".into()],
        },
    ] {
        for p in [Plataforma::Linux, Plataforma::MacOs, Plataforma::Windows] {
            let r = elevar(&acao, p, &mut fake);
            assert_eq!(
                r.unwrap_err(),
                ErroElevacao::NaoPrecisaElevar,
                "acao sem elevacao nao pode elevar ({p:?})"
            );
        }
    }
    assert!(fake.chamadas.is_empty(), "elevador nao pode ser chamado");
}

#[test]
fn linux_usa_pkexec_e_argv_identico_a_acao() {
    let acao = rodar_que_eleva("/usr/bin/rpm", &["-U", "/tmp/Garra Setup/Garra Ação.rpm"]);
    let e = preparar(&acao, Plataforma::Linux).expect("elevacao valida");
    assert_eq!(e.programa, "pkexec");
    assert_eq!(
        e.argumentos,
        vec![
            "--".to_string(),
            "/usr/bin/rpm".to_string(),
            "-U".to_string(),
            "/tmp/Garra Setup/Garra Ação.rpm".to_string()
        ],
        "argv do pacote chega literal depois de --"
    );
}

#[test]
fn linux_recusa_programa_vazio() {
    let acao = rodar_que_eleva("", &["-i"]);
    assert_eq!(
        preparar(&acao, Plataforma::Linux).unwrap_err(),
        ErroElevacao::ProgramaVazio
    );
}

#[test]
fn macos_entrega_argumentos_por_argv_e_script_nao_interpola() {
    let hostil = "x'; rm -rf / # $(id) `id`";
    let acao = rodar_que_eleva(
        "/usr/bin/installer",
        &["-pkg", hostil, "/tmp/Garra Setup.pkg"],
    );
    let e = preparar(&acao, Plataforma::MacOs).expect("elevacao valida");
    assert_eq!(e.programa, "osascript");
    assert_eq!(e.argumentos[0], "-e");
    let script = &e.argumentos[1];
    assert_eq!(e.argumentos[2], "--", "inline -e exige -- antes dos argv");
    assert_eq!(
        e.argumentos[3..].to_vec(),
        vec![
            "/usr/bin/installer".to_string(),
            "-pkg".to_string(),
            hostil.to_string(),
            "/tmp/Garra Setup.pkg".to_string()
        ],
        "argumentos da acao vao por argv, sem citacao previa"
    );
    assert!(script.contains("on run argv"), "script le argv");
    assert!(script.contains("quoted form of"), "cita em runtime");
    assert!(
        script.contains("with administrator privileges"),
        "pede elevacao ao macOS"
    );
    assert!(
        !script.contains(hostil) && !script.contains("rm -rf"),
        "script nao pode conter texto da acao"
    );
    // Ida-e-volta da citação que o script aplica: cada argumento continua um
    // argumento só, com o conteúdo original intacto.
    let linha = e.argumentos[3..]
        .iter()
        .map(|a| quoted_form(a))
        .collect::<Vec<_>>()
        .join(" ");
    assert_eq!(
        palavras_posix(&linha).expect("citacao fechada"),
        e.argumentos[3..].to_vec(),
        "quoted form preserva cada argumento"
    );
    assert!(
        !palavras_posix(&linha).unwrap().contains(&"id".to_string()),
        "comando plantar nao vira palavra"
    );
}

#[test]
fn windows_powershell_cita_literais_e_repassa_argv() {
    let hostil = "O'Brien $(calc) `id`";
    let acao = rodar_que_eleva(r"C:\Program Files\Garra\Garra Setup.exe", &["/S", hostil]);
    let e = preparar(&acao, Plataforma::Windows).expect("elevacao valida");
    assert_eq!(e.programa, "powershell");
    assert_eq!(
        e.argumentos[..3].to_vec(),
        vec![
            "-NoProfile".to_string(),
            "-NonInteractive".to_string(),
            "-Command".to_string()
        ]
    );
    let script = e.argumentos.last().unwrap();
    assert!(script.contains("Start-Process"), "usa Start-Process");
    assert!(script.contains("-Verb RunAs"), "pede elevacao");
    assert!(
        script.contains(r#"'/S "O''Brien $(calc) `id`"'"#),
        "aspas dobradas e argumento com espaco citado pelo Windows: {script}"
    );
    assert!(
        !script.contains("'O'Brien"),
        "literal com apóstrofo nao pode fechar a aspa"
    );
    assert!(
        script.contains(r#"'C:\Program Files\Garra\Garra Setup.exe'"#),
        "programa com espaco fica literal"
    );
}

#[test]
fn eleva_entrega_a_mesma_estrutura_e_propaga_falha_do_sistema() {
    let acao = rodar_que_eleva("/usr/bin/dpkg", &["-i", "/tmp/x.deb"]);
    let mut fake = FakeElevador::default();
    let e = elevar(&acao, Plataforma::Linux, &mut fake).expect("elevacao aceita");
    assert_eq!(fake.chamadas.len(), 1);
    assert_eq!(fake.chamadas[0], e);
    assert_eq!(
        fake.chamadas[0],
        preparar(&acao, Plataforma::Linux).unwrap()
    );

    let mut falho = FakeElevador {
        chamadas: Vec::new(),
        falha: Some("autenticacao cancelada".into()),
    };
    assert_eq!(
        elevar(&acao, Plataforma::Linux, &mut falho).unwrap_err(),
        ErroElevacao::Executor("autenticacao cancelada".into())
    );
}
