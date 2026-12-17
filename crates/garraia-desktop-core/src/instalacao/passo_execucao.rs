//! Execução do passo de instalação (#2085, S99).
//!
//! Até aqui a casca sabia *decidir* a ação ([`super::passo_instalacao`]) e a
//! recusava sem assinatura válida. Este módulo liga a decisão ao processo
//! real, com duas fronteiras que não podem ficar soltas:
//!
//! 1. **Elevação é um passo separado.** Ação com `eleva: true` não passa pelo
//!    executor comum: devolve [`ErroPassoExecucao::ElevacaoNecessaria`] sem
//!    tocar em processo nenhum. Rodar `dpkg` sem privilégio falharia com uma
//!    mensagem de sistema; elevar sozinho pediria senha fora do lugar que o
//!    produto controla. Quem eleva é o passo aprovado, com argv idêntico.
//! 2. **argv é literal.** O executor recebe programa e argumentos separados e
//!    chama `Command` sem shell: caminho com espaço ou acento continua um
//!    argumento só.
//!
//! A cópia (AppImage/binário direto) exige destino absoluto com nome de
//! arquivo — destino relativo dependeria do cwd de quem chamou, que a casca
//! não controla, e a raiz do sistema não é arquivo.

use super::aplicacao::Acao;
use std::path::{Path, PathBuf};

/// O que a casca mandou o sistema fazer, com o argv exato.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum Executado {
    /// Processo executado (instalador, gerenciador de pacote, `hdiutil`).
    Rodado {
        programa: String,
        argumentos: Vec<String>,
    },
    /// Artefato copiado para o destino final.
    Copiado { destino: PathBuf, executavel: bool },
    /// Imagem montada para o próximo passo copiar de dentro dela.
    Montado {
        programa: String,
        argumentos: Vec<String>,
    },
}

/// Recusas da execução. Nenhuma delas deixa processo ou arquivo pela metade:
/// todas são decididas antes de chamar o executor.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum ErroPassoExecucao {
    /// A ação exige privilégio; só o passo de elevação aprovado pode rodá-la.
    #[error("esta acao exige elevacao: o passo de instalacao nao eleva sozinho")]
    ElevacaoNecessaria,
    /// Cópia sem destino não tem onde gravar.
    #[error("acao de copia sem destino")]
    CopiaSemDestino,
    /// Destino relativo, sem nome de arquivo ou raiz do sistema.
    #[error("destino invalido: {0}")]
    DestinoInvalido(String),
    /// O sistema recusou a operação; a mensagem vem dele, sem reescrever.
    #[error("falha do sistema: {0}")]
    Executor(String),
}

/// Operações de que a execução precisa, injetadas pela casca.
///
/// O trait existe para que os testes provem as regras (elevação, argv,
/// destino) sem executar processo algum, inclusive no CI de Windows/macOS.
pub trait Executor {
    fn rodar(&mut self, programa: &str, argumentos: &[String]) -> Result<(), String>;
    fn copiar(&mut self, origem: &Path, destino: &Path, executavel: bool) -> Result<(), String>;
}

fn destino_valido(destino: &Path) -> Result<(), ErroPassoExecucao> {
    let s = destino.to_string_lossy();
    if !destino.is_absolute() || destino.parent().is_none() {
        return Err(ErroPassoExecucao::DestinoInvalido(format!(
            "{s}: nao e caminho absoluto de arquivo"
        )));
    }
    match destino.file_name() {
        Some(nome) if !nome.is_empty() => Ok(()),
        _ => Err(ErroPassoExecucao::DestinoInvalido(format!(
            "{s}: sem nome de arquivo"
        ))),
    }
}

