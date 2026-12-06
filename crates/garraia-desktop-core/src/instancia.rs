//! Identidade estavel da instalacao e guarda de escrita do Garra Setup (#2084).
//!
//! O Setup nao pode tratar "a pasta que o usuario abriu" como identidade: uma
//! atualizacao que grava no diretorio errado atinge outra instalacao. Aqui a
//! identidade vem de um arquivo (`instalacao.id`), nao do caminho, e toda
//! escrita passa por [`gravar`], que confere a dona antes e depois do rename.
//!
//! Arquivos que pertencem ao processo vivo do gateway (`gateway.lock`) ou a
//! configuracao alheia (`config_alheia.*`) nunca sao escritos por este modulo.

use std::io;

/// Arquivo que guarda a identidade estavel da instalacao.
pub const ARQUIVO_IDENTIDADE: &str = "instalacao.id";

/// Nomes que o Setup nunca escreve, mesmo com a identidade correta.
pub const RESERVADOS: [&str; 2] = ["gateway.lock", "instalacao.id"];

/// Prefixo reservado da configuracao alheia (#1636).
pub const PREFIXO_ALHEIA: &str = "config_alheia";

const TAMANHO_MIN_ID: usize = 8;
const TAMANHO_MAX_ID: usize = 64;

/// O que os arquivos da pasta dizem sobre a instalacao.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Procedencia {
    /// Pasta ainda sem marcadores de instalacao.
    Nova,
    /// Tem identidade legivel: esta e a dona.
    DestaInstalacao { id: String },
    /// Tem marcadores mas nunca recebeu identidade (instalacao anterior).
    Legada,
}

/// Recusa de identidade ou de escrita.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErroIdentidade {
    /// O diretorio de destino nao existe (o modulo nao cria nem procura outro).
    DestinoAusente,
    /// O destino e um link simbolico: gravar nele sairia da pasta aberta.
    DestinoSimbolico,
    /// Ha marcadores de instalacao e nenhuma identidade: adocao explicita.
    AdocaoNecessaria,
    /// A pasta pertence a outra instalacao.
    OutraInstalacao {
        esperado: String,
        encontrado: String,
    },
    /// Conteudo de `instalacao.id` fora do formato aceito.
    IdInvalido,
    /// Nome recusado antes de qualquer escrita.
    NomeInvalido { nome: String, motivo: &'static str },
    /// Arquivo que o Setup preserva sempre.
    Reservado { nome: String },
    /// A identidade mudou entre a checagem e a gravacao.
    IdentidadeMudou,
    /// Falha de I/O, com o caminho que falhou.
    Io { caminho: String, erro: String },
}

impl std::fmt::Display for ErroIdentidade {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::DestinoAusente => write!(f, "a pasta de destino nao existe"),
            Self::DestinoSimbolico => write!(f, "a pasta de destino e um link simbolico"),
            Self::AdocaoNecessaria => write!(
                f,
                "a pasta ja tem configuracao do Garra mas nenhuma identidade: adote a instalacao explicitamente"
            ),
            Self::OutraInstalacao {
                esperado,
                encontrado,
            } => write!(
                f,
                "a pasta pertence a outra instalacao ({encontrado}); esta rodada esperava {esperado}"
            ),
            Self::IdInvalido => write!(f, "o arquivo de identidade tem conteudo invalido"),
            Self::NomeInvalido { nome, motivo } => write!(f, "nome recusado ({nome}): {motivo}"),
            Self::Reservado { nome } => {
                write!(
                    f,
                    "{nome} pertence ao gateway/configuracao alheia e nao e escrito pelo Setup"
                )
            }
            Self::IdentidadeMudou => write!(
                f,
                "a identidade da pasta mudou durante a gravacao; nada foi aplicado"
            ),
            Self::Io { caminho, erro } => write!(f, "{caminho}: {erro}"),
        }
    }
}

impl std::error::Error for ErroIdentidade {}

fn io_err(caminho: &std::path::Path, erro: io::Error) -> ErroIdentidade {
    ErroIdentidade::Io {
        caminho: caminho.display().to_string(),
        erro: erro.to_string(),
    }
}

/// Formato aceito de identidade: `[A-Za-z0-9-]`, 8..=64, sem comecar por `-`.
pub fn id_valido(id: &str) -> bool {
    let bytes = id.as_bytes();
    (TAMANHO_MIN_ID..=TAMANHO_MAX_ID).contains(&bytes.len())
        && !id.starts_with('-')
        && bytes
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || *b == b'-')
}

/// Um marcador de instalacao ja existe nesta pasta?
fn tem_marcadores(dir: &std::path::Path) -> bool {
    ["config.yml", "config.toml", "gateway.lock", "backups"]
        .iter()
        .any(|n| dir.join(n).exists())
}

/// Le a procedencia da pasta. Nao cria, nao apaga, nao segue a pasta como
/// link: quem decide o que fazer com o resultado e o chamador.
pub fn identificar(dir: &std::path::Path) -> Result<Procedencia, ErroIdentidade> {
    match std::fs::symlink_metadata(dir) {
        Ok(meta) if meta.file_type().is_symlink() => return Err(ErroIdentidade::DestinoSimbolico),
        Ok(meta) if !meta.is_dir() => return Err(ErroIdentidade::DestinoAusente),
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Err(ErroIdentidade::DestinoAusente);
        }
        Err(e) => return Err(io_err(dir, e)),
    }
    let arquivo = dir.join(ARQUIVO_IDENTIDADE);
    match std::fs::read_to_string(&arquivo) {
        Ok(conteudo) => {
            let id = conteudo.trim();
            if !id_valido(id) {
                return Err(ErroIdentidade::IdInvalido);
            }
            Ok(Procedencia::DestaInstalacao { id: id.to_string() })
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(if tem_marcadores(dir) {
            Procedencia::Legada
        } else {
            Procedencia::Nova
        }),
        Err(e) => Err(io_err(&arquivo, e)),
    }
}

