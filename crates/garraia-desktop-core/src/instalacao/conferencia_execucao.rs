//! Conferência da instância **executada** depois do restart (#2085, S02).
//!
//! [`super::atualizacao::Atualizacao::concluir`] recebe a versão que a casca
//! leu e prova que a versão subiu. Falta a outra metade que a #2085 pede:
//! provar que o processo que respondeu é **esta** instalação.
//!
//! Comparar só a versão aprova dois casos errados:
//!
//! - outra instalação da mesma versão no mesmo host (segunda pasta, serviço
//!   systemd, CLI de outro destino) responde o mesmo número;
//! - um processo antigo que ainda responde a versão antiga, com o diretório
//!   certo, reprova por versão — mas um processo antigo com a versão *alvo*
//!   (restart que não aconteceu, binário novo sem reinício) passaria.
//!
//! A identidade vem de [`crate::instancia`] (`instalacao.id`), o mesmo arquivo
//! que a guarda de escrita confere. Comparar caminho não serve: caminho é o que
//! o usuário abriu, não a instalação.
//!
//! Este módulo é puro: os dois relatos entram como dados. Quem lê o processo
//! vivo (health, `--version`, arquivo de identidade do diretório carregado) é a
//! casca. Relato ausente nunca é assumido igual ao esperado: sem resposta, a
//! confirmação não existe e a casca orienta a correção em vez de declarar
//! sucesso.

use thiserror::Error;

/// O que a atualização espera encontrar rodando.
///
/// `id` é a identidade da instalação de destino (`instalacao.id`) e `versao` a
/// versão alvo registrada na transação. Ambos são conferidos: o módulo não
/// normaliza identidade nem completa versão ausente.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Esperado {
    /// Identidade da instalação de destino, no formato de
    /// [`crate::instancia::id_valido`].
    pub id: String,
    /// Versão alvo da atualização.
    pub versao: String,
}

/// Os fatos que o processo vivo relatou depois do restart.
///
/// `None` = o processo não relatou o fato (não respondeu, não expõe
/// identidade). Nunca é tratado como "igual ao esperado".
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Observado {
    /// Versão executada, relatada pelo processo vivo.
    pub versao: Option<String>,
    /// Identidade da instalação carregada, relatada pelo processo vivo.
    pub id: Option<String>,
}

/// Por que a instância executada não foi confirmada.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum Recusa {
    /// O processo não relatou nada: serviço parado, health mudo ou resposta
    /// inválida. Não é sucesso e não é rollback automático — a casca orienta a
    /// correção.
    #[error("o processo vivo nao relatou versao nem identidade")]
    SemResposta,
    /// Relatou identidade, mas não a versão.
    #[error("o processo vivo nao relatou a versao executada")]
    VersaoNaoRelatada,
    /// Relatou versão, mas não a identidade: sem isso não há como separar esta
    /// instalação de outra da mesma versão.
    #[error("o processo vivo nao relatou a identidade da instalacao")]
    IdentidadeNaoRelatada,
    /// A versão executada não é a alvo.
    #[error("versao executada {relatada}; a atualizacao esperava {alvo}")]
    VersaoDivergente { alvo: String, relatada: String },
    /// Outra instalação (ou nenhuma) está rodando — mesmo que a versão case.
    #[error("instancia executada {relatado}; a atualizacao esperava {esperado}")]
    InstanciaDivergente { esperado: String, relatado: String },
    /// O esperado em si não é conferível (versão em branco, identidade fora do
    /// formato): confirmar contra isso aprovaria qualquer relato.
    #[error("esperado da conferencia invalido (versao ou identidade)")]
    EsperadoInvalido,
}

/// A instância conferida: versão e identidade relatadas, ambas casando com o
/// esperado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Confirmacao {
    /// Versão executada relatada (igual à alvo).
    pub versao: String,
    /// Identidade relatada (igual à de destino).
    pub id: String,
}

/// Confere a instância executada contra o esperado.
///
/// Ordem das recusas: esperado inválido (antes de olhar o relato) → sem
/// resposta → fato não relatado → divergência de versão → divergência de
/// instância. Nenhuma etapa completa o que a anterior não provou: identidade
/// ausente não é presumida, e versão igual não substitui a identidade.
pub fn conferir(esperado: &Esperado, observado: &Observado) -> Result<Confirmacao, Recusa> {
    let versao_alvo = esperado.versao.trim();
    let id_esperado = esperado.id.trim();
    if versao_alvo.is_empty() || !crate::instancia::id_valido(id_esperado) {
        return Err(Recusa::EsperadoInvalido);
    }

    let versao_relatada = observado.versao.as_deref().map(str::trim);
    let id_relatado = observado.id.as_deref().map(str::trim);
    if versao_relatada.is_none() && id_relatado.is_none() {
        return Err(Recusa::SemResposta);
    }
    let Some(versao_relatada) = versao_relatada.filter(|v| !v.is_empty()) else {
        return Err(Recusa::VersaoNaoRelatada);
    };
    let Some(id_relatado) = id_relatado.filter(|v| !v.is_empty()) else {
        return Err(Recusa::IdentidadeNaoRelatada);
    };

    if versao_relatada != versao_alvo {
        return Err(Recusa::VersaoDivergente {
            alvo: versao_alvo.to_owned(),
            relatada: versao_relatada.to_owned(),
        });
    }
    if id_relatado != id_esperado {
        return Err(Recusa::InstanciaDivergente {
            esperado: id_esperado.to_owned(),
            relatado: id_relatado.to_owned(),
        });
    }
    Ok(Confirmacao {
        versao: versao_relatada.to_owned(),
        id: id_relatado.to_owned(),
    })
}
