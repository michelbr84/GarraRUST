//! Backup protegido dos dados antes da troca de versão (#2085, S02).
//!
//! A troca de versão só pode acontecer depois de um ponto de retorno
//! **provado**: uma cópia dos dados/configuração cujo manifesto declara cada
//! arquivo, seu tamanho e seu SHA-256, e cujo digest lateral prova que o
//! próprio manifesto não foi editado. É esse diretório que transforma
//! `PedidoRollback.backup_dados_verificado` ([`super::recuperacao`]) em um fato
//! medido, e não na existência de uma pasta.
//!
//! # Regras
//!
//! - **Não sobrescreve** um backup existente: o ponto de retorno anterior é
//!   preservado e uma segunda chamada recusa.
//! - **Origem vazia recusa**: zero arquivos não é `ManifestoBackup::verificavel`
//!   e nunca vira, silenciosamente, um rollback aprovado.
//! - **Nunca segue link simbólico**: o backup não pode copiar um alvo fora dos
//!   dados do Garra.
//! - **Nasce privado** (`0700` em pastas, `0600` em arquivos) no Unix.
//! - **Falha no meio não deixa resto**: o diretório parcial é removido, para
//!   que `verificar` nunca encontre um backup meio-escrito.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use super::execucao::ManifestoBackup;

/// Subpasta do backup que recebe os arquivos copiados.
pub const PASTA_DADOS: &str = "dados";
/// Nome do manifesto (JSON) dentro do diretório de backup.
pub const ARQUIVO_MANIFESTO: &str = "manifesto.json";
/// Nome do digest lateral: SHA-256 do `manifesto.json` em hexadecimal.
pub const ARQUIVO_DIGESTO: &str = "manifesto.sha256";

/// Versão do formato do manifesto.
const VERSAO_MANIFESTO: u32 = 1;

/// Por que um backup não pôde ser criado ou verificado.
#[derive(Debug, thiserror::Error)]
pub enum ErroBackup {
    /// Falha de sistema de arquivos.
    #[error("falha de E/S no backup em {caminho}: {fonte}")]
    Io {
        /// Caminho envolvido.
        caminho: String,
        /// Erro original.
        #[source]
        fonte: std::io::Error,
    },
    /// O destino já existe; o ponto de retorno anterior não é sobrescrito.
    #[error("o destino do backup ja existe: {0}")]
    DestinoOcupado(String),
    /// Nada a copiar: zero arquivos não forma um backup verificável.
    #[error("a origem nao tem arquivos para copiar")]
    Vazio,
    /// Um link simbólico foi encontrado na origem e não é seguido.
    #[error("link simbolico nao e copiado para o backup: {caminho}")]
    Simbolico {
        /// Caminho relativo do link dentro da origem.
        caminho: String,
    },
    /// Um nome de arquivo não é UTF-8 e não pode entrar no manifesto.
    #[error("nome de arquivo fora de UTF-8 na origem: {caminho}")]
    CaminhoNaoUtf8 {
        /// Representação de perda para diagnóstico.
        caminho: String,
    },
    /// Arquivo especial (soquete, FIFO, dispositivo) não tem conteúdo a copiar.
    #[error("arquivo especial nao e copiado para o backup: {caminho}")]
    ArquivoEspecial {
        /// Caminho relativo do arquivo especial.
        caminho: String,
    },
    /// O manifesto está ausente, ilegível ou fora do formato.
    #[error("manifesto do backup invalido: {0}")]
    ManifestoInvalido(String),
    /// O digest lateral não confere com os bytes do manifesto.
    #[error("o manifesto do backup foi alterado depois da copia")]
    ManifestoAlterado,
    /// Um arquivo do manifesto não está mais na pasta de dados.
    #[error("arquivo do backup ausente: {caminho}")]
    ArquivoAusente {
        /// Caminho relativo declarado no manifesto.
        caminho: String,
    },
    /// Um arquivo da pasta de dados não está declarado no manifesto.
    #[error("arquivo fora do manifesto no backup: {caminho}")]
    ArquivoExtra {
        /// Caminho relativo encontrado.
        caminho: String,
    },
    /// Um arquivo do backup não bate com tamanho/digest declarados.
    #[error("arquivo do backup alterado: {caminho}")]
    ArquivoAlterado {
        /// Caminho relativo do arquivo divergente.
        caminho: String,
    },
}

impl ErroBackup {
    fn io(caminho: &Path, fonte: std::io::Error) -> Self {
        ErroBackup::Io {
            caminho: caminho.display().to_string(),
            fonte,
        }
    }
}

