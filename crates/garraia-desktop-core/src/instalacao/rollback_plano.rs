//! Plano de rollback executável, montado a partir da transação viva (#2085, S02).
//!
//! A decisão ([`super::recuperacao::decidir`]) é pura e recebe fatos; a
//! restauração ([`super::restauracao`]) executa um passo. Entre as duas a
//! casca precisa responder **quando** a decisão vale e **qual** prova de
//! backup a acompanha. Feito à mão, esse trecho erra de dois modos:
//!
//! - pedir rollback antes de a troca acontecer — não há binário novo no lugar,
//!   então "restaurar" reverteria uma instalação que ninguém trocou;
//! - tratar "existe uma pasta de backup" como ponto de retorno, quando o que
//!   autoriza restaurar dados é o diretório medido agora bater com o manifesto
//!   que **esta** atualização registrou.
//!
//! [`preparar`] resolve os dois: a transação decide se há o que reverter, os
//! números medidos precisam concordar com o registro da migração, e o backup
//! só é consultado quando a decisão é restaurar dados. O plano devolve os
//! passos na ordem em que o rollback tem de rodar e a medição fresca do backup
//! que a execução vai usar — a casca não precisa (nem deve) reavaliar.
//!
//! # Somente estado
//!
//! Nada aqui troca binário, para processo ou pede elevação. A única leitura é
//! a verificação do backup registrado, que já é uma prova de disco e não uma
//! escrita.

use std::path::Path;

use super::atualizacao::Atualizacao;
use super::atualizacao_backup::conferir_backup_registrado;
use super::execucao::{ManifestoBackup, ResultadoMigracao};
use super::recuperacao::{MotivoRecusa, PassoRollback, PedidoRollback, Rollback, decidir};

/// O que a casca mediu no disco, no instante do rollback.
///
/// São fatos, não intenções: `esquema_instalado` é o esquema que o
/// banco/configuração declaram agora; `esquema_anterior` é o que o binário da
/// versão anterior aceita; `binario_anterior` diz se ele ainda está
/// disponível para ser reposto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MedidasRollback {
    /// Esquema de dados em uso neste momento.
    pub esquema_instalado: u32,
    /// Esquema de dados que o binário anterior espera.
    pub esquema_anterior: u32,
    /// O binário da versão anterior está disponível?
    pub binario_anterior: bool,
}

/// Por que o plano não pôde ser montado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ErroPreparo {
    /// A medição da casca contradiz o que a transação registrou sobre os
    /// esquemas. Rollback sobre números de outro instante é adivinhação: a
    /// casca remede e chama de novo.
    #[error(
        "medida de '{campo}' diverge do registro da transacao: registrado {registrado}, medido {medido}"
    )]
    MedidaDivergente {
        /// Campo divergente (`esquema_instalado` ou `esquema_anterior`).
        campo: &'static str,
        /// Valor registrado na transação.
        registrado: u32,
        /// Valor medido pela casca agora.
        medido: u32,
    },
}

/// Rollback pronto para executar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanoRollback {
    /// Decisão de [`decidir`] que o plano materializa.
    pub decisao: Rollback,
    /// Passos na ordem de execução.
    pub passos: Vec<PassoRollback>,
    /// Medição fresca do backup registrado, quando o plano restaura dados.
    pub backup_usado: Option<ManifestoBackup>,
}

impl PlanoRollback {
    /// O plano exige restaurar os dados antes de repor o binário?
    pub fn restaura_dados(&self) -> bool {
        self.passos.contains(&PassoRollback::RestaurarDados)
    }
}

/// Resultado de preparar o rollback.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Preparo {
    /// A troca não chegou a acontecer: não há o que reverter.
    NadaARestaurar,
    /// Existe troca feita, mas nenhum rollback honesto é possível.
    Recusado(MotivoRecusa),
    /// Rollback viável, com passos e a prova de backup que ele usa.
    Plano(PlanoRollback),
}

/// Monta o plano de rollback da `atualizacao` a partir do que a casca mediu.
///
/// A ordem espelha a da segurança:
///
/// 1. tomba sem tocar no disco se a troca não foi executada;
/// 2. exige que as medidas concordem com a migração registrada;
/// 3. aplica [`decidir`] — sem binário anterior, ou com dados num esquema mais
///    antigo, não há o que fazer;
/// 4. só quando a decisão é restaurar dados confere o backup registrado agora
///    e, se ele não é o registrado, recusa em vez de restaurar algo alterado.
pub fn preparar(
    atualizacao: &Atualizacao,
    backup_dir: &Path,
    medidas: MedidasRollback,
) -> Result<Preparo, ErroPreparo> {
    let transacao = atualizacao.transacao();
    if !transacao.foi_trocada() {
        return Ok(Preparo::NadaARestaurar);
    }

    if let Some(ResultadoMigracao::Migrada {
        schema_anterior,
        schema_atual,
    }) = transacao.migracao()
    {
        if *schema_atual != medidas.esquema_instalado {
            return Err(ErroPreparo::MedidaDivergente {
                campo: "esquema_instalado",
                registrado: *schema_atual,
                medido: medidas.esquema_instalado,
            });
        }
        if *schema_anterior != medidas.esquema_anterior {
            return Err(ErroPreparo::MedidaDivergente {
                campo: "esquema_anterior",
                registrado: *schema_anterior,
                medido: medidas.esquema_anterior,
            });
        }
    }

    let pedido = PedidoRollback {
        esquema_instalado: medidas.esquema_instalado,
        esquema_anterior: medidas.esquema_anterior,
        binario_anterior: medidas.binario_anterior,
        backup_dados_verificado: false,
    };

    match decidir(pedido) {
        // Único caso em que um backup verificado muda a resposta: dados já
        // migrados, binário anterior disponível, backup ainda não provado.
        Rollback::Recusado(MotivoRecusa::DadosNovosSemBackup) => {
            match conferir_backup_registrado(atualizacao, backup_dir) {
                Ok(medido) => {
                    let decisao = decidir(PedidoRollback {
                        backup_dados_verificado: true,
                        ..pedido
                    });
                    Ok(Preparo::Plano(PlanoRollback {
                        decisao,
                        passos: decisao.passos(),
                        backup_usado: Some(medido),
                    }))
                }
                // Backup ausente, alterado ou não registrado nesta jornada não
                // é ponto de retorno: recusa com o motivo da decisão.
                Err(_) => Ok(Preparo::Recusado(MotivoRecusa::DadosNovosSemBackup)),
            }
        }
        Rollback::Recusado(motivo) => Ok(Preparo::Recusado(motivo)),
        decisao => Ok(Preparo::Plano(PlanoRollback {
            decisao,
            passos: decisao.passos(),
            backup_usado: None,
        })),
    }
}
