//! Fonte do `Esperado` da retomada (#2085, S02).
//!
//! A conferência pós-restart precisa de dois fatos: a versão alvo e a
//! identidade da instalação. Montá-los na casca é onde o erro entra — a tela
//! copia a versão do formulário em vez da transação, ou usa um id que estava
//! em memória em vez do que está no disco, e a conferência passa a aprovar a
//! instalação errada.
//!
//! Aqui a fonte é única e verificável:
//!
//! * versão: [`super::execucao::Transacao`] já **trocada** — antes da troca não
//!   existe processo na versão alvo para conferir;
//! * identidade: [`crate::instancia::identificar`] no diretório de destino —
//!   pasta nova ou legada não tem identidade, e o módulo não inventa uma.
//!
//! A função é somente leitura: lê `instalacao.id` e devolve o esperado; não
//! grava, não adota pasta legada e não cria identidade.

use thiserror::Error;

use super::conferencia_execucao::Esperado;
use super::execucao::Transacao;
use crate::instancia::{ErroIdentidade, Procedencia, identificar};

/// Por que não há esperado para conferir.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ErroEsperado {
    /// A transação ainda não foi trocada: a versão alvo ainda não está no
    /// disco, e conferir o processo vivo contra ela aprovaria um processo que
    /// ninguém atualizou.
    #[error("a transacao ainda nao foi trocada; nao ha versao alvo no disco")]
    TrocaNaoRegistrada,
    /// Versão alvo vazia: conferir contra ela aprovaria qualquer relato.
    #[error("a transacao nao registra versao alvo legivel")]
    VersaoAlvoAusente,
    /// A pasta não tem identidade legível (nova, legada ou trocada durante a
    /// leitura). Adoção é decisão explícita do usuário, não desta leitura.
    #[error("a instalacao de destino nao tem identidade legivel ({procedencia})")]
    SemIdentidade { procedencia: &'static str },
    /// Falha ao ler a identidade do disco.
    #[error("nao foi possivel ler a identidade da instalacao: {0}")]
    Identidade(ErroIdentidade),
}

/// Computa o esperado da retomada a partir da transação trocada e da
/// identidade lida do disco.
///
/// A identidade devolvida é a do disco, mesmo quando outro id era esperado em
/// memória: é o disco que o processo vivo vai carregar, e uma divergência
/// aparece na conferência (`InstanciaDivergente`) em vez de ser mascarada aqui.
pub fn esperado_da_transacao(
    transacao: &Transacao,
    dir: &std::path::Path,
) -> Result<Esperado, ErroEsperado> {
    if !transacao.foi_trocada() {
        return Err(ErroEsperado::TrocaNaoRegistrada);
    }
    let versao = transacao.versao_alvo().trim();
    if versao.is_empty() {
        return Err(ErroEsperado::VersaoAlvoAusente);
    }
    let id = match identificar(dir) {
        Ok(Procedencia::DestaInstalacao { id }) => id,
        Ok(Procedencia::Nova) => {
            return Err(ErroEsperado::SemIdentidade {
                procedencia: "pasta nova",
            });
        }
        Ok(Procedencia::Legada) => {
            return Err(ErroEsperado::SemIdentidade {
                procedencia: "instalacao legada sem identidade",
            });
        }
        Err(erro) => return Err(ErroEsperado::Identidade(erro)),
    };
    Ok(Esperado {
        id,
        versao: versao.to_owned(),
    })
}
