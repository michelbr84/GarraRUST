//! Conclusão da atualização com as duas provas (#2085, S02).
//!
//! Atualizar só termina bem quando **duas** coisas são verdadeiras:
//!
//! 1. a versão que subiu é a alvo — o executor ([`super::execucao`]) prova isso
//!    relendo a versão executada, não gravando a pretendida;
//! 2. o que o usuário configurou sobreviveu — a preservação
//!    ([`super::preservacao`]) prova isso comparando fingerprints de antes e
//!    depois.
//!
//! Sozinhas, cada prova aprova a sua metade: `confirmar("0.6.0")` devolve `Ok`
//! com a chave do provedor apagada, e `verificar(..)` devolve `Ok` com a versão
//! antiga ainda no ar. Uma casca que chame só uma delas declara sucesso no caso
//! que a issue #2085 chama de regressão (o upgrade que troca a configuração de
//! uma instalação viva, #1824).
//!
//! Este módulo existe para que não haja esse caminho: [`Atualizacao::concluir`]
//! é a única porta de sucesso e exige as duas.
//!
//! # Somente estado
//!
//! Nada aqui copia arquivo, executa processo ou abre banco. A casca faz o I/O,
//! entrega retratos e manifestos, e recebe a decisão pronta para mostrar.

use thiserror::Error;

use super::execucao::{ErroExecucao, ManifestoBackup, ResultadoMigracao, Transacao};
use super::preservacao::{ErroPreservacao, Item, Retrato, verificar};

/// Por que a atualização não pode ser declarada concluída.
///
/// Os dois lados aparecem juntos quando ambos falham: a casca decide o rollback
/// e o usuário vê a lista completa, em vez de corrigir um item para descobrir
/// o próximo depois de outra tentativa.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ErroAtualizacao {
    /// O passo da transação foi recusado (fora de ordem, backup inválido,
    /// versão divergente, migração pendente).
    #[error("execucao da troca recusada: {0}")]
    Execucao(#[from] ErroExecucao),
    /// A configuração não sobreviveu à troca.
    #[error("configuracao nao preservada: {0:?}")]
    Preservacao(Vec<ErroPreservacao>),
    /// Sem versão alvo não há o que confirmar: alvo vazio e `--version` vazio
    /// "bateriam" sem provar que a versão subiu.
    #[error("versao alvo da atualizacao esta vazia")]
    VersaoAlvoVazia,
    /// As duas provas falharam ao mesmo tempo.
    #[error("versao e preservacao falharam: {execucao}; {preservacao:?}")]
    Conjunto {
        execucao: ErroExecucao,
        preservacao: Vec<ErroPreservacao>,
    },
}

/// Atualização em andamento: retrato de antes, mudanças permitidas e a
/// transação que ordena backup, migração, troca e confirmação.
#[derive(Debug, Clone)]
pub struct Atualizacao {
    transacao: Transacao,
    antes: Retrato,
    mudancas_declaradas: Vec<Item>,
}

impl Atualizacao {
    /// Abre a atualização com o retrato do que existe **antes** da troca.
    ///
    /// Um retrato vazio não abre: sem nada observado, a verificação final
    /// aprovaria qualquer resultado, que é exatamente o defeito a evitar. Pelo
    /// mesmo motivo o retrato tem de cobrir **todos** os itens de
    /// [`Item::TODOS`]: item que a casca não conseguiu ler (cofre trancado,
    /// por exemplo) é falha antes da troca, não omissão — o que não foi
    /// observado antes não é verificado depois. Item que legitimamente não
    /// existe (sem prompt, sem canal) entra com um carimbo de ausência **não
    /// vazio** (`"ausente"`): valor em branco é falta de prova, e reprova.
    pub fn nova(
        versao_alvo: impl Into<String>,
        dados_exigem_migracao: bool,
        versao_anterior_le_dados_novos: bool,
        antes: Retrato,
        mudancas_declaradas: Vec<Item>,
    ) -> Result<Self, ErroAtualizacao> {
        if antes.is_empty() {
            return Err(ErroAtualizacao::Preservacao(vec![
                ErroPreservacao::SemItensComparados,
            ]));
        }
        let faltam = antes.nao_observados();
        if !faltam.is_empty() {
            return Err(ErroAtualizacao::Preservacao(
                faltam
                    .into_iter()
                    .map(ErroPreservacao::NaoObservado)
                    .collect(),
            ));
        }
        let versao_alvo = versao_alvo.into().trim().to_owned();
        if versao_alvo.is_empty() {
            return Err(ErroAtualizacao::VersaoAlvoVazia);
        }
        Ok(Self {
            transacao: Transacao::nova(
                versao_alvo,
                dados_exigem_migracao,
                versao_anterior_le_dados_novos,
            ),
            antes,
            mudancas_declaradas,
        })
    }

    /// A transação por baixo, para leitura de estado e decisão de rollback.
    ///
    /// **Não é o sinal de sucesso.** `EstadoTransacao::Confirmada` diz só que
    /// a versão subiu; a atualização só deu certo quando [`Self::concluir`]
    /// devolve `Ok`, que também exige a configuração preservada.
    pub fn transacao(&self) -> &Transacao {
        &self.transacao
    }

    /// O retrato observado antes da troca.
    pub fn antes(&self) -> &Retrato {
        &self.antes
    }

    /// Registra o backup feito pela casca.
    pub fn registrar_backup(&mut self, manifesto: ManifestoBackup) -> Result<(), ErroAtualizacao> {
        self.transacao.registrar_backup(manifesto)?;
        Ok(())
    }

    /// Registra o resultado da migração.
    pub fn registrar_migracao(
        &mut self,
        resultado: ResultadoMigracao,
    ) -> Result<(), ErroAtualizacao> {
        self.transacao.registrar_migracao(resultado)?;
        Ok(())
    }

    /// Libera a troca; a substituição em si é feita pela casca.
    pub fn trocar(&mut self) -> Result<(), ErroAtualizacao> {
        self.transacao.trocar()?;
        Ok(())
    }

    /// Conclui a atualização: confirma a versão executada **e** verifica a
    /// preservação.
    ///
    /// As duas provas são sempre medidas. Quando apenas uma falha, o erro é o
    /// dela; quando as duas falham, volta [`ErroAtualizacao::Conjunto`]. O
    /// estado da transação reflete o fato da confirmação mesmo quando a
    /// preservação reprova — a versão **subiu**, a atualização é que não está
    /// boa, e é isso que decide o rollback.
    pub fn concluir(
        &mut self,
        versao_executada: &str,
        depois: &Retrato,
    ) -> Result<(), ErroAtualizacao> {
        let confirmacao = self.transacao.confirmar(versao_executada);
        let preservacao = verificar(&self.antes, depois, &self.mudancas_declaradas);

        match (confirmacao, preservacao) {
            (Ok(()), Ok(())) => Ok(()),
            (Err(execucao), Ok(())) => Err(ErroAtualizacao::Execucao(execucao)),
            (Ok(()), Err(preservacao)) => Err(ErroAtualizacao::Preservacao(preservacao)),
            (Err(execucao), Err(preservacao)) => Err(ErroAtualizacao::Conjunto {
                execucao,
                preservacao,
            }),
        }
    }
}
