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

/// Abre a URL no navegador do sistema e espera o retorno.
///
/// A abertura é injetada (`abrir`) porque só a casca sabe qual processo abre
/// navegador em cada SO. Se o navegador não abrir, `ao_falhar` recebe a vista
/// com o link para abrir à mão e a espera **continua**: a URL aponta para a
/// porta loopback deste [`Fluxo`], então soltá-lo aqui entregaria um link cujo
/// retorno não tem quem escute. O prazo é o mesmo dos dois caminhos.
pub fn abrir_no_navegador(
    fluxo: Fluxo,
    abrir: impl FnOnce(&str) -> std::io::Result<()>,
    ao_falhar: impl FnOnce(Vista),
    prazo: Duration,
) -> Result<Conexao, Vista> {
    if let Err(erro) = abrir(fluxo.url()) {
        let mut vista = vista_de_erro_fluxo(&ErroFluxo::Navegador(erro));
        // A mesma URL que iria ao navegador (state + desafio; o verifier fica
        // no core), para a tela poder mostrar/copiar.
        vista.url_abrir = Some(fluxo.url().to_string());
        ao_falhar(vista);
    }
    aguardar(fluxo, prazo)
}

/// Espera o navegador e entrega o retorno à sessão.
///
/// Sucesso significa `AguardandoConta` (login recebido, conta por vincular) —
/// nunca `Conectada`: conexão exige troca do código e prova de sessão.
pub fn entrar(fluxo: Fluxo, sessao: &mut Sessao, prazo: Duration) -> Result<Vista, Vista> {
    let conexao = aguardar(fluxo, prazo)?;
    sessao.adotar(conexao)
}

/// Estado e ação que a tela mostra para cada falha do fluxo.
///
/// Porta local indisponível é `porta_local_indisponivel` (problema deste
/// computador, nunca "serviço fora do ar");
/// material de PKCE recusado é `pedido_invalido` (o pedido é que estava
/// errado, não o serviço); prazo vencido sem retorno é `expirado`; e erro de
/// contrato mantém o estado que o próprio contrato definiu.
pub fn vista_de_erro_fluxo(erro: &ErroFluxo) -> Vista {
    match erro {
        ErroFluxo::Verifier(_) | ErroFluxo::Desafio(_) => Vista::de(
            Estado::Desconectado,
            Some(&super::nuvem::ErroNuvem::MaterialInvalido),
        ),
        // A porta é `127.0.0.1:0`, aberta neste computador: falhar aqui não
        // diz nada sobre o serviço, então não é `Indisponivel`.
        ErroFluxo::Porta(_) => Vista {
            estado: Estado::Desconectado,
            codigo: "porta_local_indisponivel",
            mensagem: "Não foi possível abrir a porta local que recebe o retorno do login neste computador. Feche outros programas ou reinicie o aplicativo e tente de novo.".to_string(),
            acao: Some("tentar_de_novo"),
            contrato_cliente: super::nuvem::CONTRATO,
            confirmacao: None,
            expira_em: None,
            url_abrir: None,
        },
        ErroFluxo::SemRetorno(_) => Vista::de(Estado::Expirada, None),
        // O pedido continua vivo, à espera de quem abrir o link à mão.
        ErroFluxo::Navegador(_) => Vista {
            estado: Estado::Iniciada,
            codigo: "navegador_indisponivel",
            mensagem: "Não foi possível abrir o navegador neste computador. Abra o link da conexão você mesmo.".to_string(),
            acao: Some(super::nuvem_vista::ACAO_ABRIR_LINK),
            contrato_cliente: super::nuvem::CONTRATO,
            confirmacao: None,
            expira_em: None,
            url_abrir: None,
        },
        ErroFluxo::Contrato(erro) => {
            let estado = match erro {
                super::nuvem::ErroNuvem::ContratoIncompativel { .. } => Estado::Incompativel,
                _ => Estado::Desconectado,
            };
            Vista::de(estado, Some(erro))
        }
    }
}
