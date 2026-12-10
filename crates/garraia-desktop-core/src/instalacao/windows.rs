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
//!    é como se misturam duas instalações no mesmo host. A comparação é por
//!    componente e vale para qualquer unidade, para o prefixo `\\?\`, para
//!    separador repetido e para o nome curto `PROGRA~1`; a casca acrescenta
//!    os diretórios que observou nas variáveis do sistema.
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
    /// Diretórios do sistema que a casca observou (`%ProgramFiles%`,
    /// `%ProgramFiles(x86)%`, `%ProgramData%`). Somam-se aos nomes
    /// conhecidos; vazio quando a casca não observou nada.
    pub diretorios_sistema: Vec<PathBuf>,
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
    /// Caminho com `.` ou `..`: o alvo real difere do que a checagem compara.
    #[error("diretorio de instalacao contem '.' ou '..' e precisa ser normalizado")]
    NaoNormalizado,
    /// Escopo por usuário apontando para diretório do sistema.
    #[error("escopo por usuario nao pode gravar em diretorio do sistema")]
    DestinoDoSistema {
        /// Escopo que o diretório exigiria.
        motivo: MotivoElevacao,
    },
    /// Escopo por máquina apontando para destino que um usuário comum grava
    /// (perfil de usuário ou compartilhamento de rede): o binário instalado
    /// com elevação poderia ser trocado sem elevação.
    #[error("escopo por maquina nao pode gravar em perfil de usuario ou na rede")]
    DestinoGravavelPeloUsuario,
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

/// Primeiro componente, em qualquer unidade, que só o escopo por máquina
/// grava. A unidade não entra na comparação: o Windows pode estar em `D:`.
const NOMES_SISTEMA: [&str; 5] = [
    "program files",
    "program files (x86)",
    "program files (arm)",
    "programdata",
    "windows",
];

/// Prefixo dos nomes curtos (8.3) de `Program Files`, `Program Files (x86)`
/// e `ProgramData`: `PROGRA~1`, `PROGRA~2`, `PROGRA~3`. Qual número aponta
/// para qual diretório depende do volume, então o prefixo inteiro é tratado
/// como diretório do sistema.
const PREFIXO_CURTO_SISTEMA: &str = "progra~";

/// Junção NT que resolve para `%ProgramData%` em todo Windows moderno.
const JUNCAO_PROGRAMDATA: [&str; 2] = ["users", "all users"];

/// Raiz de um caminho absoluto do Windows.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Raiz {
    /// Letra de unidade, em minúscula.
    Unidade(char),
    /// Caminho UNC (`\\servidor\share`); servidor e share são os dois
    /// primeiros componentes.
    Unc,
}

/// Caminho já separado em componentes comparáveis.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Partes {
    raiz: Raiz,
    /// Veio pela rede (UNC). Compartilhamento administrativo
    /// (`\\host\C$\...`) vira `Raiz::Unidade`, mas continua marcado aqui.
    via_rede: bool,
    /// Componentes em minúscula, sem vazio, sem ponto ou espaço final.
    componentes: Vec<String>,
}

