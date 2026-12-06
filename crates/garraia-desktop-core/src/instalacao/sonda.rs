//! Sondagem do sistema para o pré-voo de instalação (#2085, S02).
//!
//! [`super`] decide o que fazer com as observações; este módulo **obtém** as
//! observações. A separação existe para que a decisão continue pura e testável
//! e para que a obtenção — que executa `dpkg`, `rpm` e `reg` — tenha um único
//! ponto auditável.
//!
//! # Regras
//!
//! - Só os programas em [`PROGRAMAS_PERMITIDOS`] podem ser executados, com
//!   argumentos passados como vetor (sem shell, sem interpolação).
//! - Código de saída `0` = "pertence", `1` = "não pertence", qualquer outro
//!   (ou processo morto por sinal) = **indeterminado**. Indeterminado nunca
//!   vira `false`: um `dpkg` que não rodou não prova que o arquivo não é dele.
//!   Por isso as funções devolvem [`ErroSonda`] e o chamador trata como
//!   [`super::Origem::Desconhecida`].
//! - Nada aqui grava arquivo, instala, atualiza ou eleva privilégio.

use super::Dicas;
use crate::locate::Platform;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Programas que esta sonda pode executar.
pub const PROGRAMAS_PERMITIDOS: &[&str] = &["dpkg", "rpm", "reg"];

/// Chave de desinstalacao de maquina consultada no Windows.
const CHAVE_DESINSTALACAO: &str = r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";

/// Saída de um comando observado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Saida {
    /// Código de saída; `None` quando o processo foi encerrado por sinal.
    pub codigo: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

/// Falha ao obter uma observação — sempre "não sei", nunca "não é".
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErroSonda {
    /// O programa não existe neste host.
    NaoInstalado { programa: String },
    /// O programa existe mas não pôde ser iniciado.
    Indisponivel { programa: String, detalhe: String },
    /// O programa não está na lista permitida.
    NaoAutorizado { programa: String },
    /// Código de saída que não significa nem sim nem não.
    CodigoInesperado {
        programa: String,
        codigo: Option<i32>,
        stderr: String,
    },
}

impl std::fmt::Display for ErroSonda {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ErroSonda::NaoInstalado { programa } => write!(f, "'{programa}' nao instalado"),
            ErroSonda::Indisponivel { programa, detalhe } => {
                write!(f, "'{programa}' indisponivel: {detalhe}")
            }
            ErroSonda::NaoAutorizado { programa } => {
                write!(f, "'{programa}' nao esta na lista de sondagem")
            }
            ErroSonda::CodigoInesperado {
                programa,
                codigo,
                stderr,
            } => write!(
                f,
                "'{programa}' saiu com codigo {:?}: {}",
                codigo,
                stderr.trim()
            ),
        }
    }
}

impl std::error::Error for ErroSonda {}

/// Quem executa comandos. A implementação real é [`ExecutorProcesso`]; os
/// testes usam um executor falso, sem tocar no sistema.
pub trait Executor {
    fn executar(&self, programa: &str, args: &[&str]) -> Result<Saida, ErroSonda>;
}

/// Executor real, restrito a [`PROGRAMAS_PERMITIDOS`].
#[derive(Debug, Default, Clone, Copy)]
pub struct ExecutorProcesso;

impl Executor for ExecutorProcesso {
    fn executar(&self, programa: &str, args: &[&str]) -> Result<Saida, ErroSonda> {
        if !PROGRAMAS_PERMITIDOS.contains(&programa) {
            return Err(ErroSonda::NaoAutorizado {
                programa: programa.to_string(),
            });
        }
        let mut cmd = Command::new(programa);
        cmd.args(args);
        // No Windows, nao abrir janela de console ao consultar o registro.
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let saida = cmd.output().map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                ErroSonda::NaoInstalado {
                    programa: programa.to_string(),
                }
            } else {
                ErroSonda::Indisponivel {
                    programa: programa.to_string(),
                    detalhe: e.to_string(),
                }
            }
        })?;
        Ok(Saida {
            codigo: saida.status.code(),
            stdout: String::from_utf8_lossy(&saida.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&saida.stderr).into_owned(),
        })
    }
}

