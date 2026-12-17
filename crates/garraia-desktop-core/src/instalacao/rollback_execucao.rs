//! Execução do plano de rollback (#2085, S02).
//!
//! [`super::rollback_plano::preparar`] decide **se** há rollback, com
//! [`PlanoRollback`] carregando os passos na ordem e a prova fresca do backup;
//! [`super::restauracao::restaurar_do_registro`] executa **um** passo. Falta a
//! peça que a casca chama no ramo de falha da atualização e que garante a
//! ordem inteira. Feita à mão na casca, o laço erra de três modos:
//!
//! - repõe o binário antes de restaurar os dados — o binário anterior sobe
//!   sobre dados migrados e falha na primeira consulta;
//! - continua depois de um passo falhar — troca o binário com os dados no
//!   estado errado e ainda relata sucesso;
//! - confia no objeto `PlanoRollback` que recebeu: executa um plano recusado,
//!   fora de ordem, repetido ou sem a prova do backup.
//!
//! [`executar`] confere a forma do plano **antes** de qualquer efeito e só
//! então aplica os passos, parando no primeiro que falhar. A restauração de
//! dados roda aqui, no core (é uma prova de disco); parar o processo, repor o
//! binário e validar a versão ficam com quem implementa [`PassosDoSistema`].
//!
//! # Efeitos
//!
//! Restaurar dados troca o diretório do alvo e preserva o estado atual em
//! `<alvo>.antes-do-rollback` (ver [`super::restauracao`]). Nada aqui pede
//! elevação, executa processo ou toca no binário.

use std::path::Path;

use super::atualizacao::Atualizacao;
use super::recuperacao::{MotivoRecusa, PassoRollback, Rollback};
use super::restauracao::{Restauracao, restaurar_do_registro};
use super::rollback_plano::PlanoRollback;

/// Passos do rollback que só a casca executa.
///
/// Implementado pelo lado que tem processo e privilégio: parar a versão que
/// está rodando, repor o binário anterior e confirmar que a versão reposta
/// responde. Os erros são texto porque vêm da camada de sistema; a decisão do
/// rollback continua sendo do core.
pub trait PassosDoSistema {
    /// Encerra o processo da versão atual antes de mexer em dados e binário.
    fn parar_versao_atual(&mut self) -> Result<(), String>;
    /// Repõe o binário da versão anterior no lugar do atual.
    fn repor_binario(&mut self) -> Result<(), String>;
    /// Confirma que a versão reposta é a que subiu e responde.
    fn validar_versao(&mut self) -> Result<(), String>;
}

/// O que a execução fez, para a tela e para o registro.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecucaoRollback {
    /// Decisão que o plano materializou.
    pub decisao: Rollback,
    /// Passos concluídos, na ordem em que rodaram.
    pub concluidos: Vec<PassoRollback>,
    /// Resultado da restauração, quando o plano restaurou dados.
    ///
    /// `anterior_preservado` é o diretório com o estado que estava no alvo
    /// antes do rollback; a casca o remove depois de `ValidarVersao`.
    pub restauracao: Option<Restauracao>,
}

/// Por que o rollback não foi executado até o fim.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FalhaRollback {
    /// O plano é uma recusa: não há rollback honesto e nada foi executado.
    #[error("rollback recusado: {0}")]
    PlanoRecusado(MotivoRecusa),
    /// O plano recebido não tem a forma que a decisão exige. Executá-lo
    /// executaria uma ordem errada; nada foi executado.
    #[error("plano de rollback incoerente: {motivo}")]
    PlanoIncoerente {
        /// O que não bate no plano.
        motivo: &'static str,
    },
    /// Um passo falhou. Os anteriores estão em `concluidos`; os seguintes não
    /// rodaram.
    #[error("passo {passo:?} falhou: {motivo}")]
    Passo {
        /// Passo que falhou.
        passo: PassoRollback,
        /// Passos concluídos antes dele.
        concluidos: Vec<PassoRollback>,
        /// Erro relatado pela camada de sistema ou pela restauração.
        motivo: String,
    },
}