/// Exige que `dir` seja a instalacao `esperado`. Nao cria pasta nem adota:
/// pasta nova e `DestinoAusente`, legada e `AdocaoNecessaria`, dona diferente
/// e `OutraInstalacao`.
pub fn garantir_dona(dir: &std::path::Path, esperado: &str) -> Result<(), ErroIdentidade> {
    match identificar(dir)? {
        Procedencia::Nova => Err(ErroIdentidade::DestinoAusente),
        Procedencia::Legada => Err(ErroIdentidade::AdocaoNecessaria),
        Procedencia::DestaInstalacao { id } if id == esperado => Ok(()),
        Procedencia::DestaInstalacao { id } => Err(ErroIdentidade::OutraInstalacao {
            esperado: esperado.to_string(),
            encontrado: id,
        }),
    }
}

/// Grava a identidade numa instalacao legada. Exige a confirmacao explicita do
/// usuario e nunca sobrescreve identidade existente.
pub fn adotar_legada(
    dir: &std::path::Path,
    id_novo: &str,
    confirmado: bool,
) -> Result<(), ErroIdentidade> {
    if !confirmado {
        let aceito = match identificar(dir) {
            Ok(_) => false,
            Err(e) => return Err(e),
        };
        // A pasta precisa ser legada E a adocao precisa ter sido confirmada.
        let _ = aceito;
        return Err(ErroIdentidade::AdocaoNecessaria);
    }
    if !id_valido(id_novo) {
        return Err(ErroIdentidade::IdInvalido);
    }
    match identificar(dir)? {
        Procedencia::Legada => gravar_identidade(dir, id_novo),
        Procedencia::Nova => Err(ErroIdentidade::DestinoAusente),
        Procedencia::DestaInstalacao { id } if id == id_novo => Ok(()),
        Procedencia::DestaInstalacao { id } => Err(ErroIdentidade::OutraInstalacao {
            esperado: id_novo.to_string(),
            encontrado: id,
        }),
    }
}

/// Escrita atomica do proprio arquivo de identidade. E o unico caminho que
/// toca `instalacao.id`, e so a partir de [`adotar_legada`].
fn gravar_identidade(dir: &std::path::Path, id: &str) -> Result<(), ErroIdentidade> {
    let destino = dir.join(ARQUIVO_IDENTIDADE);
    let temporario = dir.join(format!(".{ARQUIVO_IDENTIDADE}.tmp-{id}"));
    std::fs::write(&temporario, format!("{id}\n")).map_err(|e| io_err(&temporario, e))?;
    std::fs::rename(&temporario, &destino).map_err(|e| {
        let _ = std::fs::remove_file(&temporario);
        io_err(&destino, e)
    })
}

fn validar_nome(nome: &str) -> Result<(), ErroIdentidade> {
    if nome.is_empty() || nome == "." || nome == ".." {
        return Err(ErroIdentidade::NomeInvalido {
            nome: nome.to_string(),
            motivo: "nome vazio ou relativo",
        });
    }
    if nome.contains('/') || nome.contains('\\') || nome.contains('\0') {
        return Err(ErroIdentidade::NomeInvalido {
            nome: nome.to_string(),
            motivo: "nome com separador de caminho",
        });
    }
    if nome.starts_with('-') {
        return Err(ErroIdentidade::NomeInvalido {
            nome: nome.to_string(),
            motivo: "nome comecando por hifen",
        });
    }
    let reservado = RESERVADOS.contains(&nome) || nome.starts_with(PREFIXO_ALHEIA);
    if reservado {
        return Err(ErroIdentidade::Reservado {
            nome: nome.to_string(),
        });
    }
    Ok(())
}

/// Unico caminho de escrita do Setup. Ordem: nome -> dona -> grava temp ->
/// confere a identidade de novo -> rename.
pub fn gravar(
    dir: &std::path::Path,
    esperado: &str,
    nome: &str,
    bytes: &[u8],
) -> Result<(), ErroIdentidade> {
    validar_nome(nome)?;
    garantir_dona(dir, esperado)?;

    let destino = dir.join(nome);
    let temporario = dir.join(format!(".{nome}.tmp-{esperado}"));
    std::fs::write(&temporario, bytes).map_err(|e| io_err(&temporario, e))?;

    // Reconfere depois da escrita: se a pasta passou a pertencer a outra
    // instalacao, o temporario e descartado sem tocar no destino.
    aplicar_rename(dir, esperado, &temporario, &destino)
}

/// Segundo tempo da escrita: reconfere a dona e so entao renomeia. Separado de
/// [`gravar`] para o teste conseguir exercitar a janela entre a primeira
/// checagem e o rename.
fn aplicar_rename(
    dir: &std::path::Path,
    esperado: &str,
    temporario: &std::path::Path,
    destino: &std::path::Path,
) -> Result<(), ErroIdentidade> {
    if garantir_dona(dir, esperado).is_err() {
        let _ = std::fs::remove_file(temporario);
        return Err(ErroIdentidade::IdentidadeMudou);
    }

    std::fs::rename(temporario, destino).map_err(|e| {
        let _ = std::fs::remove_file(temporario);
        io_err(destino, e)
    })
}

#[cfg(test)]
mod tests;
