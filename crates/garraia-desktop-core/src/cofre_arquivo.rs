//! Alternativa criptografada propria quando o SO nao oferece chaveiro
//! (#2087, S04-h).
//!
//! A vista de credenciais, com [`EstadoCofre::Ausente`], promete: "O Garra usa
//! um cofre criptografado proprio, com desbloqueio guiado — nunca texto
//! aberto". Este modulo e o lado do produto dessa promessa: um [`Cofre`] em
//! arquivo cifrado (AES-256-GCM com chave derivada por PBKDF2, ja entregue em
//! `garraia_security::credentials::CredentialVault`) que so opera depois de
//! desbloqueado por senha.
//!
//! Regras:
//!
//! 1. **Sem desbloqueio, nada.** Antes de [`CofreArquivo::desbloquear`] o
//!    estado e [`EstadoCofre::Bloqueado`] e leitura/escrita devolvem
//!    [`ErroCofre::Indisponivel`] — a UI mostra o fluxo de desbloqueio.
//! 2. **Senha errada nao recria.** Um arquivo existente que nao abre e
//!    [`ErroDesbloqueio::SenhaIncorreta`]; o arquivo fica intacto. Recriar por
//!    cima destruiria a unica copia valida (a mesma regra da migracao).
//! 3. **Arquivo ilegivel nao e sobrescrito.** Formato corrompido vira
//!    [`ErroDesbloqueio::ArquivoIlegivel`], sem escrita.
//! 4. **Permissao restrita no alvo.** No Unix o arquivo fica `0600` ao ser
//!    criado e depois de cada gravacao.
//! 5. **Nada de diagnostico carrega senha ou valor.** O `Debug` mostra so o
//!    caminho e se esta aberto; os erros nao repetem a senha.
//! 6. **O diretório do cofre também é restrito.** `0600` no arquivo não basta:
//!    num diretório gravável por outro usuário local ele poderia renomear o
//!    cofre e pôr outro no lugar, colhendo a senha digitada. Antes de abrir,
//!    o diretório do dono é restringido a `0700` e reconferido; se continuar
//!    aberto (ou não for diretório), o desbloqueio é recusado.

use std::fmt;
use std::path::{Path, PathBuf};

use garraia_security::credentials::{CredentialError, CredentialVault};

use crate::credenciais::{Alvo, Cofre, ErroCofre, EstadoCofre, Segredo};

/// Falha ao desbloquear o cofre proprio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErroDesbloqueio {
    /// A senha nao abre o arquivo existente. O arquivo continua intacto.
    SenhaIncorreta,
    /// O arquivo existe mas nao e um cofre legivel (formato corrompido ou
    /// I/O). Nada e escrito por cima.
    ArquivoIlegivel,
    /// O diretorio onde o cofre mora nao pode ser restrito ao dono (ou nao e
    /// diretorio). Abrir ali permitiria troca/renomeio por outro usuario local.
    DiretorioInvalido,
}

impl fmt::Display for ErroDesbloqueio {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ErroDesbloqueio::SenhaIncorreta => "senha incorreta para o cofre local",
            ErroDesbloqueio::ArquivoIlegivel => "o arquivo do cofre local nao pode ser lido",
            ErroDesbloqueio::DiretorioInvalido => {
                "o diretorio do cofre nao pode ser restrito ao dono"
            }
        })
    }
}

impl std::error::Error for ErroDesbloqueio {}

/// Cofre criptografado proprio, desbloqueado por senha do usuario.
///
/// O construtor nao toca em disco: [`EstadoCofre::Bloqueado`] ate chamar
/// [`desbloquear`](CofreArquivo::desbloquear). Depois disso o adaptador cumpre
/// o contrato [`Cofre`] e pode ser usado por [`crate::credenciais::substituir`],
/// [`crate::credenciais::revogar`], backup e migracao.
pub struct CofreArquivo {
    caminho: PathBuf,
    aberto: Option<CredentialVault>,
}