/// Executa o `plano` sobre `alvo`, usando `backup_dir` como ponto de retorno.
///
/// A ordem é a do plano, e o plano é conferido antes de qualquer efeito:
///
/// 1. plano recusado não executa nada;
/// 2. o plano tem de começar parando a versão atual, terminar validando a
///    versão reposta, não repetir passos e restaurar dados antes de repor o
///    binário;
/// 3. restaurar dados exige a prova fresca em `plano.backup_usado` — a
///    execução não procura um backup por conta própria;
/// 4. o primeiro passo que falhar para a execução: nada depois dele roda.
pub fn executar(
    atualizacao: &Atualizacao,
    plano: &PlanoRollback,
    backup_dir: &Path,
    alvo: &Path,
    sistema: &mut dyn PassosDoSistema,
) -> Result<ExecucaoRollback, FalhaRollback> {
    conferir_plano(plano)?;

    let mut concluidos = Vec::with_capacity(plano.passos.len());
    let mut restauracao = None;

    for passo in &plano.passos {
        let resultado = match passo {
            PassoRollback::PararVersaoAtual => sistema.parar_versao_atual(),
            PassoRollback::RestaurarDados => {
                match restaurar_do_registro(atualizacao, backup_dir, alvo) {
                    Ok(feita) => {
                        restauracao = Some(feita);
                        Ok(())
                    }
                    Err(e) => Err(e.to_string()),
                }
            }
            PassoRollback::RestaurarBinario => sistema.repor_binario(),
            PassoRollback::ValidarVersao => sistema.validar_versao(),
        };
        match resultado {
            Ok(()) => concluidos.push(*passo),
            Err(motivo) => {
                return Err(FalhaRollback::Passo {
                    passo: *passo,
                    concluidos,
                    motivo,
                });
            }
        }
    }

    Ok(ExecucaoRollback {
        decisao: plano.decisao,
        concluidos,
        restauracao,
    })
}

/// Confere a forma do plano antes de executar qualquer passo.
fn conferir_plano(plano: &PlanoRollback) -> Result<(), FalhaRollback> {
    if let Rollback::Recusado(motivo) = plano.decisao {
        return Err(FalhaRollback::PlanoRecusado(motivo));
    }
    if plano.passos.is_empty() {
        return Err(FalhaRollback::PlanoIncoerente {
            motivo: "plano sem passos",
        });
    }
    if plano.passos.first() != Some(&PassoRollback::PararVersaoAtual) {
        return Err(FalhaRollback::PlanoIncoerente {
            motivo: "o plano tem de comecar parando a versao atual",
        });
    }
    if plano.passos.last() != Some(&PassoRollback::ValidarVersao) {
        return Err(FalhaRollback::PlanoIncoerente {
            motivo: "o plano tem de terminar validando a versao reposta",
        });
    }
    let mut vistos = Vec::with_capacity(plano.passos.len());
    for passo in &plano.passos {
        if vistos.contains(passo) {
            return Err(FalhaRollback::PlanoIncoerente {
                motivo: "passo repetido no plano",
            });
        }
        vistos.push(*passo);
    }
    let posicao = |passo: PassoRollback| plano.passos.iter().position(|p| *p == passo);
    if let Some(dados) = posicao(PassoRollback::RestaurarDados) {
        let binario =
            posicao(PassoRollback::RestaurarBinario).ok_or(FalhaRollback::PlanoIncoerente {
                motivo: "restaurar dados sem repor o binario",
            })?;
        if dados > binario {
            return Err(FalhaRollback::PlanoIncoerente {
                motivo: "os dados tem de ser restaurados antes do binario",
            });
        }
        if plano.backup_usado.is_none() {
            return Err(FalhaRollback::PlanoIncoerente {
                motivo: "restaurar dados exige a prova do backup no plano",
            });
        }
    } else if plano.backup_usado.is_some() {
        return Err(FalhaRollback::PlanoIncoerente {
            motivo: "plano que nao restaura dados nao carrega backup",
        });
    }
    Ok(())
}
