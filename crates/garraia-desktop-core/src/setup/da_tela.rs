//! O que a **tela** pode gravar no checkpoint do Setup (#2092).
//!
//! O checkpoint chega inteiro pelo IPC, e tudo o que vem da webview e entrada
//! nao confiavel: um script na pagina le o checkpoint, troca
//! `etapas.teste_conversa` para `validado` (ou `concluido` para `true`) e
//! manda gravar. Sem guarda, isso conclui o Setup sem que nenhuma evidencia
//! tenha sido consultada — exatamente o que o teste de conversa existe para
//! impedir.
//!
//! A regra e uma so: **a tela nunca cria evidencia**. Etapa `validado` e
//! aceite final so entram no arquivo pelos caminhos do Rust que conferem a
//! prova ([`super::Setup::validar_teste_conversa`],
//! [`super::preparar_atualizacao`]). A tela pode repetir o que o disco ja
//! afirma, e pode rebaixar (reabrir, cancelar, pular etapa opcional); nao pode
//! promover.

use std::path::Path;

use super::{CheckpointSetup, ErroCheckpoint, EstadoEtapa, Etapa, VERSAO_CHECKPOINT};

/// Por que um checkpoint vindo da tela foi recusado.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RecusaDaTela {
    /// O documento e de outra versao do formato.
    #[error("checkpoint do setup na versao {encontrada}, esperada {VERSAO_CHECKPOINT}")]
    VersaoIncompativel {
        /// A versao recebida.
        encontrada: u32,
    },
    /// A tela marcou como validada uma etapa que o disco nao tem validada.
    #[error(
        "a tela nao pode marcar a etapa {etapa:?} como validada: a validacao exige evidencia conferida pelo Setup"
    )]
    EtapaPromovida {
        /// A etapa promovida sem evidencia.
        etapa: Etapa,
    },
    /// A tela marcou o aceite final que o disco nao tem.
    #[error("a tela nao pode gravar o aceite final do Setup")]
    AceitePromovido,
}

/// Por que [`gravar_checkpoint_da_tela`] nao gravou.
#[derive(Debug, thiserror::Error)]
pub enum ErroCheckpointDaTela {
    /// O documento promove estado que so evidencia promove.
    #[error(transparent)]
    Recusa(#[from] RecusaDaTela),
    /// Falha ao gravar.
    #[error(transparent)]
    Checkpoint(#[from] ErroCheckpoint),
}

/// Confere um checkpoint vindo da tela contra o que esta gravado.
///
/// `gravado` e o checkpoint atual do disco (`None` = nao ha, ou nao e
/// legivel: nada esta validado). `proposto` so passa se toda etapa `validado`
/// ja estiver `validado` em `gravado` e se `concluido` nao subir para `true`.
pub fn aceitar_checkpoint_da_tela(
    gravado: Option<&CheckpointSetup>,
    proposto: &CheckpointSetup,
) -> Result<(), RecusaDaTela> {
    if proposto.versao != VERSAO_CHECKPOINT {
        return Err(RecusaDaTela::VersaoIncompativel {
            encontrada: proposto.versao,
        });
    }
    for (etapa, estado) in &proposto.etapas {
        if *estado != EstadoEtapa::Validado {
            continue;
        }
        let ja_validada = gravado
            .and_then(|g| g.etapas.get(etapa))
            .is_some_and(|e| *e == EstadoEtapa::Validado);
        if !ja_validada {
            return Err(RecusaDaTela::EtapaPromovida { etapa: *etapa });
        }
    }
    if proposto.concluido && !gravado.is_some_and(|g| g.concluido) {
        return Err(RecusaDaTela::AceitePromovido);
    }
    Ok(())
}

/// Grava o checkpoint que a tela mandou, depois de
/// [`aceitar_checkpoint_da_tela`] contra o arquivo atual.
///
/// Arquivo atual ausente, ilegivel ou de outra versao conta como "nada
/// validado": a tela ainda consegue recomecar a jornada, mas nao consegue
/// usar um arquivo quebrado como pretexto para gravar etapa validada.
pub fn gravar_checkpoint_da_tela(
    config_dir: &Path,
    proposto: &CheckpointSetup,
) -> Result<(), ErroCheckpointDaTela> {
    let gravado = super::ler_checkpoint(config_dir).ok().flatten();
    aceitar_checkpoint_da_tela(gravado.as_ref(), proposto)?;
    super::gravar_checkpoint(config_dir, proposto)?;
    Ok(())
}
