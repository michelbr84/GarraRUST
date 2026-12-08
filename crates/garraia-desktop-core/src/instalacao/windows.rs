//! Decisão de instalação do Garra Setup no Windows (#2093, S10).
//!
//! O instalador Windows (.msi via WiX e .exe via NSIS) decide, antes de tocar
//! em qualquer arquivo, **onde** instala, **quem** precisa elevar, **o que**
//! fazer quando o executável está em uso e **o que** a desinstalação apaga.
//! Esta é a mesma pergunta do pré-voo S02 ([`super`]), mas com as regras que
//! só existem no Windows — e é aqui que elas ficam testáveis no CI Linux,
//! porque o núcleo não executa processo nem lê registro.
//!
//! # Invariantes
//!
//! 1. **Escopo nunca é inferido em silêncio.** Instalação por usuário grava em
//!    `%LOCALAPPDATA%` e não eleva; por máquina grava em `%PROGRAMFILES%` e
//!    exige elevação. Diretório do sistema com escopo por usuário é recusado em
//!    vez de "corrigido" para por máquina — mudar o destino por conta própria
//!    é como se misturam duas instalações no mesmo host.
//! 2. **Escopo diferente do existente é recusado.** Atualizar uma instalação
//!    por usuário com um pacote por máquina deixaria dois registros de
//!    desinstalação e dois diretórios de dados; o usuário precisa remover antes.
//! 3. **Executável em uso não é falha.** NSIS fecha o app e o MSI usa o Restart
//!    Manager; quando nenhum dos dois consegue, a decisão é `requer_reboot`
//!    (agendado), nunca erro silencioso no meio da cópia.
//! 4. **Desinstalar preserva dados por padrão.** Configuração, credenciais,
//!    sessões e modelos só saem com pedido explícito, e o pedido vem com aviso.
//!
//! # Somente leitura
//!
//! Nada aqui executa instalador, consulta registro ou grava arquivo: o estado
//! observado (diretório existente, processo em uso, elevação) entra como dado.

use std::path::PathBuf;
use thiserror::Error;

/// Formato de pacote distribuído para Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Formato {
    /// `.msi` gerado pelo WiX.
    Msi,
    /// `.exe` gerado pelo NSIS.
    Nsis,
}

/// Escopo da instalação no host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Escopo {
    /// Só para o usuário atual (`%LOCALAPPDATA%`), sem elevação.
    PorUsuario,
    /// Para todos os usuários (`%PROGRAMFILES%`), com elevação.
    PorMaquina,
}

/// Por que a elevação é necessária.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotivoElevacao {
    /// Escopo por máquina, que grava em diretório do sistema.
    PorMaquina,
}

/// Instalação que já existe no host, quando detectada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalacaoExistente {
    /// Escopo da instalação encontrada.
    pub escopo: Escopo,
    /// Diretório de programa da instalação encontrada.
    pub diretorio: PathBuf,
}

/// Pedido de instalação/atualização, com o que a casca já observou.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instalacao {
    /// Formato do pacote que está sendo executado.
    pub formato: Formato,
    /// Escopo pedido (pelo instalador ou pelo usuário).
    pub escopo: Escopo,
    /// Diretório de programa pretendido.
    pub diretorio: PathBuf,
    /// O processo já está elevado.
    pub elevado: bool,
    /// O executável instalado está em uso.
    pub processo_em_uso: bool,
}

/// O que fazer com o pedido.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decisao {
    /// Prosseguir; `requer_reboot` indica reinício agendado após a troca.
    Instalar {
        /// Escopo confirmado.
        escopo: Escopo,
        /// Reinício necessário para concluir a substituição.
        requer_reboot: bool,
    },
    /// Parar e pedir elevação antes de qualquer escrita.
    RequerElevacao {
        /// Por que elevar.
        motivo: MotivoElevacao,
    },
}

/// Por que o pedido é recusado.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ErroInstalacao {
    /// Caminho relativo: o destino dependeria do diretório de trabalho.
    #[error("diretorio de instalacao precisa ser absoluto")]
    NaoAbsoluto,
    /// Caminho com `..`: o alvo real difere do que a checagem compara.
    #[error("diretorio de instalacao contem '..' e precisa ser normalizado")]
    NaoNormalizado,
    /// Escopo por usuário apontando para diretório do sistema.
    #[error("escopo por usuario nao pode gravar em diretorio do sistema")]
    DestinoDoSistema {
        /// Escopo que o diretório exigiria.
        motivo: MotivoElevacao,
    },
    /// Já existe instalação com outro escopo.
    #[error("instalacao existente tem escopo diferente; remover antes de trocar")]
    EscopoDiferente {
        /// Escopo encontrado.
        existente: Escopo,
        /// Escopo pedido.
        pedido: Escopo,
    },
}

