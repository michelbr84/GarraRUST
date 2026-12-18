//! Decisão de retomada depois do restart (#2085, S02).
//!
//! [`super::conferencia_execucao::conferir`] responde *se* o processo vivo é
//! esta instalação na versão alvo. Falta o passo que a tela precisa depois de
//! uma recusa: **o que fazer**. Tratar toda recusa como rollback desfaria
//! trocas boas — binário novo no lugar com processo antigo no ar precisa de
//! reinício, não de voltar o binário; serviço parado precisa de start; e uma
//! instância estranha respondendo não autoriza parar processo alheio.
//!
//! Este módulo é puro: entra o esperado (da transação), o relato do processo
//! vivo (lido pela casca) e a versão anterior registrada, se houver. Sai uma
//! [`Acao`] única por caso, sem executar nada. A regra central é que a retomada
//! **nunca** desfaz a troca por conta própria: rollback tem fluxo e aprovação
//! próprios ([`super::rollback_plano`], [`super::rollback_execucao`]).
//!
//! Semelhança de nome ou prefixo não basta para dizer "versão anterior": a
//! comparação é numérica nos três primeiros componentes; o que não parseia cai
//! em [`Acao::CorrigirRegistro`], porque anunciar reinício sobre versão
//! ilegível seria adivinhar.

use super::conferencia_execucao::{Esperado, Observado, Recusa, conferir};

/// O que a tela deve fazer com o resultado da conferência.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Acao {
    /// Versão e instância confirmadas: a atualização terminou.
    Concluida,
    /// O processo não relatou nada: serviço parado ou gateway mudo. Iniciar e
    /// conferir de novo — não é troca a desfazer.
    IniciarServico,
    /// O processo relatou só metade do fato: reler versão e identidade do
    /// processo vivo antes de concluir qualquer coisa.
    LerProcessoVivo,
    /// O processo é desta instalação e responde a versão anterior: o binário
    /// já foi trocado e falta reiniciar.
    Reiniciar,
    /// Esperado inválido ou versão relatada que não é anterior à alvo: o
    /// registro da transação não descreve o disco. Corrigir o registro, sem
    /// mexer no processo nem rebaixar a instalação.
    CorrigirRegistro,
    /// Outra instalação respondendo (mesmo que na versão alvo): conferir qual
    /// instância deve rodar. Nunca parar processo alheio por conta própria.
    CorrigirInstancia,
}

/// A decisão da retomada: ação e a recusa que a motivou (ausente quando a
/// instância foi confirmada).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decisao {
    /// Passo único a executar na tela.
    pub acao: Acao,
    /// Recusa original, preservada para a tela explicar o motivo.
    pub recusa: Option<Recusa>,
}

/// Decide o passo da retomada a partir do esperado e do relato do processo
/// vivo.
///
/// `versao_anterior` é a versão que a transação registrou antes da troca, se
/// conhecida. Ela só reforça a leitura de "processo antigo ainda no ar"; sem
/// ela a comparação numérica com a alvo decide. Versão relatada igual à alvo
/// nunca chega aqui como divergência — [`conferir`] já a teria confirmado.
pub fn decidir(
    esperado: &Esperado,
    observado: &Observado,
    versao_anterior: Option<&str>,
) -> Decisao {
    match conferir(esperado, observado) {
        Ok(_) => Decisao {
            acao: Acao::Concluida,
            recusa: None,
        },
        Err(recusa) => Decisao {
            acao: acao_da_recusa(&recusa, versao_anterior),
            recusa: Some(recusa),
        },
    }
}

fn acao_da_recusa(recusa: &Recusa, versao_anterior: Option<&str>) -> Acao {
    match recusa {
        Recusa::EsperadoInvalido => Acao::CorrigirRegistro,
        Recusa::SemResposta => Acao::IniciarServico,
        Recusa::VersaoNaoRelatada | Recusa::IdentidadeNaoRelatada => Acao::LerProcessoVivo,
        Recusa::InstanciaDivergente { .. } => Acao::CorrigirInstancia,
        Recusa::VersaoDivergente { alvo, relatada } => {
            if versao_anterior.is_some_and(|anterior| anterior.trim() == relatada.trim()) {
                return Acao::Reiniciar;
            }
            match (numeros(alvo), numeros(relatada)) {
                (Some(alvo), Some(relatada)) if relatada < alvo => Acao::Reiniciar,
                _ => Acao::CorrigirRegistro,
            }
        }
    }
}

/// Três primeiros componentes numéricos da versão; pré-lançamento e sufixo
/// ignorados. `None` quando algum dos componentes não é número — ilegível não
/// é comparável, e a decisão não pode adivinhar.
fn numeros(versao: &str) -> Option<(u64, u64, u64)> {
    let mut partes = versao.trim().split(['.', '-', '+']);
    let maior = partes.next()?.parse::<u64>().ok()?;
    let menor = partes.next()?.parse::<u64>().ok()?;
    let correcao = partes.next()?.parse::<u64>().ok()?;
    Some((maior, menor, correcao))
}

#[cfg(test)]
mod testes_internos {
    use super::numeros;

    #[test]
    fn versao_com_sufixo_compara_pelos_numeros() {
        assert_eq!(numeros("0.6.0"), Some((0, 6, 0)));
        assert_eq!(numeros("0.6.0-rc1"), Some((0, 6, 0)));
        assert_eq!(numeros("0.5.4+build7"), Some((0, 5, 4)));
    }

    #[test]
    fn versao_ilegivel_nao_vira_zero() {
        assert_eq!(numeros("dev"), None);
        assert_eq!(numeros("0.6"), None);
        assert_eq!(numeros(""), None);
    }
}
