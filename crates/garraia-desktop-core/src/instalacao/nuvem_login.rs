//! Última milha do login Cloud (#2090): liga o [`Fluxo`] (porta loopback,
//! PKCE, contrato) à [`Sessao`] que a tela desenha.
//!
//! A casca só faz o que exige sistema operacional — gerar `state`/`verifier`,
//! abrir o navegador e responder ao "cancelar". Aqui ficam a espera com prazo,
//! a adoção de um retorno aceito e a tradução de cada falha em estado/ção da
//! tela, para nenhum caminho terminar em "conectado" sem troca de código.

use std::time::Duration;

use super::nuvem::{Conexao, Estado};
use super::nuvem_fluxo::{ErroFluxo, Fluxo};
use super::nuvem_sessao::Sessao;
use super::nuvem_vista::Vista;

/// Espera o navegador e devolve a conexão já na etapa de retorno.
///
/// Separado de [`entrar`] porque a casca segura o mutex da sessão: esperar o
/// navegador por minutos com o mutex tomado travaria o botão "cancelar".
/// A casca espera aqui, fora da trava, e só então adota o resultado.
pub fn aguardar(fluxo: Fluxo, prazo: Duration) -> Result<Conexao, Vista> {
    fluxo
        .aguardar_com_prazo(prazo)
        .map_err(|erro| vista_de_erro_fluxo(&erro))
}

/// Espera o navegador e entrega o retorno à sessão.
///
/// Sucesso significa `AguardandoConta` (login recebido, conta por vincular) —
/// nunca `Conectada`: conexão exige troca do código e prova de sessão.
pub fn entrar(fluxo: Fluxo, sessao: &mut Sessao, prazo: Duration) -> Result<Vista, Vista> {
    let conexao = aguardar(fluxo, prazo)?;
    Ok(sessao.adotar(conexao))
}

/// Estado e ação que a tela mostra para cada falha do fluxo.
///
/// Porta local indisponível é `Indisponivel` (tentar de novo resolve);
/// material de PKCE recusado é `pedido_invalido` (o pedido é que estava
/// errado, não o serviço); prazo vencido sem retorno é `expirado`; e erro de
/// contrato mantém o estado que o próprio contrato definiu.
pub fn vista_de_erro_fluxo(erro: &ErroFluxo) -> Vista {
    match erro {
        ErroFluxo::Verifier(_) | ErroFluxo::Desafio(_) => Vista::de(
            Estado::Desconectado,
            Some(&super::nuvem::ErroNuvem::MaterialInvalido),
        ),
        ErroFluxo::Porta(_) => Vista::de(Estado::Indisponivel, None),
        ErroFluxo::SemRetorno(_) => Vista::de(Estado::Expirada, None),
        ErroFluxo::Contrato(erro) => {
            let estado = match erro {
                super::nuvem::ErroNuvem::ContratoIncompativel { .. } => Estado::Incompativel,
                _ => Estado::Desconectado,
            };
            Vista::de(estado, Some(erro))
        }
    }
}