/// Uma entrada do manifesto: caminho relativo (com `/`), tamanho e SHA-256.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntradaManifesto {
    /// Caminho relativo à origem, sempre com `/`.
    pub caminho: String,
    /// Tamanho em bytes.
    pub bytes: u64,
    /// SHA-256 do conteúdo em hexadecimal minúsculo.
    pub sha256: String,
}

/// Conteúdo do `manifesto.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifesto {
    /// Versão do formato.
    pub versao: u32,
    /// Arquivos copiados, em ordem determinística.
    pub arquivos: Vec<EntradaManifesto>,
    /// Soma dos bytes copiados.
    pub bytes_totais: u64,
}

/// Cria um backup protegido de `origem` em `destino`.
///
/// `destino` precisa não existir. Em sucesso devolve o [`ManifestoBackup`] que
/// a transação de atualização registra; em qualquer falha o diretório parcial
/// é removido antes do erro.
pub fn criar(origem: &Path, destino: &Path) -> Result<ManifestoBackup, ErroBackup> {
    if destino.exists() {
        return Err(ErroBackup::DestinoOcupado(destino.display().to_string()));
    }
    let mut arquivos = Vec::new();
    coletar(origem, origem, &mut arquivos)?;
    if arquivos.is_empty() {
        return Err(ErroBackup::Vazio);
    }
    arquivos.sort_by(|a, b| a.caminho.cmp(&b.caminho));

    criar_dir_privado(destino).map_err(|e| ErroBackup::io(destino, e))?;
    match executar_copia(origem, destino, &arquivos) {
        Ok(manifesto) => Ok(manifesto),
        Err(e) => {
            let _ = fs::remove_dir_all(destino);
            Err(e)
        }
    }
}

fn executar_copia(
    origem: &Path,
    destino: &Path,
    arquivos: &[EntradaManifesto],
) -> Result<ManifestoBackup, ErroBackup> {
    let pasta = destino.join(PASTA_DADOS);
    criar_dir_privado(&pasta).map_err(|e| ErroBackup::io(&pasta, e))?;

    let mut entradas = Vec::with_capacity(arquivos.len());
    let mut bytes_totais = 0u64;
    for entrada in arquivos {
        let origem_arquivo = origem.join(&entrada.caminho);
        let bytes = fs::read(&origem_arquivo).map_err(|e| ErroBackup::io(&origem_arquivo, e))?;
        let alvo = pasta.join(&entrada.caminho);
        if let Some(pai) = alvo.parent()
            && pai != pasta
            && !pai.exists()
        {
            criar_dir_privado(pai).map_err(|e| ErroBackup::io(pai, e))?;
        }
        escrever_arquivo_privado(&alvo, &bytes).map_err(|e| ErroBackup::io(&alvo, e))?;
        bytes_totais += bytes.len() as u64;
        entradas.push(EntradaManifesto {
            caminho: entrada.caminho.clone(),
            bytes: bytes.len() as u64,
            sha256: sha256_hex(&bytes),
        });
    }

    let manifesto = Manifesto {
        versao: VERSAO_MANIFESTO,
        arquivos: entradas,
        bytes_totais,
    };
    let bytes_manifesto =
        serde_json::to_vec(&manifesto).map_err(|e| ErroBackup::ManifestoInvalido(e.to_string()))?;
    let digest = sha256_hex(&bytes_manifesto);

    let caminho_manifesto = destino.join(ARQUIVO_MANIFESTO);
    escrever_arquivo_privado(&caminho_manifesto, &bytes_manifesto)
        .map_err(|e| ErroBackup::io(&caminho_manifesto, e))?;
    let caminho_digesto = destino.join(ARQUIVO_DIGESTO);
    escrever_arquivo_privado(&caminho_digesto, format!("{digest}\n").as_bytes())
        .map_err(|e| ErroBackup::io(&caminho_digesto, e))?;

    Ok(ManifestoBackup {
        arquivos: manifesto.arquivos.len(),
        bytes: bytes_totais,
        sha256_manifesto: digest,
    })
}

/// Lista os arquivos regulares de `raiz`, recusando links simbólicos.
fn coletar(raiz: &Path, atual: &Path, saida: &mut Vec<EntradaManifesto>) -> Result<(), ErroBackup> {
    let mut itens: Vec<PathBuf> = Vec::new();
    let leitura = fs::read_dir(atual).map_err(|e| ErroBackup::io(atual, e))?;
    for item in leitura {
        let item = item.map_err(|e| ErroBackup::io(atual, e))?;
        itens.push(item.path());
    }
    itens.sort();

    for caminho in itens {
        let meta = fs::symlink_metadata(&caminho).map_err(|e| ErroBackup::io(&caminho, e))?;
        let relativo = relativo_unix(raiz, &caminho);
        if meta.file_type().is_symlink() {
            return Err(ErroBackup::Simbolico { caminho: relativo });
        }
        if meta.is_dir() {
            coletar(raiz, &caminho, saida)?;
        } else if meta.is_file() {
            if caminho.file_name().and_then(|n| n.to_str()).is_none() {
                return Err(ErroBackup::CaminhoNaoUtf8 { caminho: relativo });
            }
            saida.push(EntradaManifesto {
                caminho: relativo,
                bytes: meta.len(),
                sha256: String::new(),
            });
        } else {
            return Err(ErroBackup::ArquivoEspecial { caminho: relativo });
        }
    }
    Ok(())
}