/// Separa o caminho pela regra do **Windows**, não a do host:
/// `Path::is_absolute` segue o host, e `C:\x` não é absoluto no Linux.
///
/// Absoluto é letra de unidade com `:` seguida de separador, ou UNC com
/// servidor e share. Os prefixos de dispositivo `\\?\` e `\\.\` são
/// retirados antes, para que `\\?\C:\Program Files` seja comparado como
/// `C:\Program Files`. Separador repetido não cria componente; `.` e `..`
/// são recusados, porque o alvo real deixaria de ser o que a checagem compara.
fn partes(caminho: &str) -> Result<Partes, ErroInstalacao> {
    let texto = caminho.replace('/', "\\");
    let (sem_dispositivo, dispositivo) = match texto
        .strip_prefix(r"\\?\")
        .or_else(|| texto.strip_prefix(r"\\.\"))
    {
        Some(resto) => (resto, true),
        None => (texto.as_str(), false),
    };
    let unc_de_dispositivo = dispositivo
        .then(|| sem_dispositivo.get(..4))
        .flatten()
        .filter(|inicio| inicio.eq_ignore_ascii_case(r"UNC\"))
        .and_then(|_| sem_dispositivo.get(4..));
    let (raiz, resto) = if let Some(resto) = unc_de_dispositivo {
        (Raiz::Unc, resto)
    } else if let Some(resto) = sem_dispositivo.strip_prefix(r"\\").filter(|_| !dispositivo) {
        (Raiz::Unc, resto)
    } else {
        let mut letras = sem_dispositivo.chars();
        match (letras.next(), letras.next(), letras.next()) {
            (Some(unidade), Some(':'), Some('\\')) if unidade.is_ascii_alphabetic() => {
                (Raiz::Unidade(unidade.to_ascii_lowercase()), letras.as_str())
            }
            _ => return Err(ErroInstalacao::NaoAbsoluto),
        }
    };
    let mut componentes = Vec::new();
    for bruto in resto.split('\\').filter(|c| !c.is_empty()) {
        // `:` dentro de componente é fluxo NTFS (`Program Files::$INDEX_ALLOCATION`
        // abre o próprio diretório); o `:` da unidade já saiu com a raiz.
        if bruto == "." || bruto == ".." || bruto.contains(':') {
            return Err(ErroInstalacao::NaoNormalizado);
        }
        // O Windows ignora ponto e espaço no fim do nome: `Program Files.`
        // abre `Program Files`.
        let nome = bruto.trim_end_matches(['.', ' ']);
        if nome.is_empty() {
            return Err(ErroInstalacao::NaoNormalizado);
        }
        // Maiúscula antes de minúscula: `ı` e `ſ` sobem para `I` e `S` (como
        // na tabela de maiúsculas do NTFS) e só então são comparados.
        componentes.push(nome.to_uppercase().to_lowercase());
    }
    if raiz == Raiz::Unc && componentes.len() < 2 {
        return Err(ErroInstalacao::NaoAbsoluto);
    }
    let via_rede = raiz == Raiz::Unc;
    // `\\host\C$\Program Files` é o `C:\Program Files` daquele host.
    let unidade_admin = (raiz == Raiz::Unc)
        .then(|| componentes.get(1))
        .flatten()
        .and_then(|share| match share.as_bytes() {
            [letra, b'$'] if letra.is_ascii_alphabetic() => Some(char::from(*letra)),
            _ => None,
        });
    if let Some(unidade) = unidade_admin {
        return Ok(Partes {
            raiz: Raiz::Unidade(unidade),
            via_rede,
            componentes: componentes.split_off(2),
        });
    }
    Ok(Partes {
        raiz,
        via_rede,
        componentes,
    })
}

/// O destino fica em diretório que só o escopo por máquina grava?
///
/// Vale a lista de nomes conhecidos em qualquer unidade, os nomes curtos
/// 8.3 e os diretórios que a casca observou em `%ProgramFiles%`,
/// `%ProgramFiles(x86)%` e `%ProgramData%` (que podem ter sido movidos).
/// A comparação é por componente: `C:\ProgramData2` não é `C:\ProgramData`.
/// Compartilhamento administrativo (`\\host\C$\Program Files`) é
/// comparado como a unidade que ele expõe.
fn em_diretorio_sistema(destino: &Partes, observados: &[PathBuf]) -> bool {
    let por_nome = matches!(destino.raiz, Raiz::Unidade(_))
        && (destino.componentes.first().is_some_and(|primeiro| {
            NOMES_SISTEMA.contains(&primeiro.as_str())
                || primeiro
                    .strip_prefix(PREFIXO_CURTO_SISTEMA)
                    .is_some_and(|n| n.starts_with(|c: char| c.is_ascii_digit()))
        }) || destino
            .componentes
            .starts_with(&JUNCAO_PROGRAMDATA.map(String::from)));
    por_nome
        || observados.iter().any(|dir| {
            partes(&dir.to_string_lossy()).is_ok_and(|sistema| {
                sistema.raiz == destino.raiz
                    && !sistema.componentes.is_empty()
                    && destino.componentes.starts_with(&sistema.componentes)
            })
        })
}

/// Decide o que fazer com o pedido, antes de qualquer escrita.
pub fn decidir(
    pedido: &Instalacao,
    existente: Option<&InstalacaoExistente>,
) -> Result<Decisao, ErroInstalacao> {
    let destino = partes(&pedido.diretorio.to_string_lossy())?;
    if pedido.escopo == Escopo::PorUsuario
        && em_diretorio_sistema(&destino, &pedido.diretorios_sistema)
    {
        return Err(ErroInstalacao::DestinoDoSistema {
            motivo: MotivoElevacao::PorMaquina,
        });
    }
    if pedido.escopo == Escopo::PorMaquina
        && (destino.via_rede
            || (destino.componentes.first().is_some_and(|c| c == "users")
                && !em_diretorio_sistema(&destino, &pedido.diretorios_sistema)))
    {
        return Err(ErroInstalacao::DestinoGravavelPeloUsuario);
    }
    if let Some(existente) = existente
        && existente.escopo != pedido.escopo
    {
        return Err(ErroInstalacao::EscopoDiferente {
            existente: existente.escopo,
            pedido: pedido.escopo,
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
