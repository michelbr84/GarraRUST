//! Restauração da sessão Cloud do cofre na abertura do aplicativo (#2090, S29).
//!
//! A sessão provada (conta, instância, modelos, contrato e prazo) é gravada no
//! cofre por [`super::nuvem_persistencia`]. Sem esta ponte, reabrir o
//! aplicativo mostrava "sem conexão" e oferecia parear de novo, mesmo com a
//! sessão válida no cofre: a persistência existia, mas nada a lia.
//!
//! A coerência que este módulo mantém:
//!
//! - `SemSessao` → [`Estado::Desconectado`], sem conexão;
//! - `Expirada` → [`Estado::Expirada`], **sem** conexão: vencida não conecta;
//! - `Ativa` com o contrato deste cliente → [`Estado::Conectada`] e a conexão
//!   restaurada, que autoriza só o modelo e a instância gravados;
//! - `Ativa` com contrato diferente → [`Estado::Incompativel`], sem conexão:
//!   cliente que não fala o contrato não apresenta a sessão como utilizável;
//! - erro do cofre ou payload corrompido **propaga** — nunca cai para
//!   "sem sessão", que faria a tela oferecer pareamento novo como primeira vez.
//!
//! Somente leitura: nada aqui grava, apaga ou renova o cofre.

use super::nuvem::{Autorizacao, CONTRATO, Conexao, ErroNuvem, Estado};
use super::nuvem_persistencia::{self, ErroSessao, EstadoSessao};
use super::nuvem_vista::Vista;
use crate::credenciais::Cofre;

/// Resultado da restauração: o que a tela mostra e, quando há sessão
/// utilizável, a conexão pronta para a sessão em memória.
#[derive(Debug)]
pub struct Restaurada {
    pub vista: Vista,
    pub conexao: Option<Conexao>,
}

/// Restaura a sessão Cloud gravada no cofre no instante `agora` (epoch).
///
/// Vencimento é o de [`nuvem_persistencia::ler`]: `agora == expira_em` já é
/// expirada. Contrato diferente do nosso não conecta e é [`Estado::Incompativel`]
/// (com a mensagem que manda atualizar o aplicativo), não `Indisponivel`.
pub fn restaurar(cofre: &dyn Cofre, agora: u64) -> Result<Restaurada, ErroSessao> {
    match nuvem_persistencia::ler(cofre, agora)? {
        EstadoSessao::SemSessao => Ok(Restaurada {
            vista: Vista::de(Estado::Desconectado, None),
            conexao: None,
        }),
        EstadoSessao::Expirada(_) => Ok(Restaurada {
            vista: Vista::de(Estado::Expirada, None),
            conexao: None,
        }),
        EstadoSessao::Ativa(s) => {
            if s.contrato != CONTRATO {
                let erro = ErroNuvem::ContratoIncompativel {
                    cliente: CONTRATO,
                    servico: s.contrato,
                };
                return Ok(Restaurada {
                    vista: Vista::de(Estado::Incompativel, Some(&erro)),
                    conexao: None,
                });
            }
            let autorizacao = Autorizacao {
                contrato: s.contrato,
                conta: s.conta,
                instancia: s.instancia,
                modelos: s.modelos,
            };
            let conexao = Conexao::restaurada(autorizacao, s.expira_em);
            Ok(Restaurada {
                vista: Vista::de(Estado::Conectada, None),
                conexao: Some(conexao),
            })
        }
    }
}
