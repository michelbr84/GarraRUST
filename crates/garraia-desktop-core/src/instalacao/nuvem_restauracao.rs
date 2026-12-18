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
use super::nuvem_sessao::Sessao;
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

/// Restauração do boot da casca: **uma leitura do cofre por processo**.
///
/// [`restaurar`] é a leitura pura. Falta a decisão de *quando* ela roda: a
/// tela do Setup consulta o estado Cloud ao abrir e de novo depois de cada
/// gesto, e cada consulta que relesse o cofre poderia adotar uma cópia velha
/// por cima de uma sessão viva (inclusive no meio de um login).
///
/// Regras desta porta:
///
/// - sessão em memória com conexão/pedido ([`Sessao::tem_conexao`]) → o cofre
///   **não é lido**: a sessão viva vence, e o boot fica marcado como feito;
/// - primeira consulta sem sessão viva → [`restaurar`] uma vez e, quando há
///   conexão, [`Sessao::adotar`] (a guarda de conta/instância continua valendo);
/// - erro do cofre **não** marca a tentativa: depois de desbloquear o chaveiro,
///   a próxima consulta tenta de novo em vez de ficar "desconectado" até
///   reiniciar o aplicativo;
/// - consultas seguintes devolvem a vista guardada (ou a da sessão, se ela
///   mudou) — `Expirada`/`Incompativel` não viram `Desconectado` na segunda
///   leitura da tela.
///
/// Somente leitura do cofre: nada aqui grava, apaga ou renova.
#[derive(Debug, Default)]
pub struct RestauracaoDoBoot {
    /// O cofre já foi lido (ou a sessão viva já dispensou a leitura)?
    tentada: bool,
    /// Vista da restauração, para as consultas seguintes enquanto a sessão
    /// não tiver estado próprio para mostrar.
    vista: Option<Vista>,
}

impl RestauracaoDoBoot {
    pub fn nova() -> Self {
        Self::default()
    }

    /// Vista do estado Cloud para a tela, restaurando no máximo uma vez.
    ///
    /// A vista devolvida é sempre a que a tela desenha: a da adoção quando a
    /// conexão foi restaurada (sucesso ou recusa da guarda), a da restauração
    /// quando não havia conexão, e a da sessão viva nas consultas seguintes.
    pub fn vista(
        &mut self,
        sessao: &mut Sessao,
        cofre: &dyn Cofre,
        agora: u64,
    ) -> Result<Vista, ErroSessao> {
        if self.tentada {
            return Ok(self.da_sessao(sessao));
        }
        if sessao.tem_conexao() {
            // Login já começou (ou sessão já foi adotada) antes desta consulta:
            // ler o cofre aqui adotaria uma cópia por cima do estado vivo. Nada
            // é guardado: daqui em diante quem manda é a sessão.
            self.tentada = true;
            return Ok(sessao.vista());
        }
        // `?`: erro do cofre não marca a tentativa — desbloquear e consultar de
        // novo restaura, sem exigir reinício do aplicativo.
        let restaurada = restaurar(cofre, agora)?;
        self.tentada = true;
        let vista = match restaurada.conexao {
            // Adotada: a sessão passa a ter estado próprio e é ela que a tela
            // segue — guardar esta vista a faria sobreviver a um `desconectar`.
            Some(conexao) => match sessao.adotar(conexao) {
                Ok(vista) => return Ok(vista),
                Err(recusa) => recusa,
            },
            None => restaurada.vista,
        };
        self.vista = Some(vista.clone());
        Ok(vista)
    }

    /// Estado a desenhar depois da restauração: sessão com conexão manda (e
    /// a vista guardada deixa de valer de vez); sem ela, um estado próprio da
    /// sessão (ex.: `Cancelada`) também manda; só uma sessão em branco cai na
    /// vista guardada (`Expirada`/`Incompativel`/recusa), nunca num
    /// "desconectado" inventado.
    fn da_sessao(&mut self, sessao: &Sessao) -> Vista {
        if sessao.tem_conexao() {
            self.vista = None;
            return sessao.vista();
        }
        let propria = sessao.vista();
        if propria.estado != Estado::Desconectado {
            return propria;
        }
        self.vista.clone().unwrap_or(propria)
    }
}