impl CofreArquivo {
    /// Aponta o adaptador para o arquivo do cofre. Nenhuma leitura ainda.
    pub fn novo(caminho: impl Into<PathBuf>) -> Self {
        Self {
            caminho: caminho.into(),
            aberto: None,
        }
    }

    /// Caminho do arquivo do cofre (para a UI e para diagnostico).
    pub fn caminho(&self) -> &Path {
        &self.caminho
    }

    /// Abre o cofre com a senha do usuario; cria-o se ainda nao existir.
    ///
    /// - arquivo existente + senha correta -> desbloqueado;
    /// - arquivo existente + senha errada -> [`ErroDesbloqueio::SenhaIncorreta`],
    ///   arquivo intacto;
    /// - arquivo ilegivel -> [`ErroDesbloqueio::ArquivoIlegivel`], nada escrito;
    /// - arquivo ausente -> cria um cofre novo cifrado com a senha.
    pub fn desbloquear(&mut self, senha: &str) -> Result<(), ErroDesbloqueio> {
        if self.aberto.is_some() {
            return Ok(());
        }

        restringir_diretorio(&self.caminho)?;

        let vault = if self.caminho.is_file() {
            CredentialVault::open(&self.caminho, senha).map_err(classificar)?
        } else {
            match CredentialVault::create(&self.caminho, senha) {
                Ok(vault) => vault,
                // Corrida entre dois processos: o arquivo apareceu depois do
                // `is_file` e nao abriu com esta senha. Nao sobrescrever.
                Err(CredentialError::AlreadyExists(_)) => {
                    CredentialVault::open(&self.caminho, senha).map_err(classificar)?
                }
                Err(_) => return Err(ErroDesbloqueio::ArquivoIlegivel),
            }
        };

        restringir(&self.caminho);
        self.aberto = Some(vault);
        Ok(())
    }

    /// O cofre esta desbloqueado neste processo?
    pub fn aberto(&self) -> bool {
        self.aberto.is_some()
    }

    /// Valor anterior do alvo aberto, para reverter uma gravacao que falhou.
    fn anterior(&self, alvo: &Alvo) -> Option<String> {
        self.aberto
            .as_ref()
            .and_then(|v| v.get(&alvo.chave()).map(str::to_string))
    }

    /// Reverte a memoria ao valor anterior; usado quando o `save` falha.
    fn restaurar(&mut self, alvo: &Alvo, anterior: Option<String>) {
        if let Some(vault) = self.aberto.as_mut() {
            match anterior {
                Some(valor) => vault.set(alvo.chave(), valor),
                None => {
                    vault.remove(&alvo.chave());
                }
            }
        }
    }
}

impl fmt::Debug for CofreArquivo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Nunca a senha, nunca o conteudo: so onde o cofre mora e se esta aberto.
        f.debug_struct("CofreArquivo")
            .field("caminho", &self.caminho)
            .field("aberto", &self.aberto.is_some())
            .finish()
    }
}

impl Cofre for CofreArquivo {
    fn estado(&self) -> EstadoCofre {
        if self.aberto.is_some() {
            EstadoCofre::Disponivel
        } else {
            EstadoCofre::Bloqueado
        }
    }

    fn ler(&self, alvo: &Alvo) -> Result<Option<Segredo>, ErroCofre> {
        let Some(vault) = self.aberto.as_ref() else {
            return Err(ErroCofre::Indisponivel {
                estado: EstadoCofre::Bloqueado,
            });
        };
        Ok(vault.get(&alvo.chave()).map(Segredo::novo))
    }

