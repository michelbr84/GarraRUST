//! Recuperacao da credencial a partir do backup confirmado (#2087, S04-z).
//!
//! O S04-g guardou uma copia verificada no mesmo cofre
//! ([`crate::credenciais_backup`]), mas nada a promovia de volta: com a
//! credencial perdida (troca interrompida, revogacao acidental, cofre
//! reaberto vazio) a tela mandava o usuario digitar o segredo de novo, mesmo
//! com uma copia confirmada ao lado. Este modulo e a porta unica dessa volta:
//!
//! - **A decisao vem do cofre.** Trancado/ausente/sem permissao nao le backup
//!   nenhum: a acao e a de sempre ([`AcaoRecuperacao::DesbloquearGrafico`] e
//!   companhia), nunca "restaurar" um valor que o processo nao consegue ler.
//! - **So principal ausente oferece restauracao.** Credencial viva ou vencida
//!   nao e substituida por uma copia: viva continua viva, e vencida pede login
//!   novo ([`AcaoRecuperacao::Reautenticar`]) — o backup guarda o mesmo valor
//!   vencido.
//! - **A promocao e a do S04-g.** [`crate::credenciais_backup::restaurar`]
//!   nunca passa por cima de principal presente, recusa backup vazio e
//!   confirma por releitura; aqui so se traduz o relato, sem reescrever a
//!   regra.
//! - Nenhuma variante carrega o valor: a recuperacao nao devolve segredo a UI.

use crate::credenciais::{AcaoRecuperacao, Alvo, Cofre, EstadoCofre, EstadoCredencial, acao_para};
use crate::credenciais_backup::{FalhaRestauracao, RelatoRestauracao, alvo_backup, restaurar};

/// Resultado de [`recuperar`]. Nenhuma variante carrega o valor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelatoRecuperacao {
    /// Backup confirmado por releitura e promovido ao alvo principal.
    Restaurado,
    /// O principal ja estava presente: nada foi escrito (a copia nao substitui
    /// credencial viva).
    JaPresente,
    /// Nao existe backup para o alvo; nada foi escrito.
    SemBackup,
}

/// Ha um backup **nao vazio** para `alvo` neste cofre?
///
/// Falso com o cofre indisponivel: sem leitura nao ha prova de copia, e a tela
/// nao pode prometer uma restauracao que falharia no clique.
pub fn tem_backup(cofre: &dyn Cofre, alvo: &Alvo) -> bool {
    if cofre.estado() != EstadoCofre::Disponivel {
        return false;
    }
    matches!(
        cofre.ler(&alvo_backup(alvo)),
        Ok(Some(guardado)) if !guardado.expor().trim().is_empty()
    )
}

/// Acao de recuperacao considerando o backup guardado.
///
/// Igual a [`acao_para`] em tudo, exceto no caso em que o contrato pediria
/// `configurar` (credencial ausente) **e** existe copia confirmada: a tela
/// oferece `restaurar_backup` antes de pedir o segredo de novo.
pub fn acao_com_backup(
    cofre: &dyn Cofre,
    alvo: &Alvo,
    credencial: EstadoCredencial,
) -> AcaoRecuperacao {
    let estado = cofre.estado();
    if estado == EstadoCofre::Disponivel
        && credencial == EstadoCredencial::NaoConfigurado
        && tem_backup(cofre, alvo)
    {
        return AcaoRecuperacao::RestaurarBackup;
    }
    acao_para(estado, credencial)
}

/// Promove o backup de `alvo` ao alvo principal, se ele estiver ausente.
pub fn recuperar(
    cofre: &mut dyn Cofre,
    alvo: &Alvo,
) -> Result<RelatoRecuperacao, FalhaRestauracao> {
    if cofre.estado() != EstadoCofre::Disponivel {
        return Err(FalhaRestauracao::Cofre(
            crate::credenciais::ErroCofre::Indisponivel {
                estado: cofre.estado(),
            },
        ));
    }
    match restaurar(cofre, alvo)? {
        RelatoRestauracao::Restaurado => Ok(RelatoRecuperacao::Restaurado),
        RelatoRestauracao::JaPresente => Ok(RelatoRecuperacao::JaPresente),
        RelatoRestauracao::SemBackup => Ok(RelatoRecuperacao::SemBackup),
    }
}
