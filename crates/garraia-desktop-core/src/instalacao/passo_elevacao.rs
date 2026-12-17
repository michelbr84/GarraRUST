//! Passo aprovado de elevação (#2085, S104).
//!
//! O executor comum recusa `Rodar { eleva: true }` (`ElevacaoNecessaria`) para
//! que nenhum pacote nativo rode sem privilégio nem peça senha por acidente.
//! Este módulo é o outro lado: entrega ao mecanismo elevado do sistema o
//! **mesmo** argv da ação autenticada, e só para ação que declara `eleva: true`.
//!
//! # Regras que os testes fixam
//!
//! - **Quem não pede elevação não eleva.** `elevar` recusa `NaoPrecisaElevar`
//!   antes de chamar o elevador; o elevador falso dos testes não é tocado.
//! - **argv literal.** No Linux é `pkexec -- programa args…`: o `pkexec` recebe
//!   o argv já separado, sem shell. No macOS os argumentos vão por `argv` do
//!   `osascript` e o script fixo cita cada um com `quoted form of` em runtime —
//!   o texto da ação nunca entra no script. No Windows os literais vão em aspas
//!   simples dobradas dentro do script fixo do PowerShell, e cada argumento é
//!   citado pelas regras da linha de comando do Windows antes de virar
//!   `-ArgumentList` (um argumento com espaço continua um argumento).
//! - **Falha do sistema é falha.** Cancelar o prompt (código não zero) vira
//!   `ErroElevacao::Executor`, nunca sucesso silencioso.
//!
//! Não há execução neste arquivo; `ElevadorDoSistema` é a única implementação
//! que fala com o sistema, e é ela que a casca injeta depois do gesto do
//! usuário.

use super::aplicacao::Acao;

/// Sistema em que o passo aprovado roda.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plataforma {
    Linux,
    MacOs,
    Windows,
}

impl Plataforma {
    /// Plataforma do processo atual.
    pub fn atual() -> Self {
        if cfg!(target_os = "macos") {
            Self::MacOs
        } else if cfg!(target_os = "windows") {
            Self::Windows
        } else {
            Self::Linux
        }
    }
}

/// O que a casca manda o mecanismo elevado executar, com argv exato.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Elevacao {
    pub programa: String,
    pub argumentos: Vec<String>,
}

/// Recusas do passo aprovado.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum ErroElevacao {
    /// A ação não declara `eleva: true`: pedir senha seria desnecessário.
    #[error("esta acao nao pede elevacao: o passo aprovado nao eleva o que nao precisa")]
    NaoPrecisaElevar,
    /// Ação de execução sem programa não tem o que elevar.
    #[error("acao de instalacao sem programa para elevar")]
    ProgramaVazio,
    /// O sistema recusou/negou a elevação (prompt cancelado, código não zero).
    #[error("sistema recusou a elevacao: {0}")]
    Executor(String),
}

/// Quem efetivamente pede a elevação ao sistema. Injetado pela casca; os testes
/// usam um falso que registra a chamada sem elevar nada.
pub trait Elevador {
    fn elevar(&mut self, elevacao: &Elevacao) -> Result<(), String>;
}

/// Script fixo do macOS. Recebe os argumentos por `argv` — nada da ação é
/// interpolado aqui — e cita cada um com `quoted form of` antes de entregar ao
/// `do shell script`, que passa pelo prompt nativo com privilégio de admin.
const SCRIPT_MACOS: &str = "on run argv\nset cmd to \"\"\nrepeat with a in argv\nset cmd to cmd & \" \" & quoted form of (a as text)\nend repeat\ndo shell script cmd with administrator privileges\nend run";

/// Literal de PowerShell: aspas simples, com `'` dobrado.
fn literal_powershell(texto: &str) -> String {
    format!("'{}'", texto.replace('\'', "''"))
}

/// Cita um argumento pelas regras da linha de comando do Windows (as mesmas
/// do parser MSVCRT): barra invertida antes de aspa e no fim do argumento é
/// dobrada, aspa vira `\"`, e argumento com espaço, tab, aspa ou vazio fica
/// entre aspas.
fn cita_windows(argumento: &str) -> String {
    let precisa = argumento.is_empty()
        || argumento
            .chars()
            .any(|c| matches!(c, ' ' | '\t' | '"' | '\n'));
    if !precisa {
        return argumento.to_string();
    }
    let mut out = String::from("\"");
    let mut barras = 0usize;
    for c in argumento.chars() {
        match c {
            '\\' => barras += 1,
            '"' => {
                out.push_str(&"\\".repeat(barras * 2 + 1));
                out.push('"');
                barras = 0;
            }
            _ => {
                out.push_str(&"\\".repeat(barras));
                out.push(c);
                barras = 0;
            }
        }
    }
    out.push_str(&"\\".repeat(barras * 2));
    out.push('"');
    out
}

