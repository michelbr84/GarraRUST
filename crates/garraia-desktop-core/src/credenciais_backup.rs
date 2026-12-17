//! Backup e restauracao de credenciais protegidas (#2087, S04-g).
//!
//! O backup **mora no mesmo cofre do SO**, num alvo derivado por
//! [`alvo_backup`]; nunca existe arquivo, `.env` ou copia em texto aberto. Isso
//! mantem a regra estrutural do modulo `credenciais`: quem tem o cofre tem o
//! backup, e quem esta trancado recebe o fluxo grafico de desbloqueio.
//!
//! Regras desta porta:
//!
//! - **Backup nunca sobrescreve backup.** Se ja existe um backup diferente, a
//!   copia e recusada ([`FalhaBackup::Divergente`]): depois de uma troca
//!   interrompida, o backup existente pode ser a unica copia boa.
//! - **Backup nunca substitui a credencial viva.** O principal fica onde esta;
//!   [`criar_backup`] so escreve no alvo derivado.
//! - **Restauracao nunca passa por cima de credencial presente**
//!   ([`RelatoRestauracao::JaPresente`]): adotar um backup sobre um valor vivo
//!   esconderia a perda que o usuario precisa ver.
//! - Toda escrita e confirmada por **releitura**; releitura que falha conta
//!   como nao confirmada. Sem confirmacao, o estado anterior volta, e falha na
//!   reversao e [`FalhaBackup::EstadoIncerto`]/[`FalhaRestauracao::EstadoIncerto`],
//!   nunca um erro que prometa o estado antigo.

use crate::credenciais::{Alvo, Cofre, ErroCofre, EstadoCofre, FalhaTroca, Segredo, substituir};

/// Alvo derivado onde a copia de `alvo` mora. Mesma conta (prefixada) e mesmo
/// campo: a chave do cofre muda, o `Alvo` original nunca e tocado.
pub fn alvo_backup(alvo: &Alvo) -> Alvo {
    Alvo::new(format!("backup::{}", alvo.conta()), alvo.campo())
}

/// Resultado de [`criar_backup`]. Nenhuma variante carrega o valor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelatoBackup {
    /// Copia gravada e confirmada por releitura.
    Copiado,
    /// Ja havia copia **igual**; nada foi reescrito.
    JaGuardado,
    /// O alvo principal esta ausente: nada a guardar.
    NadaAguardar,
}

/// Falha de [`criar_backup`], ja classificada para a UI.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FalhaBackup {
    /// O valor principal esta vazio: guardar vazio apagaria a unica copia boa.
    #[error("credencial vazia: nada a guardar")]
    ValorVazio,
    /// Ja existe um backup com outro valor; ele e preservado.
    #[error("ja existe um backup diferente para este alvo")]
    Divergente,
    /// O cofre recusou a leitura/escrita antes da copia entrar; nada mudou.
    #[error("cofre: {0}")]
    Cofre(ErroCofre),
    /// A releitura nao confirmou a copia; a copia parcial foi apagada.
    #[error("a releitura do cofre nao confirmou o backup; copia revertida")]
    Verificacao,
    /// A copia entrou, a releitura falhou **e a reversao tambem**: o cofre pode
    /// ter um backup nao confirmado.
    #[error("backup nao confirmado e a reversao falhou")]
    EstadoIncerto,
}

/// Resultado de [`restaurar`]. Nenhuma variante carrega o valor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelatoRestauracao {
    /// O principal ja estava presente: nada foi escrito.
    JaPresente,
    /// Backup confirmado por releitura e promovido ao alvo principal.
    Restaurado,
    /// Nao existe backup para o alvo; nada foi escrito.
    SemBackup,
}

