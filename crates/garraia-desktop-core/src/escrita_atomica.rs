//! Gravacao atomica do `config.yml` depois da migracao (#2087, S04-g).
//!
//! A migracao ([`crate::credenciais_migracao::migrar_do_texto`]) devolve o texto
//! sem a linha do segredo, mas quem grava e a casca. Escrever direto no destino
//! abre duas janelas ruins: outro processo pode reescrever o `config.yml` entre
//! a leitura e a gravacao (e o texto migrado apagaria essa escrita), e uma falha
//! no meio do `write` deixa um arquivo truncado — a proxima inicializacao do
//! agente leria config pela metade.
//!
//! O contrato deste modulo:
//!
//! - o conteudo em disco tem de ser exatamente o que foi lido
//!   (`original_conferido`); divergencia recusa a gravacao **sem** tocar no
//!   arquivo, e o chamador relê;
//! - o novo texto vai para um temporario no **mesmo** diretorio, com `0600`,
//!   `fsync`, `rename` sobre o destino e `fsync` do diretorio — o destino
//!   muda inteiro ou nao muda;
//! - nenhum temporario sobrevive, nem no sucesso nem na falha;
//! - o temporario nunca e criado se o diretorio do destino nao existe: este
//!   modulo nao cria pastas por conta propria.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

/// Falha da gravacao, ja classificada para o chamador decidir.
#[derive(Debug, thiserror::Error)]
pub enum FalhaGravacao {
    /// O arquivo em disco ja nao e o que foi lido: outro processo o reescreveu
    /// (ou ele apareceu onde se esperava ausencia). Nada foi gravado.
    #[error("o arquivo em '{destino}' mudou desde a leitura; nada foi gravado")]
    MudouDesdeALeitura {
        /// Caminho do destino.
        destino: PathBuf,
    },
    /// Falha de I/O antes do `rename`: o destino continua intacto.
    #[error("falha ao gravar '{destino}': {fonte}")]
    Io {
        /// Caminho do destino.
        destino: PathBuf,
        /// Erro original.
        #[source]
        fonte: std::io::Error,
    },
}

/// Grava `texto` em `destino` de forma atomica, desde que o conteudo atual em
/// disco seja exatamente `original_conferido`.
///
/// `original_conferido` e o que o chamador leu antes de migrar; para um arquivo
/// que nao existia, passe `b""` e o destino precisa continuar ausente.
pub fn gravar_texto_atomico(
    destino: &Path,
    original_conferido: &[u8],
    texto: &str,
) -> Result<(), FalhaGravacao> {
    let atual = ler_atual(destino);
    // Original vazio significa "o arquivo nao existia"; ausencia e igualdade
    // entao, e um arquivo que apareceu desde a leitura e divergencia.
    let inalterado = match atual {
        Some(bytes) => bytes == original_conferido,
        None => original_conferido.is_empty(),
    };
    if !inalterado {
        return Err(FalhaGravacao::MudouDesdeALeitura {
            destino: destino.to_path_buf(),
        });
    }

    let pai = destino.parent().unwrap_or_else(|| Path::new("."));
    let temporario = temporario_ao_lado(destino);

    let resultado = (|| -> std::io::Result<()> {
        let mut arquivo = abrir_novo(&temporario)?;
        arquivo.write_all(texto.as_bytes())?;
        arquivo.sync_all()?;
        drop(arquivo);
        fs::rename(&temporario, destino)?;
        sincronizar_diretorio(pai);
        Ok(())
    })();

    match resultado {
        Ok(()) => Ok(()),
        Err(fonte) => {
            // Nada depois do rename e removable aqui: se o rename deu certo, o
            // temporario ja nao existe e o destino esta completo.
            let _ = fs::remove_file(&temporario);
            Err(FalhaGravacao::Io {
                destino: destino.to_path_buf(),
                fonte,
            })
        }
    }
}

/// Conteudo atual do destino, ou `None` quando ele (ou o diretorio dele) nao
/// existe. Erros de leitura sao tratados como "nao e o que esperavamos", porque
/// o chamador nao pode provar que o conteudo e o mesmo.
fn ler_atual(destino: &Path) -> Option<Vec<u8>> {
    fs::read(destino).ok()
}

/// Temporario no mesmo diretorio (obrigatorio para o `rename` ser atomico no
/// mesmo sistema de arquivos).
fn temporario_ao_lado(destino: &Path) -> PathBuf {
    let mut nome = destino.file_name().unwrap_or_default().to_os_string();
    nome.push(format!(".{}.tmp", std::process::id()));
    destino.with_file_name(nome)
}

/// Cria o temporario sem truncar um homonimo ja existente e ja com `0600`
/// (o modo do destino antigo nao e herdado — ele pode estar 0644).
fn abrir_novo(temporario: &Path) -> std::io::Result<File> {
    let mut opcoes = OpenOptions::new();
    opcoes.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opcoes.mode(0o600);
    }
    opcoes.open(temporario)
}

/// `fsync` do diretorio para o `rename` persistir num desligamento. Best effort
/// em plataformas onde abrir diretorio para `sync_all` nao e suportado.
fn sincronizar_diretorio(pai: &Path) {
    #[cfg(unix)]
    {
        if let Ok(arquivo) = File::open(pai) {
            let _ = arquivo.sync_all();
        }
    }
    #[cfg(not(unix))]
    {
        let _ = pai;
    }
}
