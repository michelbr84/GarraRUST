//! Desbloqueio guiado do cofre (#2087, S04).
//!
//! A vista de credenciais ([`super::credenciais_vista`]) sabe dizer que o
//! cofre esta trancado e que a acao e `desbloquear_grafico`, mas a tela nao
//! tinha como executar essa acao e refletir o resultado sem inventar estado.
//! Este modulo fixa a composicao:
//!
//! 1. **O dialogo do SO so e pedido para cofre trancado.** `Ausente` e
//!    `SemPermissao` nao tem prompt a abrir — pedir desbloqueio ali seria um
//!    beco sem saida na tela; essas duas continuam com a acao que a vista ja
//!    indica.
//! 2. **"Desbloqueado" exige releitura.** O transporte pode responder ok e a
//!    colecao continuar trancada (prompt cancelado pelo proprio SO). A resposta
//!    so se chama `Desbloqueado` quando o estado vivo do cofre e
//!    [`EstadoCofre::Disponivel`].
//! 3. **Nenhum segredo.** A resposta e uma [`Vista`] (codigo, mensagem, acao e
//!    `coletar_valor`) mais o resultado do pedido; nada do cofre volta aqui.
//!
//! Somente leitura no ponto de composicao: quem grava ou le credencial e a
//! casca, com a mesma vista.

use serde::Serialize;

use crate::cofre_servico::{CofreSecretService, Transporte};
use crate::credenciais::{Alvo, Cofre, ErroCofre, EstadoCofre};
use crate::instalacao::credenciais_vista::{Vista, vista_da_sessao_recuperavel};

/// Pedido de desbloqueio grafico ao SO.
///
/// Fica separado do [`Cofre`] porque nao e uma operacao de dado: o cofre le e
/// grava, o dialogo de desbloqueio e um efeito do SO que pode (a) nao existir e
/// (b) nao surtir efeito mesmo respondendo ok.
pub trait Desbloqueavel {
    /// Pede ao SO o desbloqueio da colecao padrao.
    fn desbloquear(&self) -> Result<(), ErroCofre>;
}

impl<T: Transporte> Desbloqueavel for CofreSecretService<T> {
    fn desbloquear(&self) -> Result<(), ErroCofre> {
        // Metodo inerente do cofre: o mesmo que a casca ja chamava.
        CofreSecretService::desbloquear(self)
    }
}

/// Adapta um cofre qualquer ao pedido de desbloqueio do SO (#2087, S04-y).
///
/// O cofre decide: o chaveiro do SO pede o dialogo; a alternativa propria e o
/// cofre indisponivel recusam com `SemDesbloqueioGrafico` sem efeito. Assim o
/// alvo nao precisa carregar um segundo objeto so para o pedido.
pub struct PedidoDoCofre<'a>(pub &'a dyn Cofre);

impl Desbloqueavel for PedidoDoCofre<'_> {
    fn desbloquear(&self) -> Result<(), ErroCofre> {
        self.0.desbloquear_grafico()
    }
}

/// O que aconteceu com o pedido de desbloqueio.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ResultadoDesbloqueio {
    /// O cofre nao estava trancado: nada foi pedido ao SO.
    NaoSolicitado,
    /// O SO respondeu e a releitura confirmou o cofre utilizavel.
    Desbloqueado,
    /// O dialogo foi pedido e nao terminou com o cofre utilizavel: continua
    /// trancado (ou o SO recusou). A tela nao pode prometer acesso.
    NaoConcluido,
}

/// Resposta do fluxo de desbloqueio para a tela.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Resposta {
    /// O que aconteceu com o pedido.
    pub resultado: ResultadoDesbloqueio,
    /// Vista da credencial **depois** da tentativa, no estado vivo do cofre.
    pub vista: Vista,
}

/// Executa o desbloqueio guiado e devolve a vista pos-tentativa.
///
/// `agora` e o instante da consulta (mesma unidade da sessao persistida); o
/// cofre decide primeiro, como em [`vista_da_sessao`].
///
/// A vista pos-tentativa usa a variante que **conhece a copia confirmada**
/// (#2087, S04-aj): depois de destrancar, uma sessao ausente com backup no
/// mesmo cofre continua oferecendo `restaurar_backup`, e nao "configure de
/// novo" — a regra nao pode depender de a tela ser reaberta.
pub fn desbloquear_e_reavaliar(
    cofre: &dyn Cofre,
    pedido: &dyn Desbloqueavel,
    alvo: &Alvo,
    agora: u64,
) -> Resposta {
    if cofre.estado() != EstadoCofre::Bloqueado {
        return Resposta {
            resultado: ResultadoDesbloqueio::NaoSolicitado,
            vista: vista_da_sessao_recuperavel(cofre, false, alvo, agora),
        };
    }

    let pedido_ok = pedido.desbloquear().is_ok();
    // O estado do cofre manda: sucesso do pedido sem destrancar continua
    // `NaoConcluido`, e a vista e montada a partir do estado vivo (que pode
    // ter virado `Ausente`/`SemPermissao` no meio do dialogo).
    let estado_vivo = cofre.estado();
    let resultado = if pedido_ok && estado_vivo == EstadoCofre::Disponivel {
        ResultadoDesbloqueio::Desbloqueado
    } else {
        ResultadoDesbloqueio::NaoConcluido
    };

    Resposta {
        resultado,
        vista: vista_da_sessao_recuperavel(cofre, false, alvo, agora),
    }
}
