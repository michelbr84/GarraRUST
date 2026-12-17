//! Migracao da credencial legada para o cofre do SO (#2087, S04-f).
//!
//! Instalacoes antigas deixaram a credencial em texto aberto (config/.env). A
//! atualizacao precisa levar esse valor para o cofre **sem** apagar a unica
//! credencial valida antes de provar que a nova persistiu, e **sem** migrar em
//! silencio dados de outra instalacao.
//!
//! Este modulo e a porta unica dessa decisao:
//!
//! - instalacao do legado diferente do alvo -> recusa, nada e escrito;
//! - legado vazio -> recusa (gravar vazio apagaria a credencial util);
//! - cofre ausente/bloqueado -> recusa com o estado, nada e escrito;
//! - cofre ja com valor **igual** -> [`RelatoMigracao::JaPresente`], sem
//!   reescrever;
//! - cofre com valor **divergente** -> recusa, o valor existente continua
//!   intacto (sobrescrever a unica credencial valida por um legado duvidoso e
//!   exatamente o que a issue proibe);
//! - cofre vazio -> grava e **rele** o valor; releitura divergente reverte ao
//!   estado anterior, e reversao que falha e [`FalhaMigracao::EstadoIncerto`].
//!
//! O legado nunca e apagado aqui: o relato diz quando ele **pode** ser
//! removido ([`RelatoMigracao::legado_pode_ser_removido`]), e so a casca, com a
//! credencial ja confirmada no cofre, decide remover o arquivo antigo.

use std::fmt;

use zeroize::Zeroizing;

use crate::credenciais::{
    Alvo, Cofre, ErroCofre, EstadoCofre, FalhaTroca, RelatoTroca, substituir,
};

/// Credencial que a instalacao antiga guardou em texto aberto.
///
/// `instalacao` e o identificador da instalacao que gravou o legado — um dado
/// de diagnostico, nunca o segredo.
///
/// O `Debug` e manual e redige o valor (como o de `Segredo`), e o valor e
/// zerado da memoria quando o `Legado` cai.
#[derive(Clone, PartialEq, Eq)]
pub struct Legado {
    valor: Zeroizing<String>,
    instalacao: String,
}

impl fmt::Debug for Legado {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Legado")
            .field("valor", &"<redigido>")
            .field("instalacao", &self.instalacao)
            .finish()
    }
}

impl Legado {
    /// Monta o legado. O valor continua em memoria: este tipo nunca e
    /// serializado, registrado ou mostrado na UI.
    pub fn new(valor: impl Into<String>, instalacao: impl Into<String>) -> Self {
        Self {
            valor: Zeroizing::new(valor.into()),
            instalacao: instalacao.into(),
        }
    }

    /// Valor legado (uso interno da migracao).
    fn valor(&self) -> &str {
        &self.valor
    }

    /// Instalacao de origem do legado.
    pub fn instalacao(&self) -> &str {
        &self.instalacao
    }
}

/// Falha da migracao, ja classificada para a UI decidir o fluxo.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FalhaMigracao {
    /// O legado veio de outra instalacao: migrar seria adotar dados alheios.
    #[error("legado da instalacao '{legado}', esperado '{esperada}'")]
    OutraInstalacao {
        /// Instalacao de destino (o alvo).
        esperada: String,
        /// Instalacao que gravou o legado.
        legado: String,
    },
    /// O legado esta vazio: nada a migrar, e gravar vazio apagaria a
    /// credencial util.
    #[error("legado vazio")]
    ValorVazio,
    /// O cofre ja tem outra credencial para o alvo; o legado nao a sobrescreve.
    #[error("o cofre ja tem uma credencial diferente para este alvo")]
    Divergente,
    /// A releitura do cofre nao confirmou o valor migrado; a migracao foi
    /// revertida.
    #[error("a releitura do cofre nao confirmou a credencial migrada; revertida")]
    NaoConfirmada,
    /// O valor entrou, nao foi confirmado **e a reversao falhou**: o cofre pode
    /// conter valor nao confirmado. A UI precisa pedir a credencial de novo.
    #[error("credencial migrada nao confirmada e a reversao falhou")]
    EstadoIncerto,
    /// O cofre recusou a leitura/escrita; o estado anterior continua valido.
    #[error("cofre: {0}")]
    Cofre(ErroCofre),
}

/// Resultado da migracao. Todos os casos de sucesso provam que o valor esta no
/// cofre, portanto o legado em texto aberto pode ser removido.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RelatoMigracao {
    /// O cofre ja tinha exatamente esse valor; nada foi reescrito.
    JaPresente,
    /// O valor foi gravado e confirmado por releitura.
    Migrado,
}

impl RelatoMigracao {
    /// O legado em texto aberto pode ser apagado com seguranca?
    ///
    /// Verdadeiro so nos casos de sucesso — as falhas saem por `Err` e nunca
    /// produzem um relato que autorize apagar o legado.
    pub fn legado_pode_ser_removido(&self) -> bool {
        true
    }
}

/// Migra o legado de `alvo` para o `cofre`, sem perder a credencial valida.
pub fn migrar(
    cofre: &mut dyn Cofre,
    alvo: &Alvo,
    legado: &Legado,
) -> Result<RelatoMigracao, FalhaMigracao> {
    if legado.instalacao() != alvo.conta() {
        return Err(FalhaMigracao::OutraInstalacao {
            esperada: alvo.conta().to_string(),
            legado: legado.instalacao().to_string(),
        });
    }
    if legado.valor().trim().is_empty() {
        return Err(FalhaMigracao::ValorVazio);
    }

    // Estado vivo do cofre antes de qualquer escrita: ausente/bloqueado/sem
    // permissao recusam aqui, com o estado, sem tocar no disco.
    if cofre.estado() != EstadoCofre::Disponivel {
        return Err(FalhaMigracao::Cofre(ErroCofre::Indisponivel {
            estado: cofre.estado(),
        }));
    }

    match cofre.ler(alvo) {
        Ok(Some(existente)) if existente.expor() == legado.valor() => {
            return Ok(RelatoMigracao::JaPresente);
        }
        Ok(Some(_)) => return Err(FalhaMigracao::Divergente),
        Ok(None) => {}
        Err(falha) => return Err(FalhaMigracao::Cofre(falha)),
    }

    match substituir(cofre, alvo, legado.valor(), |novo| {
        if novo.trim().is_empty() {
            return Err("valor vazio");
        }
        Ok(())
    }) {
        Ok(RelatoTroca { .. }) => Ok(RelatoMigracao::Migrado),
        Err(FalhaTroca::Cofre(falha)) => Err(FalhaMigracao::Cofre(falha)),
        Err(FalhaTroca::Recusada(_)) => Err(FalhaMigracao::ValorVazio),
        Err(FalhaTroca::Verificacao) => Err(FalhaMigracao::NaoConfirmada),
        Err(FalhaTroca::EstadoIncerto) => Err(FalhaMigracao::EstadoIncerto),
    }
}