/// Plano de desinstalação.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanoRemocao {
    /// Remover binários e recursos do programa.
    pub remove_programa: bool,
    /// Remover atalhos de menu/desktop e entrada de inicialização.
    pub remove_atalhos: bool,
    /// Remover configuração, credenciais, sessões e modelos.
    pub remove_dados: bool,
    /// Avisos que a interface precisa mostrar antes de confirmar.
    pub avisos: Vec<AvisoRemocao>,
}

/// Aviso exibido antes da desinstalação.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AvisoRemocao {
    /// Os dados do usuário serão apagados junto com o programa.
    DadosPerdidos,
}

/// Diretórios do sistema em que só o escopo por máquina pode gravar.
const DIRETORIOS_SISTEMA: [&str; 3] = [
    r"C:\Program Files",
    r"C:\Program Files (x86)",
    r"C:\ProgramData",
];

/// `Path::is_absolute` segue o host, não o alvo: `C:\x` não é absoluto no
/// Linux. A regra do Windows é letra de unidade com `:` seguida de separador,
/// ou caminho UNC (`\\servidor\share`).
fn absoluto_windows(caminho: &str) -> bool {
    if caminho.starts_with(r"\\") {
        return true;
    }
    let b = caminho.as_bytes();
    b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/')
}

fn normalizado(caminho: &str) -> bool {
    !caminho
        .split(['\\', '/'])
        .any(|componente| componente == "..")
}

fn em_diretorio_sistema(caminho: &str) -> bool {
    let baixo = caminho.to_ascii_lowercase().replace('/', "\\");
    DIRETORIOS_SISTEMA.iter().any(|dir| {
        let dir = dir.to_ascii_lowercase();
        baixo == dir
            || baixo
                .strip_prefix(&dir)
                .is_some_and(|resto| resto.starts_with('\\'))
    })
}

/// Decide o que fazer com o pedido, antes de qualquer escrita.
pub fn decidir(
    pedido: &Instalacao,
    existente: Option<&InstalacaoExistente>,
) -> Result<Decisao, ErroInstalacao> {
    let caminho = pedido.diretorio.to_string_lossy();
    if !normalizado(&caminho) {
        return Err(ErroInstalacao::NaoNormalizado);
    }
    if !absoluto_windows(&caminho) {
        return Err(ErroInstalacao::NaoAbsoluto);
    }
    if pedido.escopo == Escopo::PorUsuario && em_diretorio_sistema(&caminho) {
        return Err(ErroInstalacao::DestinoDoSistema {
            motivo: MotivoElevacao::PorMaquina,
        });
    }
    if let Some(existente) = existente
        && existente.escopo != pedido.escopo
    {
        return Err(ErroInstalacao::EscopoDiferente {
            existente: existente.escopo,
            pedido: pedido.escopo,
        });
    }
    if !formato_suporta_escopo(pedido.formato, pedido.escopo) {
        // Não há formato sem suporte hoje; a função existe para que um formato
        // futuro com escopo limitado seja recusado aqui, e não em runtime.
        return Err(ErroInstalacao::DestinoDoSistema {
            motivo: MotivoElevacao::PorMaquina,
        });
    }
    if pedido.escopo == Escopo::PorMaquina && !pedido.elevado {
        return Ok(Decisao::RequerElevacao {
            motivo: MotivoElevacao::PorMaquina,
        });
    }
    Ok(Decisao::Instalar {
        escopo: pedido.escopo,
        requer_reboot: pedido.processo_em_uso,
    })
}

/// Ambos os formatos entregues hoje suportam os dois escopos; o por máquina
/// sempre passa pela checagem de elevação acima.
pub fn formato_suporta_escopo(formato: Formato, escopo: Escopo) -> bool {
    match (formato, escopo) {
        (Formato::Msi, _) | (Formato::Nsis, _) => true,
    }
}

/// Plano de desinstalação; dados só saem com pedido explícito.
pub fn plano_remocao(apagar_dados: bool) -> PlanoRemocao {
    PlanoRemocao {
        remove_programa: true,
        remove_atalhos: true,
        remove_dados: apagar_dados,
        avisos: if apagar_dados {
            vec![AvisoRemocao::DadosPerdidos]
        } else {
            Vec::new()
        },
    }
}
