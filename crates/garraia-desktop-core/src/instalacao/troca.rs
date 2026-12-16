//! Troca do binário que preserva o anterior (#2085, S02).
//!
//! A instalação nova copia o artefato com [`super::executor_sistema`] e isso
//! basta quando não existe nada no destino. Numa **atualização** a mesma cópia
//! escreve por cima do binário em uso: `std::fs::copy` trunca o destino antes de
//! terminar, então um erro de leitura no meio deixa o programa em uso pela
//! metade, e o binário anterior desaparece sem nunca ter sido guardado — o
//! rollback ([`super::recuperacao`]) recebe `binario_anterior = false` e a
//! issue #2085 fica sem o "falha parcial mantém a versão anterior utilizável".
//!
//! [`aplicar`] troca em quatro passos, nenhum deles sobre o arquivo em uso:
//!
//! 1. recusa antes de tocar no disco quando a origem não é um binário de
//!    verdade (ausente, symlink, diretório, vazio), o destino é symlink ou
//!    diretório, os caminhos se sobrepõem, ou sobrou trabalho de uma tentativa
//!    anterior (`.novo` ou o guardado) — resto é estado que ninguém conferiu;
//! 2. copia a origem para o arquivo de trabalho ao lado do alvo e **confere os
//!    bytes** (tamanho e digest) contra a origem; cópia parcial é removida e o
//!    alvo nem foi aberto;
//! 3. guarda o binário em uso com `rename` (atômico, mesmo volume), de modo que
//!    o anterior exista inteiro no instante da troca;
//! 4. só então `rename` do arquivo de trabalho para o alvo.
//!
//! Se o passo 4 falhar, o guardado volta ao lugar do alvo e o erro diz que o
//! alvo foi restaurado; se nem isso funcionar, o erro diz que o estado do alvo
//! é **incerto** em vez de afirmar que nada mudou.
//!
//! # Efeitos
//!
//! Copia um arquivo, cria o guardado e troca o alvo. Nada aqui executa
//! processo, pede elevação ou decide rollback — o guardado é justamente o que
//! [`super::recuperacao`] mede depois.

use std::path::{Path, PathBuf};

use thiserror::Error;

/// Sufixo do arquivo de trabalho, ao lado do alvo — nunca no diretório de dados.
pub const SUFIXO_NOVO: &str = ".novo";

/// Por que a troca não começou (ou não terminou) como pedida.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ErroTroca {
    /// A origem não é um binário copiável: ausente, symlink, diretório, vazio.
    #[error("origem invalida: {0}")]
    OrigemInvalida(String),
    /// O destino não é onde se grava binário: relativo, sem nome, symlink,
    /// diretório.
    #[error("destino invalido: {0}")]
    DestinoInvalido(String),
    /// O binário anterior de outra tentativa está guardado e ninguém decidiu
    /// qual vale: sobrescrevê-lo perderia o ponto de retorno.
    #[error("guardado ocupado: {0}")]
    GuardadoOcupado(PathBuf),
    /// Origem, alvo e guardado se sobrepõem.
    #[error("origem, alvo e guardado se sobrepoem")]
    Superpostos,
    /// Resto de uma tentativa anterior ao lado do alvo.
    #[error("resto de tentativa anterior em {0}")]
    RestoDeTentativa(PathBuf),
    /// O sistema recusou a copia ou o rename; o alvo não foi tocado.
    #[error("falha do sistema: {0}")]
    Sistema(String),
    /// Falhou depois de o alvo sair do lugar e a reposição também falhou: o
    /// estado do binário em uso é desconhecido.
    #[error("falha do sistema e o alvo ficou em estado incerto: {0}")]
    EstadoIncerto(String),
}

/// O que ficou no disco depois da troca.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Troca {
    /// Binário em uso, já com os bytes da origem.
    pub alvo: PathBuf,
    /// Onde o binário anterior ficou guardado, quando havia um.
    pub guardado: Option<PathBuf>,
    /// Havia binário no alvo antes da troca.
    pub anterior_preservado: bool,
}

/// Distingue a primeira instalação da substituição — a casca relata diferente.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResultadoTroca {
    /// Não havia binário no alvo: nada a preservar, nada a reverter.
    Instalado { troca: Troca },
    /// Havia binário e ele está guardado, inteiro, para o rollback.
    Substituido { troca: Troca },
}

