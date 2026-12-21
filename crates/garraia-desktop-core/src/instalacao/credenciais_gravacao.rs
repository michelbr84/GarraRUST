//! Gravacao da credencial coletada na tela do Setup (#2087, S04-am).
//!
//! A vista da etapa de credenciais promete `coletar_valor` quando o cofre aceita
//! escrita (`credenciais_vista`), mas ate esta fatia nenhuma porta aceitava o
//! valor digitado: a unica escrita vinha da migracao do legado. Esta e a porta
//! unica dessa entrada.
//!
//! Regras:
//!
//! 1. **Valor transitorio validado em memoria primeiro.** Vazio, com caractere
//!    de controle (quebra de linha inclusive) ou acima de [`TAMANHO_MAXIMO`]
//!    recusa **sem** tocar no cofre — um segredo colado por engano nao pode
//!    virar escrita.
//! 2. **Igual ao presente nao e troca.** Mesmo valor devolve
//!    [`RelatoGravacao::JaGravada`] sem reescrever e sem mexer no backup.
//! 3. **Substituicao garante copia de retorno antes de trocar.** Com credencial
//!    viva diferente da nova, [`criar_backup`] roda primeiro. Backup divergente
//!    ja existente e copia boa do passado: e preservado (nao sobrescrito, nao
//!    motivo de recusa). Copia que nao pode ser confirmada recusa a troca
//!    inteira — o principal nao e tocado.
//! 4. **A troca em si e** [`substituir`]: releitura divergente reverte ao
//!    anterior. Nada neste modulo escreve fora do cofre do alvo.

use crate::credenciais::{
    Alvo, Cofre, ErroCofre, EstadoCofre, FalhaTroca, RelatoTroca, substituir,
};
use crate::credenciais_backup::{FalhaBackup, RelatoBackup, criar_backup};

/// Teto do valor aceito da tela. Chaves de API e tokens ficam muito abaixo
/// disso; acima, e erro de colagem (arquivo inteiro, certificado), nao segredo.
pub const TAMANHO_MAXIMO: usize = 4096;

/// Resultado de [`gravar`]. Nenhuma variante carrega o valor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelatoGravacao {
    /// Gravou a primeira credencial do alvo (nao havia anterior).
    Gravado,
    /// Substituiu a credencial anterior; a copia de retorno foi garantida.
    Substituido,
    /// O valor recebido ja era o presente: nada foi reescrito.
    JaGravada,
}

/// Falha de [`gravar`], ja classificada para a tela.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FalhaGravacao {
    /// Valor recusado em memoria: `vazio`, `formato` ou `longo`.
    #[error("valor recusado: {0}")]
    Recusada(&'static str),
    /// O cofre recusou leitura/escrita antes da troca entrar.
    #[error("cofre: {0}")]
    Cofre(ErroCofre),
    /// A copia de retorno da credencial que sairia nao foi confirmada: a troca
    /// inteira foi recusada e o principal continua intacto.
    #[error("a copia de retorno da credencial anterior nao foi confirmada; troca recusada")]
    Backup,
    /// A releitura nao confirmou o valor novo; a troca foi revertida.
    #[error("a releitura do cofre nao confirmou a credencial; troca revertida")]
    Verificacao,
    /// O valor entrou, nao foi confirmado **e a reversao falhou**: a tela
    /// precisa pedir a credencial de novo depois de destravar o cofre.
    #[error("credencial nao confirmada e a reversao falhou; informe a credencial novamente")]
    EstadoIncerto,
}

/// Valida o valor transitorio em memoria. Recusa nao toca no cofre.
fn validar(valor: &str) -> Result<(), FalhaGravacao> {
    if valor.trim().is_empty() {
        return Err(FalhaGravacao::Recusada("vazio"));
    }
    if valor.chars().any(|c| c.is_control()) {
        return Err(FalhaGravacao::Recusada("formato"));
    }
    if valor.len() > TAMANHO_MAXIMO {
        return Err(FalhaGravacao::Recusada("longo"));
    }
    Ok(())
}

/// Grava a credencial coletada em `alvo`, sem perder a anterior.
pub fn gravar(
    cofre: &mut dyn Cofre,
    alvo: &Alvo,
    valor: &str,
) -> Result<RelatoGravacao, FalhaGravacao> {
    validar(valor)?;

    if cofre.estado() != EstadoCofre::Disponivel {
        return Err(FalhaGravacao::Cofre(ErroCofre::Indisponivel {
            estado: cofre.estado(),
        }));
    }

    let anterior = cofre.ler(alvo).map_err(FalhaGravacao::Cofre)?;
    if let Some(atual) = &anterior {
        if atual.expor() == valor {
            return Ok(RelatoGravacao::JaGravada);
        }
        // A credencial que sai precisa continuar recuperavel antes de a nova
        // entrar. Backup ja existente com outro valor e copia boa do passado:
        // `criar_backup` o preserva (`Divergente`) e isso nao bloqueia a troca.
        match criar_backup(cofre, alvo) {
            Ok(RelatoBackup::Copiado | RelatoBackup::JaGuardado) => {}
            Ok(RelatoBackup::NadaAguardar) => {}
            // Divergente: backup anterior preservado; nao ha o que refazer.
            Err(FalhaBackup::Divergente) => {}
            // Principal so com espacos nao e credencial: nao ha o que
            // recuperar, e recusar aqui travaria a tela para sempre.
            Err(FalhaBackup::ValorVazio) => {}
            Err(_) => return Err(FalhaGravacao::Backup),
        }
    }

    match substituir(cofre, alvo, valor, |novo| {
        if novo.trim().is_empty() || novo.chars().any(|c| c.is_control()) {
            return Err("valor invalido");
        }
        Ok(())
    }) {
        Ok(RelatoTroca { .. }) => Ok(match anterior {
            Some(_) => RelatoGravacao::Substituido,
            None => RelatoGravacao::Gravado,
        }),
        Err(FalhaTroca::Cofre(falha)) => Err(FalhaGravacao::Cofre(falha)),
        Err(FalhaTroca::Recusada(_)) => Err(FalhaGravacao::Recusada("formato")),
        Err(FalhaTroca::Verificacao) => Err(FalhaGravacao::Verificacao),
        Err(FalhaTroca::EstadoIncerto) => Err(FalhaGravacao::EstadoIncerto),
    }
}
