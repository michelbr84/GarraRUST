//! Serviço de rollback que a casca chama no ramo de falha da atualização
//! (#2085, S02).
//!
//! [`super::rollback_plano::preparar`] diz **se** e **quais** passos;
//! [`super::rollback_execucao::executar`] aplica um plano já conferido. Quem
//! fica no meio é a casca, e é ali que a composição erra:
//!
//! - chama `executar` com o que veio de um `Preparo::Recusado`/`NadaARestaurar`
//!   (não há plano) ou ignora a recusa e segue como se tivesse revertido;
//! - trata `ErroPreparo::MedidaDivergente` como "sem plano" e executa sobre
//!   números de outro instante;
//! - esquece de propagar a falha de um passo como falha, e a tela mostra
//!   rollback concluído com os dados no meio do caminho.
//!
//! [`executar_da_transacao`] fecha esses três caminhos numa única chamada:
//! prepara, e só quando o preparo devolve um plano executável chama
//! [`executar`]. Nem o disco nem [`PassosDoSistema`] são tocados nos demais
//! casos.
//!
//! # Somente estado
//!
//! Nada aqui pede elevação, executa processo ou escolhe caminho: `backup_dir`
//! e `alvo` vêm da casca, assim como as medidas. O único efeito é o que
//! [`super::rollback_execucao::executar`] já faz quando há plano.

use std::path::Path;

use super::atualizacao::Atualizacao;
use super::recuperacao::MotivoRecusa;
use super::rollback_execucao::{ExecucaoRollback, FalhaRollback, PassosDoSistema, executar};
use super::rollback_plano::{ErroPreparo, MedidasRollback, Preparo, preparar};

/// Resultado do serviço de rollback, para a tela e para o registro.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResultadoRollback {
    /// A troca não aconteceu: não havia o que reverter e nada foi executado.
    NadaARestaurar,
    /// Havia troca, mas nenhum rollback honesto é possível. Nada foi
    /// executado.
    Recusado(MotivoRecusa),
    /// O plano rodou até o fim (ou parou no passo que falhou — esse caso é
    /// [`FalhaServico::Execucao`]).
    Executado(ExecucaoRollback),
}

/// Por que o serviço não chegou a um resultado de rollback.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FalhaServico {
    /// As medidas da casca não permitem montar o plano (por exemplo, medida
    /// divergente do registro da transação). Nada foi executado.
    #[error("preparar o rollback: {0}")]
    Preparo(#[from] ErroPreparo),
    /// Havia plano e um passo falhou; os anteriores estão em `concluidos`.
    #[error("executar o rollback: {0}")]
    Execucao(#[from] FalhaRollback),
}

/// Prepara e executa o rollback da `atualizacao`, se houver um.
///
/// Ordem:
///
/// 1. [`preparar`] decide com as `medidas` e a `transacao` — troca não feita
///    devolve [`ResultadoRollback::NadaARestaurar`]; decisão sem rollback
///    devolve [`ResultadoRollback::Recusado`]; medida divergente volta como
///    [`FalhaServico::Preparo`];
/// 2. somente com [`Preparo::Plano`] chama [`executar`], que confere a forma do
///    plano e aplica os passos em ordem.
///
/// Em nenhum caminho anterior ao item 2 o `sistema` é chamado ou o `alvo` é
/// escrito: recusar não pode ter efeito.
pub fn executar_da_transacao(
    atualizacao: &Atualizacao,
    backup_dir: &Path,
    alvo: &Path,
    medidas: MedidasRollback,
    sistema: &mut dyn PassosDoSistema,
) -> Result<ResultadoRollback, FalhaServico> {
    match preparar(atualizacao, backup_dir, medidas)? {
        Preparo::NadaARestaurar => Ok(ResultadoRollback::NadaARestaurar),
        Preparo::Recusado(motivo) => Ok(ResultadoRollback::Recusado(motivo)),
        Preparo::Plano(plano) => {
            let execucao = executar(atualizacao, &plano, backup_dir, alvo, sistema)?;
            Ok(ResultadoRollback::Executado(execucao))
        }
    }
}