/// Traduz a saída de uma consulta de propriedade: `0` = sim, `1` = não.
pub(crate) fn interpretar_pertence(programa: &str, saida: &Saida) -> Result<bool, ErroSonda> {
    match saida.codigo {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        codigo => Err(ErroSonda::CodigoInesperado {
            programa: programa.to_string(),
            codigo,
            stderr: saida.stderr.clone(),
        }),
    }
}

/// Propriedade a partir da execução: ausência do programa conta como "não",
/// porque um gerenciador que não existe não pode ser dono do arquivo.
///
/// Presente-mas-falhou continua sendo [`ErroSonda`]: aí a resposta é
/// desconhecida, não negativa.
fn pertence(programa: &str, resultado: Result<Saida, ErroSonda>) -> Result<bool, ErroSonda> {
    match resultado {
        Ok(saida) => interpretar_pertence(programa, &saida),
        Err(ErroSonda::NaoInstalado { .. }) => Ok(false),
        Err(erro) => Err(erro),
    }
}

/// Dicas do Linux: `dpkg -S` e `rpm -qf` sobre o executável, mais `$APPIMAGE`.
pub fn dicas_linux(
    exec: &dyn Executor,
    exe: &Path,
    appimage_env: Option<&Path>,
) -> Result<Dicas, ErroSonda> {
    let exe_txt = exe.to_string_lossy();
    // Fail-closed: a primeira consulta indeterminada encerra a sondagem. Um
    // erro nao pode ser reescrito como "nao pertence".
    let dpkg_dono = pertence("dpkg", exec.executar("dpkg", &["-S", &exe_txt]))?;
    let rpm_dono = pertence("rpm", exec.executar("rpm", &["-qf", &exe_txt]))?;
    Ok(Dicas {
        dpkg_dono,
        rpm_dono,
        appimage_env: appimage_env
            .filter(|p| !p.as_os_str().is_empty())
            .map(Path::to_path_buf),
        ..Dicas::default()
    })
}

/// Dicas do macOS: o executável está dentro de um componente `*.app`?
pub fn dicas_macos(exe: &Path) -> Dicas {
    // So um componente inteiro `*.app` e bundle. `contains(".app")` casaria
    // `/x/Garra.app.d/...`; comparar o componente evita esse falso positivo.
    let dentro_de_app_macos = exe.components().any(|c| {
        let nome = c.as_os_str().to_string_lossy();
        nome.len() > 4 && nome.to_ascii_lowercase().ends_with(".app")
    });
    Dicas {
        dentro_de_app_macos,
        ..Dicas::default()
    }
}

/// O produto está registrado na lista de desinstalação do Windows?
pub fn msi_registrado(exec: &dyn Executor, produto: &str) -> Result<bool, ErroSonda> {
    let saida = exec.executar("reg", &["query", CHAVE_DESINSTALACAO, "/s", "/f", produto])?;
    interpretar_pertence("reg", &saida)
}

/// Dicas do Windows a partir do registro de desinstalação de máquina.
pub fn dicas_windows(exec: &dyn Executor, produto: &str) -> Result<Dicas, ErroSonda> {
    Ok(Dicas {
        msi_registrado: msi_registrado(exec, produto)?,
        ..Dicas::default()
    })
}

/// Entrada de produção: observa o sistema real para a plataforma atual.
pub fn dicas_do_sistema(platform: Platform, exe: &Path, produto: &str) -> Result<Dicas, ErroSonda> {
    match platform {
        Platform::Linux => {
            let appimage = appimage_do_ambiente();
            dicas_linux(&ExecutorProcesso, exe, appimage.as_deref())
        }
        Platform::MacOs => Ok(dicas_macos(exe)),
        Platform::Windows => dicas_windows(&ExecutorProcesso, produto),
        // Plataforma sem empacotamento conhecido: nada observado, e o
        // chamador classifica como `Desconhecida`.
        Platform::Other => Ok(Dicas::default()),
    }
}

/// Caminho exportado em `$APPIMAGE`, quando presente e não vazio.
pub fn appimage_do_ambiente() -> Option<PathBuf> {
    std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty())
}
