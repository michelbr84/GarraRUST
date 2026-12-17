//! Restauração do backup verificado antes do binário no rollback (#2085, S02).
//!
//! A decisão ([`super::recuperacao`]) devolve
//! [`super::recuperacao::PassoRollback::RestaurarDados`] quando a versão nova já
//! migrou os dados e existe backup verificado. Falta o passo que executa isso:
//! voltar o conteúdo do diretório de dados ao backup **antes** de repor o
//! binário anterior.
//!
//! # Regras
//!
//! - O backup precisa passar por [`super::backup::verificar`] agora; diretório
//!   alterado, incompleto ou com arquivo fora do manifesto não restaura.
//! - A cópia é montada num diretório irmão (`<alvo>.restaurando`, privado) e só
//!   depois trocada pelo alvo. Assim uma falha no meio não deixa o diretório de
//!   dados pela metade.
//! - O estado atual do alvo **não é apagado**: ele é renomeado para
//!   `<alvo>.antes-do-rollback` e devolvido em [`Restauracao::anterior_preservado`],
//!   para que a casca o remova só depois de validar a versão restaurada.
//! - Resto de uma tentativa anterior (`.restaurando` ou `.antes-do-rollback`
//!   já ocupado) bloqueia sem tocar no alvo: quem escreveu aquele diretório não
//!   é esta chamada.
//! - Link simbólico no lugar do alvo, ou backup dentro do alvo, recusam
//!   (ver [`ErroRestauracao::Recursivo`]).

use sha2::{Digest, Sha256};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use super::atualizacao::Atualizacao;
use super::atualizacao_backup::{ErroBackupAtualizacao, conferir_backup_registrado};
use super::backup::{self, ErroBackup, Manifesto};

/// Sufixo do diretório de cópia em preparação.
pub const SUFIXO_RESTAURANDO: &str = ".restaurando";
/// Sufixo do diretório que preserva o estado atual do alvo.
pub const SUFIXO_ANTERIOR: &str = ".antes-do-rollback";

/// Por que a restauração não foi executada.
#[derive(Debug, thiserror::Error)]
pub enum ErroRestauracao {
    /// O backup em si não está verificável.
    #[error("backup da restauracao: {0}")]
    Backup(#[from] ErroBackup),
    /// O alvo é um link simbólico: restaurar dentro dele sairia dos dados do Garra.
    #[error("o alvo da restauracao e um link simbolico: {0}")]
    AlvoSimbolico(String),
    /// O alvo existe e não é diretório.
    #[error("o alvo da restauracao nao e diretorio: {0}")]
    AlvoNaoDiretorio(String),
    /// O caminho do alvo não tem nome próprio para derivar os diretórios irmãos.
    #[error("caminho de alvo invalido para restauracao: {0}")]
    CaminhoInvalido(String),
    /// O backup está dentro do alvo (ou o alvo dentro do backup).
    #[error("o backup e o alvo da restauracao se contem")]
    Recursivo,
    /// Sobrou um `.restaurando` de uma tentativa que não é esta.
    #[error("resto de restauracao anterior no caminho: {0}")]
    RestoPendente(String),
    /// O ponto de retorno do estado atual já está ocupado.
    #[error("ponto de retorno do estado atual ja existe: {0}")]
    AnteriorOcupado(String),
    /// Os bytes escritos não são os declarados no manifesto.
    #[error("arquivo restaurado diverge do manifesto: {caminho}")]
    Divergente {
        /// Caminho relativo divergente.
        caminho: String,
    },
    /// Falha de sistema de arquivos.
    #[error("falha de E/S na restauracao em {caminho}: {fonte}")]
    Io {
        /// Caminho envolvido.
        caminho: String,
        /// Erro original.
        #[source]
        fonte: std::io::Error,
    },
}

impl ErroRestauracao {
    fn io(caminho: &Path, fonte: std::io::Error) -> Self {
        ErroRestauracao::Io {
            caminho: caminho.display().to_string(),
            fonte,
        }
    }
}

/// Resultado de uma restauração executada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Restauracao {
    /// Arquivos restaurados.
    pub arquivos: usize,
    /// Bytes restaurados.
    pub bytes: u64,
    /// Diretório que guarda o estado atual do alvo, quando havia um.
    pub anterior_preservado: Option<PathBuf>,
}