/// Script fixo do PowerShell: eleva com `-Verb RunAs`, espera e devolve o
/// código de saída do processo elevado.
fn script_windows(programa: &str, argumentos: &[String]) -> String {
    let mut script = String::from("$ErrorActionPreference = 'Stop'\n");
    script.push_str(&format!(
        "$p = Start-Process -FilePath {} -Verb RunAs -Wait -PassThru",
        literal_powershell(programa)
    ));
    if !argumentos.is_empty() {
        let linha = argumentos
            .iter()
            .map(|a| cita_windows(a))
            .collect::<Vec<_>>()
            .join(" ");
        script.push_str(&format!(" -ArgumentList {}", literal_powershell(&linha)));
    }
    script.push_str("\nexit $p.ExitCode");
    script
}

/// Monta o que o mecanismo elevado da plataforma vai rodar.
///
/// `NaoPrecisaElevar` antes de qualquer construção; `ProgramaVazio` quando a
/// ação de execução não tem programa.
pub fn preparar(acao: &Acao, plataforma: Plataforma) -> Result<Elevacao, ErroElevacao> {
    let (programa, argumentos) = match acao {
        Acao::Rodar {
            programa,
            argumentos,
            eleva: true,
        } => (programa, argumentos),
        _ => return Err(ErroElevacao::NaoPrecisaElevar),
    };
    if programa.trim().is_empty() {
        return Err(ErroElevacao::ProgramaVazio);
    }
    let elevacao = match plataforma {
        Plataforma::Linux => {
            let mut args = Vec::with_capacity(argumentos.len() + 2);
            args.push("--".to_string());
            args.push(programa.clone());
            args.extend(argumentos.iter().cloned());
            Elevacao {
                programa: "pkexec".to_string(),
                argumentos: args,
            }
        }
        Plataforma::MacOs => {
            let mut args = Vec::with_capacity(argumentos.len() + 4);
            args.push("-e".to_string());
            args.push(SCRIPT_MACOS.to_string());
            args.push("--".to_string());
            args.push(programa.clone());
            args.extend(argumentos.iter().cloned());
            Elevacao {
                programa: "osascript".to_string(),
                argumentos: args,
            }
        }
        Plataforma::Windows => Elevacao {
            programa: "powershell".to_string(),
            argumentos: vec![
                "-NoProfile".to_string(),
                "-NonInteractive".to_string(),
                "-Command".to_string(),
                script_windows(programa, argumentos),
            ],
        },
    };
    Ok(elevacao)
}

/// Prepara e entrega ao elevador injetado. Ação sem elevação não chama o
/// elevador; falha do sistema vira `Executor`.
pub fn elevar(
    acao: &Acao,
    plataforma: Plataforma,
    elevador: &mut dyn Elevador,
) -> Result<Elevacao, ErroElevacao> {
    let elevacao = preparar(acao, plataforma)?;
    elevador.elevar(&elevacao).map_err(ErroElevacao::Executor)?;
    Ok(elevacao)
}

/// Elevador real: dispara o mecanismo da plataforma sem shell e devolve falha
/// quando o sistema não termina com sucesso (prompt cancelado, senha errada).
#[derive(Debug, Default, Clone, Copy)]
pub struct ElevadorDoSistema;

impl Elevador for ElevadorDoSistema {
    fn elevar(&mut self, elevacao: &Elevacao) -> Result<(), String> {
        let saida = std::process::Command::new(&elevacao.programa)
            .args(&elevacao.argumentos)
            .output()
            .map_err(|e| format!("nao foi possivel iniciar {}: {e}", elevacao.programa))?;
        if saida.status.success() {
            return Ok(());
        }
        let codigo = saida
            .status
            .code()
            .map_or_else(|| "sinal".to_string(), |c| c.to_string());
        Err(format!(
            "{} terminou com codigo {codigo}",
            elevacao.programa
        ))
    }
}

/// Atalho da casca: prepara e eleva pelo sistema do host.
pub fn elevar_no_sistema(acao: &Acao) -> Result<Elevacao, ErroElevacao> {
    elevar(acao, Plataforma::atual(), &mut ElevadorDoSistema)
}
