//! Executor real do passo de instalação (#2085, S100).
//!
//! O trait [`Executor`] isola a regra (elevação não passa por aqui, argv é
//! literal). Este módulo é a única implementação que fala com o sistema, e é
//! deliberadamente pequena: duas operações, sem shell e sem privilégio.
//!
//! - **Sem shell.** `Command::new(programa).args(argumentos)` entrega o argv
//!   como está: um argumento com `;`, espaço ou acento continua UM argumento.
//!   Nada aqui concatena string de comando.
//! - **Sem elevação.** Não existe `sudo`, `pkexec` nem UAC neste arquivo. Quem
//!   eleva é o passo aprovado, com o mesmo argv — e [`Acao::Rodar`] com
//!   `eleva: true` nem chega ao trait pelo executor comum.
//! - **Cópia instalável.** A base do destino (`~/.config/garra/bin`, por
//!   exemplo) é criada quando não existe, e o bit de execução é ligado só
//!   quando a ação pede — primeira instalação limpa não pode falhar por
//!   diretório ausente.
//!
//! [`Acao::Rodar`]: super::aplicacao::Acao::Rodar

use super::aplicacao::Acao;
use super::passo_execucao::Executor;
use std::path::Path;
use std::process::Command;

/// Executor do sistema operacional em que a casca roda.
#[derive(Debug, Default, Clone, Copy)]
pub struct ExecutorDoSistema;

impl Executor for ExecutorDoSistema {
    fn rodar(&mut self, programa: &str, argumentos: &[String]) -> Result<(), String> {
        let saida = Command::new(programa)
            .args(argumentos)
            .output()
            .map_err(|e| format!("nao foi possivel iniciar {programa}: {e}"))?;
        if saida.status.success() {
            return Ok(());
        }
        // Código ausente = morto por sinal (Unix). Reportar o número que o
        // sistema deu; a mensagem do programa fica com quem a leu.
        let codigo = saida
            .status
            .code()
            .map_or_else(|| "sinal".to_string(), |c| c.to_string());
        Err(format!("{programa} terminou com codigo {codigo}"))
    }

    fn copiar(&mut self, origem: &Path, destino: &Path, executavel: bool) -> Result<(), String> {
        if !origem.is_file() {
            return Err(format!("artefato de origem ausente: {}", origem.display()));
        }
        if let Some(pai) = destino.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(pai)
                .map_err(|e| format!("nao foi possivel criar {}: {e}", pai.display()))?;
        }
        std::fs::copy(origem, destino)
            .map_err(|e| format!("nao foi possivel copiar para {}: {e}", destino.display()))?;
        if executavel {
            marcar_executavel(destino)?;
        }
        Ok(())
    }
}

/// Executa a ação decidida usando o executor do sistema.
///
/// Atalho que a casca chama: nenhum argumento aqui escolhe elevação, destino
/// alternativo ou shell. `Rodar { eleva: true }` devolve
/// [`ErroPassoExecucao::ElevacaoNecessaria`] antes de qualquer chamada ao
/// sistema, e a cópia usa o mesmo destino calculado por `destino_padrao`.
pub fn executar_instalacao(
    origem: &Path,
    acao: &Acao,
    destino: Option<&Path>,
) -> Result<super::passo_execucao::Executado, super::passo_execucao::ErroPassoExecucao> {
    let mut executor = ExecutorDoSistema;
    super::passo_execucao::executar(origem, acao, destino, &mut executor)
}

#[cfg(unix)]
fn marcar_executavel(destino: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let mut permissoes = std::fs::metadata(destino)
        .map_err(|e| format!("nao foi possivel ler {}: {e}", destino.display()))?
        .permissions();
    permissoes.set_mode(permissoes.mode() | 0o755);
    std::fs::set_permissions(destino, permissoes).map_err(|e| {
        format!(
            "nao foi possivel marcar {} como executavel: {e}",
            destino.display()
        )
    })
}

/// No Windows o executável é decidido pela extensão (`.exe`) e pelo
/// instalador, não por bit de permissão: não há o que marcar.
#[cfg(not(unix))]
fn marcar_executavel(_destino: &Path) -> Result<(), String> {
    Ok(())
}