/// Por que o passo [`super::recuperacao::PassoRollback::RestaurarDados`] não
/// foi executado.
#[derive(Debug, thiserror::Error)]
pub enum ErroRestauracaoRegistrada {
    /// O backup no disco não é o que esta atualização registrou agora.
    #[error("backup registrado na atualizacao: {0}")]
    Backup(#[from] ErroBackupAtualizacao),
    /// O backup registrado aprovou, mas a cópia/troca recusou.
    #[error("restauracao: {0}")]
    Restauracao(#[from] ErroRestauracao),
}

/// Executa o passo `RestaurarDados` do rollback a partir do backup que **esta**
/// atualização registrou.
///
/// `conferir_backup_registrado` relê o disco agora: um diretório sem registro
/// nesta jornada, ou cujo manifesto medido não é o registrado, recusa antes de
/// qualquer escrita. Só depois disso [`restaurar`] monta a cópia privada, troca
/// pelo alvo e devolve o estado atual preservado.
pub fn restaurar_do_registro(
    atualizacao: &Atualizacao,
    backup_dir: &Path,
    alvo: &Path,
) -> Result<Restauracao, ErroRestauracaoRegistrada> {
    conferir_backup_registrado(atualizacao, backup_dir)?;
    Ok(restaurar(backup_dir, alvo)?)
}

/// Restaura o backup verificado de `backup_dir` sobre o diretório de dados
/// `alvo`, preservando o estado atual do alvo num diretório irmão.
pub fn restaurar(backup_dir: &Path, alvo: &Path) -> Result<Restauracao, ErroRestauracao> {
    if superpostos(backup_dir, alvo) {
        return Err(ErroRestauracao::Recursivo);
    }

    let manifesto = ler_manifesto_verificado(backup_dir)?;
    let nome = alvo
        .file_name()
        .ok_or_else(|| ErroRestauracao::CaminhoInvalido(alvo.display().to_string()))?;
    let pai = match alvo.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let restaurando = pai.join(format!("{}{}", nome.to_string_lossy(), SUFIXO_RESTAURANDO));
    let anterior = pai.join(format!("{}{}", nome.to_string_lossy(), SUFIXO_ANTERIOR));

    let alvo_existe = match fs::symlink_metadata(alvo) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(ErroRestauracao::AlvoSimbolico(alvo.display().to_string()));
            }
            if !meta.is_dir() {
                return Err(ErroRestauracao::AlvoNaoDiretorio(
                    alvo.display().to_string(),
                ));
            }
            true
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
        Err(e) => return Err(ErroRestauracao::io(alvo, e)),
    };

    if fs::symlink_metadata(&restaurando).is_ok() {
        return Err(ErroRestauracao::RestoPendente(
            restaurando.display().to_string(),
        ));
    }
    if alvo_existe && fs::symlink_metadata(&anterior).is_ok() {
        return Err(ErroRestauracao::AnteriorOcupado(
            anterior.display().to_string(),
        ));
    }

    if let Err(e) = criar_dir_privado(&restaurando) {
        return Err(ErroRestauracao::io(&restaurando, e));
    }

    let dados = backup_dir.join(backup::PASTA_DADOS);
    let resultado = copiar_verificando(&dados, &restaurando, &manifesto)
        .and_then(|bytes| conferir_arvore(&restaurando, &manifesto).map(|()| bytes));
    let bytes = match resultado {
        Ok(bytes) => bytes,
        Err(e) => {
            let _ = fs::remove_dir_all(&restaurando);
            return Err(e);
        }
    };

    if alvo_existe && let Err(e) = fs::rename(alvo, &anterior) {
        let _ = fs::remove_dir_all(&restaurando);
        return Err(ErroRestauracao::io(alvo, e));
    }
    if let Err(e) = fs::rename(&restaurando, alvo) {
        if alvo_existe {
            // Devolve o estado atual ao lugar para não deixar o alvo vazio.
            let _ = fs::rename(&anterior, alvo);
        }
        let _ = fs::remove_dir_all(&restaurando);
        return Err(ErroRestauracao::io(alvo, e));
    }

    Ok(Restauracao {
        arquivos: manifesto.arquivos.len(),
        bytes,
        anterior_preservado: alvo_existe.then_some(anterior),
    })
}

/// Verifica o backup agora e devolve o manifesto lido (não o digest apenas).
fn ler_manifesto_verificado(backup_dir: &Path) -> Result<Manifesto, ErroRestauracao> {
    backup::verificar(backup_dir)?;
    let caminho = backup_dir.join(backup::ARQUIVO_MANIFESTO);
    let bytes = fs::read(&caminho).map_err(|e| ErroRestauracao::io(&caminho, e))?;
    let manifesto: Manifesto =
        serde_json::from_slice(&bytes).map_err(|e| ErroBackup::ManifestoInvalido(e.to_string()))?;
    Ok(manifesto)
}

