//! Preparo vinculado da instalação (#2085, revisão de segurança do #2191).
//!
//! O passo autenticado ([`super::passo_instalacao`]) decide a [`Acao`] só
//! depois de provar a assinatura do arquivo em disco. Mas a casca entregava
//! essa `Acao` para a tela e a recebia **de volta** no comando de execução:
//! qualquer script no contexto da página podia trocar `programa`/`argumentos`
//! por `/bin/sh -c …` e o Setup executaria. Isso contraria o invariante de
//! `capabilities/setup.json` — instalação sai do Rust, nunca da webview.
//!
//! Aqui a decisão fica do lado do Rust: [`RegistroPreparos::preparar`] guarda
//! o que foi provado (asset, caminho e texto da assinatura) e devolve um
//! identificador; [`RegistroPreparos::liberar`] é a única forma de obter uma
//! ação executável e
//!
//! - só aceita um identificador que este registro emitiu;
//! - consome o preparo (uso único — a mesma prova não executa duas vezes);
//! - **reverifica a assinatura sobre os bytes em disco** e recalcula a ação,
//!   fechando a janela entre "conferido" e "executado" (o arquivo vive num
//!   diretório gravável pelo usuário).
//!
//! O identificador não precisa ser secreto: preparar exige uma assinatura
//! válida da chave do produto, então o máximo que um script da página
//! consegue é instalar um artefato genuinamente assinado.

use super::aplicacao::Acao;
use super::passo_instalacao::{self, ErroPasso};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Quantos preparos ficam guardados. A tela prepara um artefato por vez; o
/// teto só impede que chamadas repetidas acumulem memória sem fim.
const MAX_PENDENTES: usize = 16;

/// Recusas do preparo vinculado.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum ErroPreparo {
    /// Identificador que este registro não emitiu, ou que já foi usado.
    #[error("preparo de instalacao desconhecido ou ja usado: prepare o artefato de novo")]
    Desconhecido,
    /// A prova (formato ou assinatura) foi recusada ao preparar ou ao liberar.
    #[error(transparent)]
    Passo(#[from] ErroPasso),
}

/// Ação liberada para execução, recalculada a partir dos bytes em disco.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Liberado {
    /// Caminho do artefato cuja assinatura acabou de ser reverificada.
    pub artefato: PathBuf,
    /// Ação decidida pelo passo autenticado sobre esse arquivo.
    pub acao: Acao,
}

#[derive(Debug, Clone)]
struct Preparado {
    asset: String,
    artefato: PathBuf,
    assinatura: String,
}

/// Preparos pendentes, do lado do Rust.
#[derive(Debug, Default)]
pub struct RegistroPreparos {
    /// `None` = chave fixa do produto. `Some` existe só para teste.
    chave: Option<String>,
    proximo: u64,
    itens: HashMap<String, Preparado>,
}

impl RegistroPreparos {
    /// Registro que verifica com uma chave arbitrária. Existe para teste; a
    /// via de produto usa [`RegistroPreparos::default`], com a chave fixa.
    pub fn com_chave(chave_b64: &str) -> Self {
        Self {
            chave: Some(chave_b64.to_string()),
            ..Self::default()
        }
    }

    fn decidir(
        &self,
        asset: &str,
        artefato: &Path,
        assinatura: Option<&str>,
    ) -> Result<Acao, ErroPasso> {
        match &self.chave {
            None => passo_instalacao::preparar(asset, artefato, assinatura),
            Some(chave) => passo_instalacao::preparar_com_chave(asset, artefato, assinatura, chave),
        }
    }

    /// Prova formato e assinatura, guarda o preparo e devolve o identificador
    /// junto com a ação que será executada (para a tela mostrar).
    pub fn preparar(
        &mut self,
        asset: &str,
        artefato: &Path,
        assinatura: Option<&str>,
    ) -> Result<(String, Acao), ErroPreparo> {
        // Sem `.sig` o passo autenticado recusa aqui mesmo: nada é guardado.
        let acao = self.decidir(asset, artefato, assinatura)?;
        let assinatura = assinatura.unwrap_or_default().to_string();
        if self.itens.len() >= MAX_PENDENTES {
            // O mais antigo cede lugar: um preparo abandonado não vale nada
            // sem a tela que o pediu.
            if let Some(antigo) = self.itens.keys().min_by_key(|id| numero_do_id(id)).cloned() {
                self.itens.remove(&antigo);
            }
        }
        self.proximo += 1;
        let id = format!("preparo-{}", self.proximo);
        self.itens.insert(
            id.clone(),
            Preparado {
                asset: asset.to_string(),
                artefato: artefato.to_path_buf(),
                assinatura,
            },
        );
        Ok((id, acao))
    }

    /// Consome o preparo e reverifica a assinatura sobre os bytes atuais.
    ///
    /// Recusa também consome: um preparo cujo arquivo mudou não pode ser
    /// tentado de novo — a tela prepara outra vez.
    pub fn liberar(&mut self, id: &str) -> Result<Liberado, ErroPreparo> {
        let preparado = self.itens.remove(id).ok_or(ErroPreparo::Desconhecido)?;
        let acao = self.decidir(
            &preparado.asset,
            &preparado.artefato,
            Some(&preparado.assinatura),
        )?;
        Ok(Liberado {
            artefato: preparado.artefato,
            acao,
        })
    }

    /// Quantos preparos aguardam execução.
    pub fn pendentes(&self) -> usize {
        self.itens.len()
    }
}

fn numero_do_id(id: &str) -> u64 {
    id.strip_prefix("preparo-")
        .and_then(|n| n.parse().ok())
        .unwrap_or(0)
}
