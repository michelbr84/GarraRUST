//! Ligação entre o pedido resolvido e o passo de instalação autenticado (#2085, S98).
//!
//! O resolver entrega `asset`, `url_asset` e, quando a release publica,
//! `assinatura_url`. O passo autenticado ([`super::aplicacao_autenticada`])
//! sabe decidir a `Acao` depois de provar a assinatura do arquivo — mas exige
//! a **origem** (formato do pacote) e o **escopo** (usuário ou máquina), que
//! ninguém derivava do pedido oficial.
//!
//! Este módulo fecha essa lacuna com uma tabela fechada: o nome do asset da
//! release decide a origem, e a origem decide o escopo. Nome fora da convenção
//! é recusa explícita — nunca "parece um `.deb`". Escopo inventado pediria
//! senha onde não precisa (AppImage) ou prometeria instalação de usuário para
//! um pacote que só existe por máquina.
//!
//! # Regras que os testes fixam
//!
//! - `.deb`/`.rpm`/`.msi` são por máquina; AppImage, NSIS e binário direto são
//!   por usuário;
//! - o binário sem extensão da release (`garraia-linux-x86_64`) é instalação
//!   direta, não "desconhecido";
//! - formato desconhecido para **antes** de olhar a assinatura;
//! - sem `.sig` não há `Acao`, mesmo com formato conhecido.

use super::Origem;
use super::aplicacao::{Acao, Escopo};
use super::aplicacao_autenticada::{
    ErroInstalacao, comando_autenticado, comando_autenticado_com_chave,
};
use std::path::Path;

/// Recusas do passo de instalação.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum ErroPasso {
    /// O nome do asset está fora da convenção publicada.
    #[error("formato de artefato desconhecido: {0}")]
    FormatoDesconhecido(String),
    /// Decisão autenticada recusada (assinatura ausente/inválida, escopo).
    #[error(transparent)]
    Instalacao(#[from] ErroInstalacao),
}

/// Origem de instalação a partir do nome do asset da release.
///
/// A tabela espelha `artefato::nome_asset` mais os pacotes que o pipeline de
/// release publica (`.deb`, `.rpm`, `.AppImage`, `.dmg`, `.msi`, NSIS). A
/// comparação de sufixo é minúscula para aceitar as duas grafias de
/// `AppImage`.
pub fn origem_do_asset(asset: &str) -> Result<Origem, ErroPasso> {
    let a = asset.trim().to_ascii_lowercase();
    let origem = if a.ends_with(".deb") {
        Origem::Deb
    } else if a.ends_with(".rpm") {
        Origem::Rpm
    } else if a.ends_with(".appimage") {
        Origem::AppImage
    } else if a.ends_with(".dmg") {
        Origem::Dmg
    } else if a.ends_with(".msi") {
        Origem::Msi
    } else if a.ends_with("-setup.exe") {
        // Instalador NSIS dos assets oficiais.
        Origem::Nsis
    } else if !a.is_empty()
        && !a.ends_with(".txt")
        && !a.ends_with(".json")
        && !a.ends_with(".sha256")
        && !a.ends_with(".sig")
        && a.starts_with("garra")
    {
        // `garraia-linux-x86_64`, `garraia-windows-x86_64.exe`: o binário da
        // release, instalado por cópia, não por executável de setup.
        Origem::InstalacaoDireta
    } else {
        return Err(ErroPasso::FormatoDesconhecido(asset.to_string()));
    };
    Ok(origem)
}

/// Escopo que a origem aceita.
///
/// Pacote nativo por máquina não tem instalação de usuário; prometer uma seria
/// um caminho arbitrário. O resto vive no diretório do usuário.
pub fn escopo_para(origem: Origem) -> Escopo {
    match origem {
        Origem::Deb | Origem::Rpm | Origem::Msi => Escopo::Sistema,
        _ => Escopo::Usuario,
    }
}

/// Decide a instalação do artefato oficial usando a chave do produto.
pub fn preparar(asset: &str, artefato: &Path, assinatura: Option<&str>) -> Result<Acao, ErroPasso> {
    let origem = origem_do_asset(asset)?;
    let escopo = escopo_para(origem);
    Ok(comando_autenticado(origem, artefato, escopo, assinatura)?)
}

/// Mesma decisão com uma chave arbitrária. Existe para teste; a via de produto
/// usa a chave fixa do produto em [`preparar`].
pub fn preparar_com_chave(
    asset: &str,
    artefato: &Path,
    assinatura: Option<&str>,
    chave_b64: &str,
) -> Result<Acao, ErroPasso> {
    let origem = origem_do_asset(asset)?;
    let escopo = escopo_para(origem);
    Ok(comando_autenticado_com_chave(
        origem, artefato, escopo, assinatura, chave_b64,
    )?)
}
