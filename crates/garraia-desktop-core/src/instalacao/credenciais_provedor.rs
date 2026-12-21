//! Gravacao da chave de API do provedor escolhido na tela (#2087, S04-an).
//!
//! A prova real do modelo ([`super::super::provedor_prova`]) recebe a chave e a
//! descarta de proposito: testar nao e guardar. O efeito colateral era o
//! contrario do prometido pelo Setup — teste verde, chave sumida, app sem
//! credencial depois do reinicio e a tela pedindo a chave de novo.
//!
//! Esta e a porta unica dessa entrada. Ela **nao** reimplementa a gravacao: o
//! valor transitorio passa por [`super::credenciais_gravacao::gravar`], que
//! valida em memoria, recusa cofre trancado e garante a copia de retorno antes
//! de substituir uma chave viva. Aqui so se resolve o alvo:
//!
//! - provedor autenticado por chave → `provedor_api` com o mesmo nome que o
//!   `config.yml` usa (`openai`, `claude`, `openrouter`, `chatgpt`);
//! - provedor por navegador oficial → **sem alvo**: o login nao mora nesse
//!   cofre e gravar uma chave ali seria inventar uma credencial que o runtime
//!   nao le. Ausente, nunca "vazio".
//!
//! Nenhuma variante devolve o valor: o relato e o mesmo de
//! [`super::credenciais_gravacao::RelatoGravacao`].

use crate::credenciais::{Alvo, CampoCredencial, Cofre};
use crate::instalacao::credenciais_gravacao::{FalhaGravacao, RelatoGravacao, gravar};
use crate::instalacao::provedor_online::{Metodo, Provedor};

/// Falha de [`gravar_chave_do_provedor`], ja classificada para a casca.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FalhaChaveProvedor {
    /// O provedor nao guarda chave neste cofre (login no navegador oficial).
    #[error("este provedor nao guarda chave de API")]
    SemAlvo,
    /// A gravacao recusou: valor invalido, cofre indisponivel ou troca nao
    /// confirmada. A classificacao e a do S04-am, sem traducao que esconda o
    /// motivo real.
    #[error(transparent)]
    Gravacao(#[from] FalhaGravacao),
}

/// Alvo do cofre para a chave de `provedor` quando a autenticacao e por chave.
///
/// `None` para o login no navegador: ausencia de alvo e observacao legitima,
/// nao evidencia de perda.
pub fn alvo_do_provedor(provedor: Provedor, autenticacao: Metodo) -> Option<Alvo> {
    if autenticacao != Metodo::ChaveApi {
        return None;
    }
    Some(Alvo::new(
        provedor.nome_do_alvo(),
        CampoCredencial::ProvedorApi,
    ))
}

/// Grava a chave aprovada no cofre do alvo do provedor.
///
/// O valor entra como texto transitorio e sai daqui apenas como relato; quem
/// chama e responsavel por limpar o buffer da tela.
pub fn gravar_chave_do_provedor(
    cofre: &mut dyn Cofre,
    provedor: Provedor,
    autenticacao: Metodo,
    valor: &str,
) -> Result<RelatoGravacao, FalhaChaveProvedor> {
    let alvo = alvo_do_provedor(provedor, autenticacao).ok_or(FalhaChaveProvedor::SemAlvo)?;
    Ok(gravar(cofre, &alvo, valor)?)
}