/// Verifica um backup no disco e devolve o manifesto medido agora.
///
/// Confere primeiro o digest lateral contra os bytes do manifesto e depois
/// cada arquivo declarado (existência, tamanho e SHA-256), recusando também
/// arquivos que não estão no manifesto.
pub fn verificar(destino: &Path) -> Result<ManifestoBackup, ErroBackup> {
    let caminho_manifesto = destino.join(ARQUIVO_MANIFESTO);
    let bytes_manifesto =
        fs::read(&caminho_manifesto).map_err(|e| ErroBackup::io(&caminho_manifesto, e))?;
    let digest_calculado = sha256_hex(&bytes_manifesto);

    let caminho_digesto = destino.join(ARQUIVO_DIGESTO);
    let texto_digesto =
        fs::read_to_string(&caminho_digesto).map_err(|e| ErroBackup::io(&caminho_digesto, e))?;
    if texto_digesto.trim() != digest_calculado {
        return Err(ErroBackup::ManifestoAlterado);
    }

    let manifesto: Manifesto = serde_json::from_slice(&bytes_manifesto)
        .map_err(|e| ErroBackup::ManifestoInvalido(e.to_string()))?;
    if manifesto.versao != VERSAO_MANIFESTO {
        return Err(ErroBackup::ManifestoInvalido(format!(
            "versao {} nao suportada",
            manifesto.versao
        )));
    }
    if manifesto.arquivos.is_empty() {
        return Err(ErroBackup::Vazio);
    }

    let pasta = destino.join(PASTA_DADOS);
    let mut bytes_totais = 0u64;
    for entrada in &manifesto.arquivos {
        let caminho = pasta.join(&entrada.caminho);
        let meta = match fs::symlink_metadata(&caminho) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(ErroBackup::ArquivoAusente {
                    caminho: entrada.caminho.clone(),
                });
            }
            Err(e) => return Err(ErroBackup::io(&caminho, e)),
        };
        if !meta.is_file() {
            return Err(ErroBackup::ArquivoAlterado {
                caminho: entrada.caminho.clone(),
            });
        }
        let bytes = fs::read(&caminho).map_err(|e| ErroBackup::io(&caminho, e))?;
        if bytes.len() as u64 != entrada.bytes || sha256_hex(&bytes) != entrada.sha256 {
            return Err(ErroBackup::ArquivoAlterado {
                caminho: entrada.caminho.clone(),
            });
        }
        bytes_totais += bytes.len() as u64;
    }
    if bytes_totais != manifesto.bytes_totais {
        return Err(ErroBackup::ArquivoAlterado {
            caminho: "<total>".to_owned(),
        });
    }

    // Nenhum arquivo na pasta de dados fora do manifesto.
    let mut presentes = Vec::new();
    listar_presentes(&pasta, &pasta, &mut presentes)?;
    presentes.sort();
    let declarados: Vec<String> = manifesto
        .arquivos
        .iter()
        .map(|a| a.caminho.clone())
        .collect();
    for caminho in presentes {
        if !declarados.contains(&caminho) {
            return Err(ErroBackup::ArquivoExtra { caminho });
        }
    }

    Ok(ManifestoBackup {
        arquivos: manifesto.arquivos.len(),
        bytes: bytes_totais,
        sha256_manifesto: digest_calculado,
    })
}

fn listar_presentes(raiz: &Path, atual: &Path, saida: &mut Vec<String>) -> Result<(), ErroBackup> {
    let leitura = fs::read_dir(atual).map_err(|e| ErroBackup::io(atual, e))?;
    for item in leitura {
        let item = item.map_err(|e| ErroBackup::io(atual, e))?;
        let caminho = item.path();
        let meta = fs::symlink_metadata(&caminho).map_err(|e| ErroBackup::io(&caminho, e))?;
        if meta.is_dir() {
            listar_presentes(raiz, &caminho, saida)?;
        } else {
            saida.push(relativo_unix(raiz, &caminho));
        }
    }
    Ok(())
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
