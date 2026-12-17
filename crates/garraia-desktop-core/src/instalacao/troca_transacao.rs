//! Troca que registra a transação, na ordem única em que ela é honesta
//! (#2085, S02).
//!
//! A substituição ([`super::troca`]) troca o binário preservando o anterior; a
//! transação ([`super::execucao`]) sabe dizer quando a troca pode acontecer e
//! se ela aconteceu. As duas peças prontas ainda deixam a ordem com a casca, e
//! é ali que os dois lados erram:
//!
//! - `Transacao::trocar()` **antes** de [`super::troca::aplicar`]: quando a
//!   substituição é recusada (resto de tentativa, guardado ocupado, alvo
//!   symlink) a transação fica em `Trocada` com o binário intacto. O plano de
//!   rollback ([`super::rollback_plano`]) então vê `foi_trocada = true` e
//!   executa um rollback de uma troca que nunca houve — parando o processo em
//!   uso e, quando houve migração, restaurando um backup de dados para reverter
//!   nada;
//! - [`super::troca::aplicar`] **sem** `Transacao::trocar()`: depois de uma
//!   troca real `foi_trocada = false`, o rollback devolve `NadaARestaurar` e a
//!   confirmação (`confirmar`) reprova por ordem — a instalação trocada fica
//!   sem caminho de volta.
//!
//! [`aplicar`] fixa a ordem em três passos, nenhum deles no disco antes do
//! segundo:
//!
//! 1. recusa se a troca já foi registrada (repetir reescreveria o binário em
//!    uso, e o guardado do anterior já não existe) e confere com
//!    [`super::execucao::Transacao::pode_trocar`] que backup e migração
//!    autorizam a substituição — recusa aqui não toca em arquivo nenhum;
//! 2. troca pelo caminho de [`super::troca::aplicar`];
//! 3. só depois da troca feita registra-a na transação.
//!
//! Falha no passo 2 deixa a transação como estava: o rollback continua sem
//! nada a reverter, que é a verdade — o binário em uso não foi tocado. Nada
//! aqui executa processo, pede elevação ou decide caminho: origem, alvo e
//! guardado vêm da casca.

use std::path::Path;

use super::atualizacao::{Atualizacao, ErroAtualizacao};
use super::execucao::ErroExecucao;
use super::troca::{ErroTroca, ResultadoTroca, aplicar as trocar_arquivo};
use thiserror::Error;

/// Por que a troca não chegou a ser registrada.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ErroTrocaTransacao {
    /// A transação já foi trocada: repetir reescreveria o binário em uso e o
    /// anterior guardado já não é o de agora.
    #[error("a transacao ja foi trocada; repetir perderia o ponto de retorno")]
    TrocaRepetida,
    /// A transação não autoriza a troca (sem backup, migração pendente ou
    /// falha registrada). Nada foi tocado no disco.
    #[error("troca recusada pela transacao: {0}")]
    Liberacao(ErroExecucao),
    /// A substituição foi recusada antes de tocar no alvo, ou falhou; a
    /// transação continua como estava. O `EstadoIncerto` de [`ErroTroca`] diz
    /// que o alvo pode ter saído do lugar e a reposição falhou.
    #[error("troca recusada pelo sistema: {0}")]
    Troca(ErroTroca),
    /// O binário foi trocado e o registro na transação não entrou — o estado
    /// gravado não descreve o disco. A casca trata como estado incerto, não
    /// como troca concluída.
    #[error("binario trocado mas a transacao nao registrou a troca: {0}")]
    SemRegistro(ErroAtualizacao),
}

/// Troca a origem pelo alvo e registra a troca na `atualizacao`.
///
/// Ordem: recusas de estado (sem disco) → [`trocar_arquivo`] → registro. Uma
/// recusa de estado ou uma troca que não aconteceu não avançam a transação,
/// de modo que o rollback nunca reverte uma instalação intacta.
pub fn aplicar(
    atualizacao: &mut Atualizacao,
    origem: &Path,
    alvo: &Path,
    guardado: &Path,
) -> Result<ResultadoTroca, ErroTrocaTransacao> {
    let transacao = atualizacao.transacao();
    if transacao.foi_trocada() {
        return Err(ErroTrocaTransacao::TrocaRepetida);
    }
    if let Err(recusa) = transacao.pode_trocar() {
        return Err(ErroTrocaTransacao::Liberacao(recusa));
    }

    let resultado = trocar_arquivo(origem, alvo, guardado).map_err(ErroTrocaTransacao::Troca)?;

    // A conferência acima é a mesma que `trocar` faz; se ela passar aqui e
    // reprovar agora, o binário já foi trocado e o registro falhou: é estado
    // incerto, e dizer "não trocou" esconderia um alvo escrito.
    if let Err(recusa) = atualizacao.trocar() {
        return Err(ErroTrocaTransacao::SemRegistro(recusa));
    }
    Ok(resultado)
}
