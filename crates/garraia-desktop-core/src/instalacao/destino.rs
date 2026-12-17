//! Política de diretório do programa no Garra Setup (#2085, S02).
//!
//! Quem escolhe onde o programa mora não é a tela: é o formato da instalação.
//! Um `.deb`/`.rpm`/MSI/NSIS é do gerenciador nativo — o Setup não pode
//! oferecer um diretório "alternativo", porque o gerenciador vai desfazer a
//! escolha no próximo upgrade. Uma instalação direta (AppImage, binário
//! copiado, `.app` fora do `/Applications`) é do usuário.
//!
//! # Regra do `install.sh`, uma fonte só
//!
//! A cadeia de candidatos para instalação não administrada é a mesma do
//! `install.sh` (`GARRAIA_INSTALL_DIR`, então `~/.local/bin` quando está no
//! `PATH`, então `/usr/local/bin`), com a mesma recusa de caminhos do sistema
//! (`/bin`, `/sbin`, `/usr/bin`, `/usr/sbin`, `/etc`) e a elevação só quando o
//! destino é `/usr/local/bin` e quem executa não é root.
//!
//! # Somente leitura
//!
//! Nada aqui toca no disco: `HOME`, `PATH` e o prefixo do Termux entram como
//! dados. Quem observa o ambiente é a casca.

use crate::instalacao::{Gerenciador, Origem};
use crate::locate::Platform;
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};
use thiserror::Error;

/// Diretórios que nunca recebem uma instalação direta.
///
/// Lista do `install.sh` — os cinco caminhos que o gerenciador nativo ou o
/// sistema operacional administram. `/usr/local/bin` não está aqui: é o
/// destino padrão com elevação.
const SISTEMA: &[&str] = &["/bin", "/sbin", "/usr/bin", "/usr/sbin", "/etc"];

/// Por que um destino foi recusado.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ErroDestino {
    /// O formato é administrado por gerenciador: não há escolha a oferecer.
    #[error("instalacao do gerenciador nativo ({0:?}): diretorio do programa nao e escolhivel")]
    EscolhaFixada(Gerenciador),
    /// Origem desconhecida: nada se promete.
    #[error("origem desconhecida: sem destino de programa")]
    OrigemDesconhecida,
    /// Caminho relativo depende do diretório de trabalho.
    #[error("destino do programa precisa ser absoluto")]
    Relativo,
    /// `..` faria o caminho real divergir do comparado.
    #[error("destino do programa contem '..' e precisa ser normalizado")]
    NaoNormalizado,
    /// Caminho administrado pelo sistema.
    #[error("destino {0} e caminho do sistema; instale por pacote nativo")]
    Sistema(String),
    /// Sem `HOME` não se propõe diretório pessoal.
    #[error("diretorio pessoal desconhecido")]
    SemHome,
}

/// No que o plano de diretórios resultou.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Destino {
    /// O gerenciador nativo decide; a interface não mostra escolha.
    DoGerenciador(Gerenciador),
    /// Instalação direta: caminho concreto e se escrever ali exige elevação.
    Direto { caminho: PathBuf, elevacao: bool },
}

impl Destino {
    /// A tela pode oferecer um campo de diretório?
    pub fn escolhivel(&self) -> bool {
        matches!(self, Destino::Direto { .. })
    }
}