    fn gravar(&mut self, alvo: &Alvo, segredo: Segredo) -> Result<(), ErroCofre> {
        if self.aberto.is_none() {
            return Err(ErroCofre::Indisponivel {
                estado: EstadoCofre::Bloqueado,
            });
        }

        let anterior = self.anterior(alvo);
        if let Some(vault) = self.aberto.as_mut() {
            vault.set(alvo.chave(), segredo.expor());
        }

        if self
            .aberto
            .as_ref()
            .map(|v| v.save())
            .is_none_or(|r| r.is_err())
        {
            // Disco recusou: devolve a memoria ao estado que o disco tem.
            self.restaurar(alvo, anterior);
            return Err(ErroCofre::Recusado);
        }

        restringir(&self.caminho);
        Ok(())
    }

    fn apagar(&mut self, alvo: &Alvo) -> Result<(), ErroCofre> {
        if self.aberto.is_none() {
            return Err(ErroCofre::Indisponivel {
                estado: EstadoCofre::Bloqueado,
            });
        }

        let anterior = self.anterior(alvo);
        if let Some(vault) = self.aberto.as_mut()
            && !vault.remove(&alvo.chave())
        {
            return Ok(());
        }

        if self
            .aberto
            .as_ref()
            .map(|v| v.save())
            .is_none_or(|r| r.is_err())
        {
            self.restaurar(alvo, anterior);
            return Err(ErroCofre::Recusado);
        }

        restringir(&self.caminho);
        Ok(())
    }
}

/// Classifica a falha de abertura: senha errada e distinta de arquivo ilegivel.
fn classificar(erro: CredentialError) -> ErroDesbloqueio {
    match erro {
        CredentialError::WrongPassphrase => ErroDesbloqueio::SenhaIncorreta,
        _ => ErroDesbloqueio::ArquivoIlegivel,
    }
}

/// Restringe o diretório do cofre ao dono (`0700`) antes de abrir.
///
/// O arquivo `0600` não protege contra outro usuário local que possa escrever
/// no diretório: ele renomeia o cofre e deixa outro no lugar para colher a
/// senha. Diretório ausente fica como está (a criação do cofre falha em
/// seguida, sem escrever); qualquer bit de grupo/outros — não só o de escrita,
/// porque `r` já deixa listar e copiar o arquivo cifrado para ataque offline —
/// é apertado para `0700` antes de abrir. Se a restrição não pegar, ou o
/// caminho existente não for diretório, recusa: nunca abre com ACL larga em
/// silêncio.
fn restringir_diretorio(caminho: &Path) -> Result<(), ErroDesbloqueio> {
    let Some(dir) = caminho.parent() else {
        return Ok(());
    };

    let meta = match std::fs::metadata(dir) {
        Ok(meta) => meta,
        // Nada em disco: a criação do cofre decide (e falha) sem escrever.
        Err(erro) if erro.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(_) => return Err(ErroDesbloqueio::DiretorioInvalido),
    };

    // Vale em qualquer plataforma: um arquivo comum no lugar do diretório
    // nunca pode ser aceito como pasta do cofre.
    if !meta.is_dir() {
        return Err(ErroDesbloqueio::DiretorioInvalido);
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o077 != 0 {
            let mut permissoes = meta.permissions();
            permissoes.set_mode(0o700);
            std::fs::set_permissions(dir, permissoes)
                .map_err(|_| ErroDesbloqueio::DiretorioInvalido)?;
        }

        let depois = std::fs::metadata(dir).map_err(|_| ErroDesbloqueio::DiretorioInvalido)?;
        if depois.permissions().mode() & 0o077 != 0 {
            return Err(ErroDesbloqueio::DiretorioInvalido);
        }
    }

    Ok(())
}

/// Restringe o arquivo do cofre ao dono (`0600`) no Unix.
///
/// O arquivo cifrado nao e segredo por si, mas permissao larga deixa qualquer
/// processo do host copia-lo para tentar senha offline; 0600 e a regra do
/// contrato de ACL restrita (#2087).
fn restringir(caminho: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = std::fs::metadata(caminho) {
            let mut permissoes = meta.permissions();
            if permissoes.mode() & 0o777 != 0o600 {
                permissoes.set_mode(0o600);
                let _ = std::fs::set_permissions(caminho, permissoes);
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = caminho;
    }
}