/// Troca a origem pelo alvo, guardando o binário em uso em `guardado`.
///
/// `guardado` é um caminho explícito (não derivado): a casca sabe onde o
/// rollback vai procurar o anterior, e o core não inventa nome de arquivo no
/// diretório de dados.
pub fn aplicar(origem: &Path, alvo: &Path, guardado: &Path) -> Result<ResultadoTroca, ErroTroca> {
    conferir_origem(origem)?;
    conferir_alvo(alvo, guardado)?;
    if superpostos(origem, alvo) || superpostos(origem, guardado) || superpostos(alvo, guardado) {
        return Err(ErroTroca::Superpostos);
    }

    let novo = alvo.with_file_name(format!(
        "{}{}",
        alvo.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("garraia"),
        SUFIXO_NOVO
    ));
    if novo.exists() {
        return Err(ErroTroca::RestoDeTentativa(novo));
    }
    if guardado.exists() {
        return Err(ErroTroca::GuardadoOcupado(guardado.to_path_buf()));
    }

    copiar_verificando(origem, &novo)?;

    let havia_anterior = alvo.exists();
    if havia_anterior {
        std::fs::rename(alvo, guardado).map_err(|e| {
            let _ = std::fs::remove_file(&novo);
            ErroTroca::Sistema(format!(
                "guardar o binario em uso em {}: {e}",
                guardado.display()
            ))
        })?;
    }

    if let Err(e) = std::fs::rename(&novo, alvo) {
        let _ = std::fs::remove_file(&novo);
        if havia_anterior {
            // O alvo saiu do lugar e o novo não entrou: repor antes de voltar.
            if std::fs::rename(guardado, alvo).is_err() {
                return Err(ErroTroca::EstadoIncerto(format!(
                    "o novo nao entrou em {} e o anterior nao voltou de {}: {e}",
                    alvo.display(),
                    guardado.display()
                )));
            }
        }
        return Err(ErroTroca::Sistema(format!(
            "trocar em {}: {e}",
            alvo.display()
        )));
    }

    let troca = Troca {
        alvo: alvo.to_path_buf(),
        guardado: havia_anterior.then(|| guardado.to_path_buf()),
        anterior_preservado: havia_anterior,
    };
    Ok(if havia_anterior {
        ResultadoTroca::Substituido { troca }
    } else {
        ResultadoTroca::Instalado { troca }
    })
}

fn conferir_origem(origem: &Path) -> Result<(), ErroTroca> {
    let meta = std::fs::symlink_metadata(origem)
        .map_err(|e| ErroTroca::OrigemInvalida(format!("{}: {e}", origem.display())))?;
    if meta.file_type().is_symlink() {
        return Err(ErroTroca::OrigemInvalida(format!(
            "{} e link simbolico",
            origem.display()
        )));
    }
    if !meta.is_file() {
        return Err(ErroTroca::OrigemInvalida(format!(
            "{} nao e arquivo",
            origem.display()
        )));
    }
    if meta.len() == 0 {
        return Err(ErroTroca::OrigemInvalida(format!(
            "{} esta vazio",
            origem.display()
        )));
    }
    Ok(())
}

fn conferir_alvo(alvo: &Path, guardado: &Path) -> Result<(), ErroTroca> {
    if !alvo.is_absolute() {
        return Err(ErroTroca::DestinoInvalido(format!(
            "{} e relativo",
            alvo.display()
        )));
    }
    if alvo.file_name().is_none() {
        return Err(ErroTroca::DestinoInvalido(format!(
            "{} nao tem nome de arquivo",
            alvo.display()
        )));
    }
    if let Ok(meta) = std::fs::symlink_metadata(alvo) {
        if meta.file_type().is_symlink() {
            return Err(ErroTroca::DestinoInvalido(format!(
                "{} e link simbolico",
                alvo.display()
            )));
        }
        if meta.is_dir() {
            return Err(ErroTroca::DestinoInvalido(format!(
                "{} e diretorio",
                alvo.display()
            )));
        }
    }
    if guardado.file_name().is_none() || !guardado.is_absolute() {
        return Err(ErroTroca::DestinoInvalido(format!(
            "guardado invalido: {}",
            guardado.display()
        )));
    }
    Ok(())
}

fn superpostos(a: &Path, b: &Path) -> bool {
    absoluto(a) == absoluto(b)
}

fn absoluto(p: &Path) -> PathBuf {
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|c| c.join(p))
            .unwrap_or_else(|_| p.to_path_buf())
    }
}

/// Copia e confere os bytes: `std::fs::copy` devolve o tamanho, mas ele mesmo
/// pode ter deixado um destino truncado — a leitura comparada é a prova.
fn copiar_verificando(origem: &Path, destino: &Path) -> Result<(), ErroTroca> {
    std::fs::copy(origem, destino)
        .map_err(|e| ErroTroca::Sistema(format!("copiar para {}: {e}", destino.display())))?;
    let lido = std::fs::read(origem)
        .map_err(|e| ErroTroca::Sistema(format!("reler {}: {e}", origem.display())))?;
    let escrito = std::fs::read(destino)
        .map_err(|e| ErroTroca::Sistema(format!("reler {}: {e}", destino.display())))?;
    if lido != escrito || escrito.is_empty() {
        let _ = std::fs::remove_file(destino);
        return Err(ErroTroca::Sistema(format!(
            "a copia em {} difere da origem ({} bytes contra {})",
            destino.display(),
            escrito.len(),
            lido.len()
        )));
    }
    Ok(())
}