/// Decide o diretório do programa.
///
/// `pedido` é a escolha explícita (`GARRAIA_INSTALL_DIR`/campo da tela);
/// `local_bin_no_path` diz se `~/.local/bin` já está no `PATH` (candidato
/// preferido, mesma regra do `install.sh`); `raiz` diz se quem executa é root
/// (elevação não é necessária nesse caso).
pub fn decidir(
    origem: Origem,
    plataforma: Platform,
    pedido: Option<&Path>,
    home: Option<&Path>,
    prefixo_termux: Option<&Path>,
    local_bin_no_path: bool,
    raiz: bool,
) -> Result<Destino, ErroDestino> {
    if let Some(gerenciador) = origem.gerenciador() {
        if pedido.is_some() {
            return Err(ErroDestino::EscolhaFixada(gerenciador));
        }
        return Ok(Destino::DoGerenciador(gerenciador));
    }

    if origem == Origem::Desconhecida {
        return Err(ErroDestino::OrigemDesconhecida);
    }

    if let Some(pedido) = pedido {
        let caminho = conferir_caminho(pedido, plataforma)?;
        let elevacao = exige_elevacao(&caminho, raiz);
        if plataforma == Platform::Other
            && prefixo_termux.map(|p| caminho.starts_with(p)) == Some(true)
        {
            return Ok(Destino::Direto {
                caminho,
                elevacao: false,
            });
        }
        return Ok(Destino::Direto { caminho, elevacao });
    }

    // Android/Termux: `$PREFIX/bin` é o único lugar instalável.
    if let Some(prefixo) = prefixo_termux.filter(|_| plataforma == Platform::Other) {
        return Ok(Destino::Direto {
            caminho: prefixo.join("bin"),
            elevacao: false,
        });
    }

    let home = home.ok_or(ErroDestino::SemHome)?;

    // `.app` fora do gerenciador: o lugar pessoal é `~/Applications`; o
    // sistema operacional também aceita `/Applications`, mas isso exige
    // elevação e não é o padrão pessoal.
    if origem == Origem::Dmg && plataforma == Platform::MacOs {
        return Ok(Destino::Direto {
            caminho: home.join("Applications"),
            elevacao: false,
        });
    }

    if local_bin_no_path {
        return Ok(Destino::Direto {
            caminho: home.join(".local/bin"),
            elevacao: false,
        });
    }

    Ok(Destino::Direto {
        caminho: PathBuf::from("/usr/local/bin"),
        elevacao: !raiz,
    })
}

/// Caminho absoluto para a plataforma, sem `..` e fora dos diretórios do
/// sistema.
///
/// A checagem é textual e segue `plataforma`, não o SO que compila: num
/// runner Windows `Path::is_absolute("/home/u")` é falso, e num Linux
/// `C:\Users` também é — os testes de uma política declarada precisam valer
/// nos dois.
fn conferir_caminho(pedido: &Path, plataforma: Platform) -> Result<PathBuf, ErroDestino> {
    if !absoluto_para(pedido, plataforma) {
        return Err(ErroDestino::Relativo);
    }
    if tem_ponto_ponto(pedido) {
        return Err(ErroDestino::NaoNormalizado);
    }
    let texto = pedido.to_string_lossy();
    for sistema in SISTEMA {
        if pedido.starts_with(sistema) {
            return Err(ErroDestino::Sistema(texto.into_owned()));
        }
    }
    Ok(pedido.to_path_buf())
}

/// O texto do caminho é absoluto na plataforma informada?
fn absoluto_para(pedido: &Path, plataforma: Platform) -> bool {
    let texto = pedido.to_string_lossy();
    match plataforma {
        // Unidade (`C:\`, `C:/`) ou UNC (`\\servidor\share`).
        Platform::Windows => {
            let bytes = texto.as_bytes();
            (bytes.len() >= 3
                && bytes[0].is_ascii_alphabetic()
                && bytes[1] == b':'
                && (bytes[2] == b'\\' || bytes[2] == b'/'))
                || texto.starts_with("\\\\")
        }
        // Unix, macOS, Termux: raiz `/`.
        _ => texto.starts_with('/'),
    }
}

/// O caminho carrega `..` como componente em qualquer dos separadores.
fn tem_ponto_ponto(pedido: &Path) -> bool {
    pedido.components().any(|c| c == Component::ParentDir)
        || pedido
            .to_string_lossy()
            .split(['/', '\\'])
            .any(|parte| parte == "..")
}

/// `/usr/local/bin` é do root; escrever ali sem ser root pede elevação.
fn exige_elevacao(caminho: &Path, raiz: bool) -> bool {
    !raiz && caminho.starts_with("/usr/local/bin")
}
