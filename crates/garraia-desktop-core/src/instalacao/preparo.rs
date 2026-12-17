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
//! - **encena a cópia verificada** num diretório privado de nome imprevisível,
//!   fora do diretório que a tela conhece, e devolve a ação apontando para
//!   essa cópia. Verificação e execução passam a olhar o mesmo arquivo, que
//!   nenhum outro escritor sabe nomear (achado 4 da revisão do #2191).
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

/// Teto da cópia encenada. Os maiores artefatos publicados (DMG/MSI) ficam na
/// casa das dezenas de MiB; o teto existe para que um arquivo crescido depois
/// do preparo não consuma o disco antes da verificação recusá-lo.
pub const MAX_ENCENACAO: u64 = 512 * 1024 * 1024;

/// Prefixo do diretório de encenação, dentro do temporário do processo.
const PREFIXO_ENCENA: &str = "garraia-setup-encena-";

/// Recusas do preparo vinculado.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum ErroPreparo {
    /// Identificador que este registro não emitiu, ou que já foi usado.
    #[error("preparo de instalacao desconhecido ou ja usado: prepare o artefato de novo")]
    Desconhecido,
    /// A prova (formato ou assinatura) foi recusada ao preparar ou ao liberar.
    #[error(transparent)]
    Passo(#[from] ErroPasso),
    /// Não foi possível encenar os bytes num arquivo privado para executar
    /// (arquivo crescido acima do teto, permissão, disco).
    #[error("nao foi possivel encenar o artefato para execucao: {0}")]
    Encenacao(String),
}

/// Ação liberada para execução, recalculada a partir dos bytes em disco.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Liberado {
    /// Caminho da **cópia encenada** cuja assinatura acabou de ser
    /// reverificada. É este arquivo que a execução consome — não o do
    /// diretório escolhido pela tela.
    pub artefato: PathBuf,
    /// Ação decidida pelo passo autenticado sobre essa cópia.
    pub acao: Acao,
    /// Diretório privado da encenação; `limpar` o remove.
    encenacao: Option<PathBuf>,
}

impl Liberado {
    /// Remove a cópia encenada depois da execução.
    ///
    /// Um `Liberado` clonado compartilha o diretório: o primeiro `limpar`
    /// apaga a cópia para todos. A casca chama isto uma vez, depois de
    /// executar.
    pub fn limpar(&self) {
        if let Some(dir) = &self.encenacao {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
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

    /// Consome o preparo, encena os bytes numa cópia privada e reverifica a
    /// assinatura **sobre essa cópia**.
    ///
    /// Recusa também consome: um preparo cujo arquivo mudou não pode ser
    /// tentado de novo — a tela prepara outra vez.
    pub fn liberar(&mut self, id: &str) -> Result<Liberado, ErroPreparo> {
        let preparado = self.itens.remove(id).ok_or(ErroPreparo::Desconhecido)?;
        let (dir, encenado) = encenar(&preparado.artefato)?;
        let acao = match self.decidir(&preparado.asset, &encenado, Some(&preparado.assinatura)) {
            Ok(acao) => acao,
            Err(erro) => {
                // A cópia não provou a assinatura: nada fica para executar.
                let _ = std::fs::remove_dir_all(&dir);
                return Err(ErroPreparo::Passo(erro));
            }
        };
        Ok(Liberado {
            artefato: encenado,
            acao,
            encenacao: Some(dir),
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

/// Copia `origem` para um diretório privado de nome imprevisível e devolve
/// `(diretório, caminho da cópia)`.
///
/// O diretório nasce `0700` e o arquivo `0600`, criado com `create_new` —
/// nunca reaproveita nome existente. O nome do artefato é preservado porque a
/// cópia final da instalação deriva dele. O teto é conferido pelo metadata
/// antes de qualquer cópia, e a leitura é limitada a `MAX_ENCENACAO + 1`
/// bytes para que um arquivo que cresça durante a cópia também seja recusado.
fn encenar(origem: &Path) -> Result<(PathBuf, PathBuf), ErroPreparo> {
    use std::io::Read;

    let tamanho = std::fs::metadata(origem)
        .map_err(|e| ErroPreparo::Encenacao(format!("{}: {e}", origem.display())))?
        .len();
    if tamanho > MAX_ENCENACAO {
        return Err(ErroPreparo::Encenacao("artefato acima do teto".to_string()));
    }
    let nome = origem
        .file_name()
        .ok_or_else(|| ErroPreparo::Encenacao("artefato sem nome de arquivo".to_string()))?;

    let dir = std::env::temp_dir().join(nome_unico());
    criar_dir_privado(&dir)?;
    let destino = dir.join(nome);

    let resultado = (|| -> std::io::Result<()> {
        let mut entrada = std::fs::File::open(origem)?;
        let mut saida = criar_arquivo_privado(&destino)?;
        let copiados = std::io::copy(&mut entrada.by_ref().take(MAX_ENCENACAO + 1), &mut saida)?;
        if copiados > MAX_ENCENACAO {
            return Err(std::io::Error::other("copia acima do teto"));
        }
        saida.sync_all()
    })();
    if let Err(e) = resultado {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(ErroPreparo::Encenacao(format!("{}: {e}", origem.display())));
    }
    Ok((dir, destino))
}

/// Nome do diretório de encenação: pid + relógio + contador do processo.
///
/// Não precisa ser criptográfico: o diretório nasce `0700` e o nome nunca é
/// entregue à tela. O que importa é que um escritor concorrente não consiga
/// prever nem reaproveitar o caminho.
fn nome_unico() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!(
        "{PREFIXO_ENCENA}{}-{nanos}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    )
}

fn criar_dir_privado(dir: &Path) -> Result<(), ErroPreparo> {
    // `mut` só existe no ramo unix, onde `.mode()` exige `&mut self`; construir
    // o valor em blocos cfg evita `unused_mut` no Windows (clippy `-D warnings`).
    let construtor = {
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            let mut c = std::fs::DirBuilder::new();
            c.mode(0o700);
            c
        }
        #[cfg(not(unix))]
        {
            std::fs::DirBuilder::new()
        }
    };
    construtor
        .create(dir)
        .map_err(|e| ErroPreparo::Encenacao(format!("{}: {e}", dir.display())))
}

fn criar_arquivo_privado(destino: &Path) -> std::io::Result<std::fs::File> {
    let mut opcoes = std::fs::OpenOptions::new();
    opcoes.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opcoes.mode(0o600);
    }
    opcoes.open(destino)
}
