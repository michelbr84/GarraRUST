//! Backup verificado registrado na transação de atualização (#2085, S02).
//!
//! [`super::backup`] cria e verifica o ponto de retorno; [`super::atualizacao`]
//! só aceita um [`ManifestoBackup`] que a casca entrega. Entre os dois há um
//! passo que faltava: **medir o que ficou no disco** e registrar na transação
//! apenas o manifesto dessa medição. Registrar o retorno de `criar` seria
//! acreditar no que se pretendia ter escrito; se a cópia se perdeu ou o
//! manifesto foi editado antes da troca, a transação passaria a `BackupFeito`
//! com um ponto de retorno que `verificar` recusaria.
//!
//! # Regras
//!
//! - A ordem é sempre criar → verificar → registrar. A recusa em qualquer passo
//!   não altera a transação.
//! - Manifesto medido diferente do criado (tamanho, contagem ou hash do
//!   índice) é recusa explícita: a verificação não "consertou" um backup que
//!   não é o que foi escrito.
//! - Uma cópia que falhou na verificação é removida **somente** porque esta
//!   chamada a criou: `destino` existente antes nunca é tocado (o primeiro
//!   passo `criar` já recusa sem apagar).
//! - Nada aqui abre a origem para escrita nem segue link simbólico.

use std::path::Path;

use super::atualizacao::{Atualizacao, ErroAtualizacao};
use super::backup::{self, ErroBackup};
use super::execucao::ManifestoBackup;

/// Por que o backup não foi registrado como ponto de retorno verificado.
#[derive(Debug, thiserror::Error)]
pub enum ErroBackupAtualizacao {
    /// Criar ou verificar o backup recusou.
    #[error("backup da atualizacao: {0}")]
    Backup(#[from] ErroBackup),
    /// O manifesto medido no disco não é o mesmo que a cópia declarou ter
    /// escrito: não é um ponto de retorno confiável.
    #[error("o manifesto medido no disco difere do backup criado")]
    Divergente,
    /// A transação recusou o registro (por exemplo, estado/argumento inválido
    /// do próprio manifesto).
    #[error("registrar o backup na atualizacao: {0}")]
    Registro(#[from] ErroAtualizacao),
    /// Esta atualização não tem backup registrado: um diretório no disco, por
    /// si, não é ponto de retorno dela.
    #[error("a atualizacao nao tem backup registrado")]
    NaoRegistrado,
}

/// Cria um backup protegido de `origem` em `destino`, verifica no disco o que
/// ficou gravado e registra o manifesto medido na `atualizacao`.
///
/// `destino` precisa não existir. Em qualquer recusa a transação permanece
/// como estava e um diretório criado por esta chamada é removido, para que a
/// próxima tentativa não encontre um resto que pareça backup válido.
pub fn registrar_backup_verificado(
    atualizacao: &mut Atualizacao,
    origem: &Path,
    destino: &Path,
) -> Result<ManifestoBackup, ErroBackupAtualizacao> {
    registrar_backup_com(atualizacao, origem, destino, backup::verificar)
}

/// Mesma operação de [`registrar_backup_verificado`], com o medidor injetável
/// para a prova de que uma verificação que recusa (ou que mede outro
/// manifesto) não registra nada nem deixa a cópia no disco.
pub(crate) fn registrar_backup_com(
    atualizacao: &mut Atualizacao,
    origem: &Path,
    destino: &Path,
    verificar: impl FnOnce(&Path) -> Result<ManifestoBackup, ErroBackup>,
) -> Result<ManifestoBackup, ErroBackupAtualizacao> {
    let criado = backup::criar(origem, destino)?;

    let medido = match verificar(destino) {
        Ok(medido) if medido == criado => medido,
        Ok(_) => {
            let _ = std::fs::remove_dir_all(destino);
            return Err(ErroBackupAtualizacao::Divergente);
        }
        Err(e) => {
            let _ = std::fs::remove_dir_all(destino);
            return Err(ErroBackupAtualizacao::Backup(e));
        }
    };

    if let Err(e) = atualizacao.registrar_backup(medido.clone()) {
        let _ = std::fs::remove_dir_all(destino);
        return Err(ErroBackupAtualizacao::Registro(e));
    }
    Ok(medido)
}

/// Confere que `destino` continua sendo **o** backup que esta atualização
/// registrou, e devolve a medição fresca.
///
/// É a prova que a casca usa para preencher
/// `PedidoRollback.backup_dados_verificado` (`super::recuperacao`): diretório
/// existente sem registro nesta jornada, ou cujo manifesto medido não é o
/// registrado, não aprova rollback. A leitura é feita agora, não no momento da
/// cópia — o diretório pode ter sido alterado entre a troca de versão e a
/// falha que dispara o rollback.
pub fn conferir_backup_registrado(
    atualizacao: &Atualizacao,
    destino: &Path,
) -> Result<ManifestoBackup, ErroBackupAtualizacao> {
    let registrado = atualizacao
        .transacao()
        .backup()
        .cloned()
        .ok_or(ErroBackupAtualizacao::NaoRegistrado)?;
    let medido = backup::verificar(destino)?;
    if medido == registrado {
        Ok(medido)
    } else {
        Err(ErroBackupAtualizacao::Divergente)
    }
}