/// Destino padrão da cópia: `<base>/<nome do artefato>`.
///
/// A base é o diretório do produto (resolvido pela casca), nunca uma escolha
/// arbitrária da tela; o nome vem do artefato oficial, com espaço e acento
/// intactos. Base relativa recusada: dependeria do cwd de quem chamou.
pub fn destino_padrao(artefato: &Path, base: &Path) -> Result<PathBuf, ErroPassoExecucao> {
    if !base.is_absolute() {
        return Err(ErroPassoExecucao::DestinoInvalido(format!(
            "{}: base do destino nao e absoluta",
            base.display()
        )));
    }
    let nome = match artefato.file_name() {
        Some(n) if !n.is_empty() => n,
        _ => {
            return Err(ErroPassoExecucao::DestinoInvalido(format!(
                "{}: artefato sem nome de arquivo",
                artefato.display()
            )));
        }
    };
    Ok(base.join(nome))
}

/// Destino da cópia, decidido pelo Rust (#2085, revisão do #2191, achado 5).
///
/// `programa` é a raiz lida das escolhas gravadas; `destino_da_tela` e
/// `base_da_tela` são o que a webview mandou e servem só de conferência. Antes
/// o destino da tela era usado como veio, e um script copiava o artefato
/// assinado para qualquer caminho gravável pelo usuário.
///
/// Só [`Acao::Copiar`] tem destino: as demais ações devolvem `None` e ignoram
/// o que a tela mandou. Para a cópia, o destino é sempre
/// [`destino_padrao`]`(origem, programa)`; base ou destino divergentes
/// recusam em vez de serem corrigidos em silêncio.
pub fn destino_conferido(
    acao: &Acao,
    origem: &Path,
    programa: Option<&Path>,
    destino_da_tela: Option<&Path>,
    base_da_tela: Option<&Path>,
) -> Result<Option<PathBuf>, ErroPassoExecucao> {
    if !matches!(acao, Acao::Copiar { .. }) {
        return Ok(None);
    }
    let programa = programa.ok_or(ErroPassoExecucao::CopiaSemDestino)?;
    let padrao = destino_padrao(origem, programa)?;
    if let Some(base) = base_da_tela
        && base != programa
    {
        return Err(ErroPassoExecucao::DestinoInvalido(format!(
            "{}: a base nao e a raiz escolhida no Setup",
            base.display()
        )));
    }
    if let Some(destino) = destino_da_tela
        && destino != padrao
    {
        return Err(ErroPassoExecucao::DestinoInvalido(format!(
            "{}: o destino nao e o do artefato na raiz escolhida no Setup",
            destino.display()
        )));
    }
    Ok(Some(padrao))
}

/// Executa a ação decidida para o artefato já verificado e assinado.
///
/// `destino` só é usado por [`Acao::Copiar`]; as demais ações trazem o argv
/// completo. A elevação não acontece aqui por construção.
pub fn executar(
    origem: &Path,
    acao: &Acao,
    destino: Option<&Path>,
    executor: &mut dyn Executor,
) -> Result<Executado, ErroPassoExecucao> {
    match acao {
        // Antes de qualquer chamada: elevar é decisão de outro passo.
        Acao::Rodar { eleva: true, .. } => Err(ErroPassoExecucao::ElevacaoNecessaria),
        Acao::Rodar {
            programa,
            argumentos,
            eleva: false,
        } => {
            executor
                .rodar(programa, argumentos)
                .map_err(ErroPassoExecucao::Executor)?;
            Ok(Executado::Rodado {
                programa: programa.clone(),
                argumentos: argumentos.clone(),
            })
        }
        Acao::Montar {
            programa,
            argumentos,
        } => {
            executor
                .rodar(programa, argumentos)
                .map_err(ErroPassoExecucao::Executor)?;
            Ok(Executado::Montado {
                programa: programa.clone(),
                argumentos: argumentos.clone(),
            })
        }
        Acao::Copiar { executavel } => {
            let destino = destino.ok_or(ErroPassoExecucao::CopiaSemDestino)?;
            destino_valido(destino)?;
            executor
                .copiar(origem, destino, *executavel)
                .map_err(ErroPassoExecucao::Executor)?;
            Ok(Executado::Copiado {
                destino: destino.to_path_buf(),
                executavel: *executavel,
            })
        }
    }
}