/// Falha de [`restaurar`], ja classificada para a UI.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FalhaRestauracao {
    /// O backup guardado esta vazio: promover vazio apagaria o alvo.
    #[error("backup vazio: nada a restaurar")]
    ValorVazio,
    /// O cofre recusou a leitura/escrita antes da restauracao entrar.
    #[error("cofre: {0}")]
    Cofre(ErroCofre),
    /// A releitura nao confirmou a restauracao; o principal voltou ao estado
    /// anterior.
    #[error("a releitura do cofre nao confirmou a restauracao; revertida")]
    Verificacao,
    /// O valor entrou, nao foi confirmado **e a reversao falhou**: a UI precisa
    /// pedir a credencial de novo.
    #[error("restauracao nao confirmada e a reversao falhou")]
    EstadoIncerto,
}

fn exigir_disponivel(estado: EstadoCofre) -> Result<(), ErroCofre> {
    if estado == EstadoCofre::Disponivel {
        Ok(())
    } else {
        Err(ErroCofre::Indisponivel { estado })
    }
}

/// Copia a credencial viva de `alvo` para o alvo de backup.
pub fn criar_backup(cofre: &mut dyn Cofre, alvo: &Alvo) -> Result<RelatoBackup, FalhaBackup> {
    exigir_disponivel(cofre.estado()).map_err(FalhaBackup::Cofre)?;

    let principal = cofre.ler(alvo).map_err(FalhaBackup::Cofre)?;
    let Some(principal) = principal else {
        return Ok(RelatoBackup::NadaAguardar);
    };
    if principal.expor().trim().is_empty() {
        return Err(FalhaBackup::ValorVazio);
    }

    let destino = alvo_backup(alvo);
    match cofre.ler(&destino).map_err(FalhaBackup::Cofre)? {
        Some(existente) if existente.expor() == principal.expor() => {
            return Ok(RelatoBackup::JaGuardado);
        }
        Some(_) => return Err(FalhaBackup::Divergente),
        None => {}
    }

    cofre
        .gravar(&destino, Segredo::novo(principal.expor()))
        .map_err(FalhaBackup::Cofre)?;

    // Daqui em diante o backup ja pode existir: nenhuma falha sai como `Cofre`,
    // que promete o estado anterior intacto.
    let confere =
        matches!(cofre.ler(&destino), Ok(Some(relido)) if relido.expor() == principal.expor());
    if confere {
        return Ok(RelatoBackup::Copiado);
    }

    // Só se chega aqui com o destino ausente antes da copia: apagar restaura
    // exatamente o estado anterior.
    match cofre.apagar(&destino) {
        Ok(()) => Err(FalhaBackup::Verificacao),
        Err(_) => Err(FalhaBackup::EstadoIncerto),
    }
}

/// Promove o backup de `alvo` ao alvo principal, se o principal estiver ausente.
pub fn restaurar(
    cofre: &mut dyn Cofre,
    alvo: &Alvo,
) -> Result<RelatoRestauracao, FalhaRestauracao> {
    exigir_disponivel(cofre.estado()).map_err(FalhaRestauracao::Cofre)?;

    if cofre.ler(alvo).map_err(FalhaRestauracao::Cofre)?.is_some() {
        return Ok(RelatoRestauracao::JaPresente);
    }

    let backup = cofre
        .ler(&alvo_backup(alvo))
        .map_err(FalhaRestauracao::Cofre)?;
    let Some(backup) = backup else {
        return Ok(RelatoRestauracao::SemBackup);
    };
    if backup.expor().trim().is_empty() {
        return Err(FalhaRestauracao::ValorVazio);
    }

    match substituir(cofre, alvo, backup.expor(), |novo| {
        if novo.trim().is_empty() {
            return Err("valor vazio");
        }
        Ok(())
    }) {
        Ok(_) => Ok(RelatoRestauracao::Restaurado),
        Err(FalhaTroca::Cofre(falha)) => Err(FalhaRestauracao::Cofre(falha)),
        Err(FalhaTroca::Recusada(_)) => Err(FalhaRestauracao::ValorVazio),
        Err(FalhaTroca::Verificacao) => Err(FalhaRestauracao::Verificacao),
        Err(FalhaTroca::EstadoIncerto) => Err(FalhaRestauracao::EstadoIncerto),
    }
}
