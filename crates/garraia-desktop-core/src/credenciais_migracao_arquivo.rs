//! Fiacao em disco da migracao de credencial legada (#2087, S04-i).
//!
//! Junta as duas metades ja provadas — [`credenciais_migracao::migrar_do_texto`]
//! (le o `api_key` do texto e so remove a linha depois de confirmar o cofre) e
//! [`escrita_atomica::gravar_texto_atomico`] (troca o arquivo inteiro ou nao
//! troca nada) — para que a casca (Tauri) nao precise repetir a sequencia, que e
//! onde erro de ordem apaga a unica credencial valida.
//!
//! Contrato:
//!
//! - sem legado, ou sem arquivo, nada e escrito: [`ResultadoArquivo::SemLegado`];
//! - migracao recusada nao toca no cofre nem no arquivo;
//! - depois da gravacao o arquivo e relido e comparado byte a byte com o texto
//!   migrado; divergencia vira [`ErroMigracaoArquivo::Conferencia`], nunca
//!   sucesso.
//!
//! Nenhum erro carrega o segredo: os variantes so citam caminho e motivo.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::credenciais::Cofre;
use crate::credenciais_migracao::{ErroMigracaoDoTexto, RelatoMigracao, migrar_do_texto};
use crate::escrita_atomica::{FalhaGravacao, gravar_texto_atomico};

/// O que aconteceu com o arquivo, sem carregar segredo nenhum.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResultadoArquivo {
    /// Nao havia `api_key` legada (ou o arquivo nao existe): nada foi gravado.
    SemLegado,
    /// A credencial esta no cofre, o texto migrado foi gravado e conferido.
    Migrado(RelatoMigracao),
}

/// Falha da fiacao, ja classificada para o chamador decidir o que mostrar.
#[derive(Debug, thiserror::Error)]
pub enum ErroMigracaoArquivo {
    /// O arquivo existe mas nao pode ser lido (I/O ou conteudo fora de UTF-8).
    /// Nada foi migrado nem gravado.
    #[error("nao foi possivel ler '{caminho}': {motivo}")]
    Leitura {
        /// Caminho do `config.yml`.
        caminho: PathBuf,
        /// Motivo legivel, sem conteudo do arquivo.
        motivo: String,
    },
    /// A migracao recusou: cofre e arquivo continuam como estavam.
    #[error("migracao recusada: {0}")]
    Migracao(#[from] ErroMigracaoDoTexto),
    /// A troca do arquivo falhou; o destino continua com o texto original.
    #[error("gravacao recusada: {0}")]
    Gravacao(#[from] FalhaGravacao),
    /// O arquivo gravado nao e o texto migrado ao ser relido.
    #[error("o arquivo '{caminho}' nao contem o texto migrado depois da gravacao")]
    Conferencia {
        /// Caminho do `config.yml`.
        caminho: PathBuf,
    },
    /// A copia de seguranca da credencial recusou: o arquivo legado continua
    /// intacto, porque a linha antiga ainda e a unica copia confiavel.
    #[error("copia de seguranca recusada para '{provedor}': {motivo}")]
    Backup {
        /// Provedor cuja copia falhou.
        provedor: String,
        /// Motivo legivel, sem o valor.
        motivo: String,
    },
}

/// Le `caminho`, migra `llm.<provedor>.api_key` para `cofre` e grava o texto
/// migrado de forma atomica, conferindo o resultado relido.
///
/// Ausencia do arquivo e ausencia da chave sao o mesmo caso: nada a migrar.
pub fn migrar_e_gravar(
    caminho: &Path,
    cofre: &mut dyn Cofre,
    provedor: &str,
) -> Result<ResultadoArquivo, ErroMigracaoArquivo> {
    let bytes = match fs::read(caminho) {
        Ok(bytes) => bytes,
        Err(erro) if erro.kind() == ErrorKind::NotFound => return Ok(ResultadoArquivo::SemLegado),
        Err(erro) => {
            return Err(ErroMigracaoArquivo::Leitura {
                caminho: caminho.to_path_buf(),
                motivo: erro.to_string(),
            });
        }
    };
    let original = String::from_utf8(bytes).map_err(|erro| ErroMigracaoArquivo::Leitura {
        caminho: caminho.to_path_buf(),
        motivo: format!("conteudo fora de UTF-8: {erro}"),
    })?;

    let Some((relato, migrado)) = migrar_do_texto(cofre, &original, provedor)? else {
        return Ok(ResultadoArquivo::SemLegado);
    };

    // So chega aqui com a credencial confirmada no cofre. A gravacao recusa se
    // o arquivo mudou desde a leitura acima.
    gravar_texto_atomico(caminho, original.as_bytes(), &migrado)?;

    let relido = fs::read(caminho).map_err(|erro| ErroMigracaoArquivo::Leitura {
        caminho: caminho.to_path_buf(),
        motivo: erro.to_string(),
    })?;
    conferir(caminho, &relido, migrado.as_bytes())?;
    Ok(ResultadoArquivo::Migrado(relato))
}

/// Confere que o que esta em disco (`relido`) e exatamente o texto migrado.
///
/// Separado da leitura para ser testavel sem inventar falha de I/O: e a unica
/// barreira que impede devolver sucesso com um arquivo diferente do esperado.
pub(crate) fn conferir(
    caminho: &Path,
    relido: &[u8],
    esperado: &[u8],
) -> Result<(), ErroMigracaoArquivo> {
    if relido != esperado {
        return Err(ErroMigracaoArquivo::Conferencia {
            caminho: caminho.to_path_buf(),
        });
    }
    Ok(())
}
