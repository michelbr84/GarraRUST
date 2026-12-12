//! Passo de instalação **autenticado** (#2085, S96).
//!
//! O download confere o `.sha256` — isso prova que os bytes chegaram iguais ao
//! manifesto. Não prova *quem* publicou: quem controla a rede e a resposta da
//! API publica o hash do próprio payload e o Setup executaria (ou elevaria)
//! um binário de terceiro com o nome do produto.
//!
//! Este módulo é a ponte que faltava entre "arquivo baixado" e "ação do plano":
//! a assinatura Minisign publicada é verificada sobre o **arquivo em disco**
//! antes de [`comando_de_instalacao`] decidir qualquer coisa. Nenhuma `Acao`
//! é devolvida sem assinatura válida — e portanto nenhuma elevação.
//!
//! # Regras que os testes fixam
//!
//! - assinatura ausente é recusa explícita (`AssinaturaAusente`), não um
//!   caminho alternativo;
//! - a verificação é sobre os bytes do arquivo, não sobre o nome nem sobre o
//!   manifesto;
//! - autenticidade não depende de elevar: AppImage/instalação direta também
//!   exigem assinatura;
//! - a ordem é verificar e só então decidir — artefato inexistente para antes
//!   de qualquer ação.

use super::Origem;
use super::aplicacao::{Acao, ErroAplicacao, Escopo, comando_de_instalacao};
use super::assinatura::{self, ErroAssinatura};
use std::path::Path;

/// Recusas do passo autenticado.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum ErroInstalacao {
    /// O artefato não trouxe `.sig`: sem prova de autoria não se executa.
    #[error("assinatura ausente: o artefato nao prova quem o publicou; ele nao sera executado")]
    AssinaturaAusente,
    /// A assinatura não confere, é de outra chave ou o arquivo não pôde ser lido.
    #[error(transparent)]
    Assinatura(#[from] ErroAssinatura),
    /// A origem/escopo não tem procedimento (recusa do plano puro).
    #[error(transparent)]
    Aplicacao(#[from] ErroAplicacao),
}

/// Decide como instalar **depois** de provar a assinatura do arquivo.
///
/// `assinatura` é o texto do `.sig` publicado; `None` (release sem `.sig`) é
/// recusa, nunca "segue sem conferir".
pub fn comando_autenticado(
    origem: Origem,
    artefato: &Path,
    escopo: Escopo,
    assinatura: Option<&str>,
) -> Result<Acao, ErroInstalacao> {
    let texto = assinatura.ok_or(ErroInstalacao::AssinaturaAusente)?;
    assinatura::verificar_arquivo(artefato, texto)?;
    Ok(comando_de_instalacao(origem, artefato, escopo)?)
}

/// Mesma decisão com uma chave arbitrária. Existe para teste; a via de produto
/// usa a chave fixa do produto em [`comando_autenticado`].
pub fn comando_autenticado_com_chave(
    origem: Origem,
    artefato: &Path,
    escopo: Escopo,
    assinatura: Option<&str>,
    chave_b64: &str,
) -> Result<Acao, ErroInstalacao> {
    let texto = assinatura.ok_or(ErroInstalacao::AssinaturaAusente)?;
    assinatura::verificar_arquivo_com_chave(chave_b64, artefato, texto)?;
    Ok(comando_de_instalacao(origem, artefato, escopo)?)
}
