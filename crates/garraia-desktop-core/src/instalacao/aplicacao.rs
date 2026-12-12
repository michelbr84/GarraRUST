//! Aplicação do plano por origem (#2085, S02).
//!
//! O plano diz *o que* vai acontecer; este módulo diz **como** cada origem se
//! aplica — qual programa, quais argumentos e, principalmente, em que passo a
//! elevação é exigida.
//!
//! # Regras que os testes fixam
//!
//! - o escopo de usuário nunca eleva: senha pedida onde não é necessária ensina
//!   a digitar senha sem ler;
//! - pacote nativo por máquina (deb, rpm, MSI) eleva, porque grava em `/usr` e
//!   `Program Files`, e **não existe** instalação de usuário para eles — pedir
//!   esse escopo é recusa explícita, nunca um caminho arbitrário prometido;
//! - NSIS e AppImage são por usuário: o instalador NSIS eleva a si mesmo pelo
//!   UAC quando precisa, então não antecipamos um prompt duplicado;
//! - origem desconhecida e artefato inválido param antes de qualquer decisão.
//!
//! # Por que argv e não linha de shell
//!
//! O caminho do artefato pode ter espaço e Unicode (`Garra Setup/Garra.deb`).
//! Uma linha de shell exigiria citação, e citação errada vira execução de outra
//! coisa. Devolver `programa` + `argumentos` separados deixa a casca chamar
//! `Command` sem passar por shell nenhum: espaço é espaço, não separador.

use super::Origem;
use std::path::Path;

/// Em que escopo a operação vai tocar o sistema.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Escopo {
    /// Só o usuário atual (`~/.local`, `%LOCALAPPDATA%`, `~/Applications`).
    Usuario,
    /// Máquina inteira (`/usr`, `Program Files`, `/Applications`).
    Sistema,
}

/// O que a casca faz com o artefato já verificado.
///
/// O `Deserialize` existe para o contrato IPC do Setup: a tela manda exatamente
/// a forma que a casca serializa (`tipo` + `snake_case`), e o comando entrega a
/// ação ao núcleo sem reimplementar a conversão.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum Acao {
    /// Executar um programa com argumentos literais.
    Rodar {
        programa: String,
        argumentos: Vec<String>,
        eleva: bool,
    },
    /// Copiar o artefato para o destino e, quando pedido, marcar executável.
    Copiar { executavel: bool },
    /// Montar a imagem para copiar o aplicativo de dentro dela.
    Montar {
        programa: String,
        argumentos: Vec<String>,
    },
}

impl Acao {
    /// Este passo precisa de credencial de administrador?
    pub fn eleva(&self) -> bool {
        matches!(self, Acao::Rodar { eleva: true, .. })
    }
}

/// Recusas da aplicação. Cada uma é uma mensagem que a interface mostra sem
/// inventar diagnóstico.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ErroAplicacao {
    #[error("a origem {origem} nao tem instalacao no escopo {escopo}")]
    EscopoSemSuporte { origem: String, escopo: String },
    #[error("origem desconhecida: nao ha procedimento de instalacao a escolher")]
    OrigemDesconhecida,
    #[error("artefato invalido: {0}")]
    ArtefatoInvalido(String),
}

fn txt_escopo(e: Escopo) -> String {
    match e {
        Escopo::Usuario => "usuario".into(),
        Escopo::Sistema => "sistema".into(),
    }
}

fn valida_artefato(p: &Path) -> Result<(), ErroAplicacao> {
    let s = p.to_string_lossy();
    if s.trim().is_empty() {
        return Err(ErroAplicacao::ArtefatoInvalido("caminho vazio".into()));
    }
    // `/` e um diretorio, nao um artefato; e caminho relativo depende do cwd de
    // quem chamou, que a interface nao controla.
    if !p.is_absolute() || p.parent().is_none() {
        return Err(ErroAplicacao::ArtefatoInvalido(format!(
            "{s}: nao e caminho absoluto de arquivo"
        )));
    }
    if p.components().count() < 2 {
        return Err(ErroAplicacao::ArtefatoInvalido(format!(
            "{s}: e a raiz do sistema"
        )));
    }
    if let Some(nome) = p.file_name() {
        if nome.is_empty() {
            return Err(ErroAplicacao::ArtefatoInvalido(format!(
                "{s}: sem nome de arquivo"
            )));
        }
    } else {
        return Err(ErroAplicacao::ArtefatoInvalido(s.into()));
    }
    Ok(())
}

fn artefato_txt(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// Procedimento de instalação para o artefato verificado.
///
/// A origem vem da sonda (quem é dono dos arquivos); o escopo, do plano
/// ([`super::plano`]). A combinação decide uma única ação — ou a recusa.
pub fn comando_de_instalacao(
    origem: Origem,
    artefato: &Path,
    escopo: Escopo,
) -> Result<Acao, ErroAplicacao> {
    valida_artefato(artefato)?;
    let caminho = artefato_txt(artefato);

    let acao = match origem {
        Origem::Deb => {
            sem_suporte(origem, escopo, Escopo::Sistema)?;
            Acao::Rodar {
                programa: "dpkg".into(),
                argumentos: vec!["-i".into(), caminho],
                eleva: true,
            }
        }
        Origem::Rpm => {
            sem_suporte(origem, escopo, Escopo::Sistema)?;
            Acao::Rodar {
                programa: "rpm".into(),
                argumentos: vec!["-U".into(), caminho],
                eleva: true,
            }
        }
        Origem::Msi => {
            sem_suporte(origem, escopo, Escopo::Sistema)?;
            Acao::Rodar {
                programa: "msiexec".into(),
                argumentos: vec!["/i".into(), caminho, "/qb".into()],
                eleva: true,
            }
        }
        // NSIS eleva a si mesmo (UAC) quando o pacote e por maquina; antecipar
        // o prompt duplicaria a caixa de senha.
        Origem::Nsis => Acao::Rodar {
            programa: caminho,
            argumentos: vec!["/S".into()],
            eleva: false,
        },
        Origem::AppImage => {
            sem_suporte(origem, escopo, Escopo::Usuario)?;
            Acao::Copiar { executavel: true }
        }
        Origem::Dmg => Acao::Montar {
            programa: "hdiutil".into(),
            argumentos: vec![
                "attach".into(),
                caminho,
                "-nobrowse".into(),
                "-noautoopen".into(),
            ],
        },
        Origem::InstalacaoDireta => {
            sem_suporte(origem, escopo, Escopo::Usuario)?;
            Acao::Copiar { executavel: true }
        }
        Origem::Desconhecida => return Err(ErroAplicacao::OrigemDesconhecida),
    };
    Ok(acao)
}

fn sem_suporte(origem: Origem, pedido: Escopo, unico: Escopo) -> Result<(), ErroAplicacao> {
    if pedido == unico {
        return Ok(());
    }
    Err(ErroAplicacao::EscopoSemSuporte {
        origem: origem.describe().into(),
        escopo: txt_escopo(pedido),
    })
}