/// Copia cada arquivo declarado para `destino`, conferindo os bytes lidos e
/// escritos contra tamanho/SHA-256 do manifesto (defesa em profundidade: a
/// verificação já rodou, e esta lê de novo).
fn copiar_verificando(
    dados: &Path,
    destino: &Path,
    manifesto: &Manifesto,
) -> Result<u64, ErroRestauracao> {
    let mut bytes_totais = 0u64;
    for entrada in &manifesto.arquivos {
        let origem = dados.join(&entrada.caminho);
        let bytes = fs::read(&origem).map_err(|e| ErroRestauracao::io(&origem, e))?;
        if bytes.len() as u64 != entrada.bytes || sha256_hex(&bytes) != entrada.sha256 {
            return Err(ErroRestauracao::Divergente {
                caminho: entrada.caminho.clone(),
            });
        }
        let alvo = destino.join(&entrada.caminho);
        if let Some(pai) = alvo.parent()
            && pai != destino
            && !pai.exists()
        {
            criar_dir_privado(pai).map_err(|e| ErroRestauracao::io(pai, e))?;
        }
        escrever_arquivo_privado(&alvo, &bytes).map_err(|e| ErroRestauracao::io(&alvo, e))?;
        let escrito = fs::read(&alvo).map_err(|e| ErroRestauracao::io(&alvo, e))?;
        if escrito.len() as u64 != entrada.bytes || sha256_hex(&escrito) != entrada.sha256 {
            return Err(ErroRestauracao::Divergente {
                caminho: entrada.caminho.clone(),
            });
        }
        bytes_totais += bytes.len() as u64;
    }
    Ok(bytes_totais)
}

/// Confere que a árvore montada contém exatamente os arquivos do manifesto.
fn conferir_arvore(destino: &Path, manifesto: &Manifesto) -> Result<(), ErroRestauracao> {
    let mut presentes = Vec::new();
    listar_presentes(destino, destino, &mut presentes)?;
    presentes.sort();
    let mut declarados: Vec<String> = manifesto
        .arquivos
        .iter()
        .map(|a| a.caminho.clone())
        .collect();
    declarados.sort();
    if presentes != declarados {
        let extra = presentes
            .into_iter()
            .find(|c| !declarados.contains(c))
            .unwrap_or_else(|| "<total>".to_owned());
        return Err(ErroRestauracao::Divergente { caminho: extra });
    }
    Ok(())
}

fn listar_presentes(
    raiz: &Path,
    atual: &Path,
    saida: &mut Vec<String>,
) -> Result<(), ErroRestauracao> {
    let leitura = fs::read_dir(atual).map_err(|e| ErroRestauracao::io(atual, e))?;
    for item in leitura {
        let item = item.map_err(|e| ErroRestauracao::io(atual, e))?;
        let caminho = item.path();
        let meta = fs::symlink_metadata(&caminho).map_err(|e| ErroRestauracao::io(&caminho, e))?;
        if meta.is_dir() {
            listar_presentes(raiz, &caminho, saida)?;
        } else {
            saida.push(relativo_unix(raiz, &caminho));
        }
    }
    Ok(())
}

/// `a` e `b` são o mesmo caminho ou um contém o outro (comparação canônica
/// quando os dois existem, lexical quando um ainda não existe).
fn superpostos(a: &Path, b: &Path) -> bool {
    let ca = fs::canonicalize(a).unwrap_or_else(|_| absoluto(a));
    let cb = fs::canonicalize(b).unwrap_or_else(|_| absoluto(b));
    ca == cb || ca.starts_with(&cb) || cb.starts_with(&ca)
}

fn absoluto(p: &Path) -> PathBuf {
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|c| c.join(p))
            .unwrap_or_else(|_| p.to_path_buf())
    }
}

fn relativo_unix(raiz: &Path, caminho: &Path) -> String {
    let relativo = caminho.strip_prefix(raiz).unwrap_or(caminho);
    relativo
        .components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn criar_dir_privado(dir: &Path) -> std::io::Result<()> {
    let construtor = {
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            let mut c = fs::DirBuilder::new();
            c.mode(0o700);
            c
        }
        #[cfg(not(unix))]
        {
            fs::DirBuilder::new()
        }
    };
    construtor.create(dir)
}

fn escrever_arquivo_privado(destino: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut opcoes = fs::OpenOptions::new();
    opcoes.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opcoes.mode(0o600);
    }
    let arquivo = opcoes.open(destino)?;
    let mut escritor = std::io::BufWriter::new(arquivo);
    escritor.write_all(bytes)?;
    escritor.flush()
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}
