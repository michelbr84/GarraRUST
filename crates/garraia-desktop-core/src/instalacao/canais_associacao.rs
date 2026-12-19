//! O `/start` que associa vira documento persistido (#2091, S29).
//!
//! # Por que existe
//!
//! `pulsar` decide em memoria que o dono foi associado;
//! [`super::canais_persistencia::gravar_associacao`] sabe gravar o documento,
//! mas sem uma costura as duas coisas viviam separadas e **nenhum caminho de
//! producao gravava** `setup-telegram-associacao.json`: reabrir o Setup
//! mostrava "primeiro pareamento" depois de um `/start` real.
//!
//! Aqui fica a passada unica que a casca usa: aplica o lote de `getUpdates`,
//! e quando o resultado e `associado` grava o documento com troca atomica.
//! Falha de disco nao desfaz a associacao (o fato e o `/start`, nao o arquivo)
//! nem vira silencio: volta como [`Persistencia::Falhou`] e a tela decide o
//! aviso. Sem dono, nada e escrito — aguardando e encerrada nunca criam
//! documento.

use std::path::Path;

use super::canais::{Associacao, Inicio, Lote, ResultadoDaPulsacao, proximo_offset, pulsar};
use super::canais_persistencia::{ErroAssociacaoDisco, gravar_associacao};

/// Se o documento da associacao foi gravado nesta passada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Persistencia {
    /// A passada nao tinha dono (aguardando ou encerrada): nada a gravar.
    NaoAplicavel,
    /// O documento foi gravado (troca atomica, modo restrito).
    Gravada,
    /// Ha dono em memoria, mas o disco recusou: a tela precisa avisar.
    Falhou(ErroAssociacaoDisco),
}

/// O que a tela mostra depois do lote, e se o pareamento ficou persistido.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Passo {
    /// Resultado da pulsacao, identico ao de [`pulsar`].
    pub resultado: ResultadoDaPulsacao,
    /// Persistencia do documento nesta passada.
    pub persistencia: Persistencia,
}

/// Aplica o lote `getUpdates` e, quando ele associa, grava o documento.
///
/// Idempotente: repetir o lote antes de o offset avancar devolve `associado`
/// de novo e regrava o mesmo documento; nao troca dono nem apaga nada.
pub fn associar_e_persistir(
    config_dir: &Path,
    associacao: &mut Associacao,
    inicios: &[Inicio],
    agora: u64,
) -> Passo {
    let resultado = pulsar(associacao, inicios, agora);
    let persistencia = match resultado {
        ResultadoDaPulsacao::Associado(_) => match gravar_associacao(config_dir, associacao) {
            Ok(()) => Persistencia::Gravada,
            Err(e) => Persistencia::Falhou(e),
        },
        ResultadoDaPulsacao::Aguardando | ResultadoDaPulsacao::Encerrada(_) => {
            Persistencia::NaoAplicavel
        }
    };
    Passo {
        resultado,
        persistencia,
    }
}

/// O que uma passada de pulsacao devolve a quem consulta o lote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pulso {
    /// Resultado + persistencia da passada ([`associar_e_persistir`]).
    pub passo: Passo,
    /// Cursor para o proximo `getUpdates` (o do lote **inteiro**).
    pub proximo_offset: i64,
}

/// Aplica um [`Lote`] ja lido e devolve a tela e o cursor seguinte.
///
/// A casca nao calcula o offset sozinha de proposito: contar apenas os
/// `/start` deixaria o mesmo lote voltando para sempre quando ele trouxer so
/// texto comum — e, com `limit=100`, esconderia o `/start` do dono que chegasse
/// depois. [`proximo_offset`] usa o maior `update_id` do lote inteiro e nunca
/// anda para tras.
pub fn pulsar_lote(
    config_dir: &Path,
    associacao: &mut Associacao,
    lote: &Lote,
    offset_atual: i64,
    agora: u64,
) -> Pulso {
    let passo = associar_e_persistir(config_dir, associacao, &lote.inicios, agora);
    Pulso {
        passo,
        proximo_offset: proximo_offset(offset_atual, lote),
    }
}
