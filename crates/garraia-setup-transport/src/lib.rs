//! Transporte HTTP do download do artefato oficial (#2085, S02).
//!
//! A decisão — quando retomar, quando recomeçar, o que é "completo" — mora em
//! [`garraia_desktop_core::instalacao::download`]. Aqui só existe o que precisa
//! de socket e disco, isolado da casca Tauri para rodar nos gates normais: a
//! casca não é compilada em todos os jobs, e "falha de rede" é justamente o
//! cenário que ninguém testa quando o transporte vive só lá.
//!
//! # Regras que os testes fixam
//!
//! - o parcial sobrevive a falha e a cancelamento; a próxima tentativa retoma;
//! - parcial maior que o total é de outra release: recomeça, nunca continua;
//! - corpo curto **não** é sucesso: sem todos os bytes não há verificação;
//! - checksum errado apaga o parcial (retomar sobre bytes ruins repetiria o
//!   erro) e nunca renomeia para o destino;
//! - sem espaço é recusa antes de abrir o socket, com os dois números;
//! - `http://` só é aceito em loopback: o artefato vem de https, e um redirect
//!   ou manifesto adulterado não pode rebaixar o esquema.

#![deny(clippy::dbg_macro)]

use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use sha2::{Digest, Sha256};

/// Tamanho do bloco de cópia. Pequeno o bastante para o cancelamento aparecer
/// rápido, grande o bastante para não custar uma syscall por byte.
const BLOCO: usize = 64 * 1024;

/// Falhas do transporte. Cada variante é uma mensagem que a interface pode
/// mostrar sem inventar diagnóstico.
#[derive(Debug, thiserror::Error)]
pub enum ErroTransporte {
    #[error("tamanho total do artefato desconhecido")]
    TotalInvalido,
    #[error("url do artefato invalida: {0}")]
    UrlInvalida(String),
    #[error("http sem tls so e aceito em loopback: {0}")]
    EsquemaInseguro(String),
    /// Redirect para esquema sem TLS ou para endereço interno (revisão de
    /// segurança do #2191, regra 14): nada é baixado desse alvo.
    #[error("redirect recusado para {0}")]
    RedirectRecusado(String),
    #[error("falha de rede: {0}")]
    Rede(String),
    #[error("servidor respondeu http {0}")]
    HttpStatus(u16),
    #[error("espaco insuficiente: precisa de {precisa} bytes, ha {livre}")]
    SemEspaco { precisa: u64, livre: u64 },
    #[error("sem permissao para escrever em {0}")]
    Permissao(String),
    #[error("corpo curto: esperado {esperado} bytes, recebido {recebido}")]
    Curto { esperado: u64, recebido: u64 },
    #[error("corpo maior que o total anunciado: {recebido} > {esperado}")]
    Excedeu { esperado: u64, recebido: u64 },
    #[error("checksum nao confere: esperado {esperado}, obtido {obtido}")]
    ChecksumInvalido { esperado: String, obtido: String },
    #[error("download cancelado")]
    Cancelado,
    #[error("resposta 206 fora da faixa pedida: esperava começar em {esperado}, veio {faixa}")]
    FaixaInvalida { esperado: u64, faixa: String },
    #[error("erro de disco: {0}")]
    Io(String),
}

/// Um pedido de download com tudo que o transporte precisa saber.
#[derive(Debug, Clone)]
pub struct Pedido {
    pub url: String,
    /// Arquivo parcial: é ele que sobrevive a falha, cancelamento e reinício.
    pub parcial: PathBuf,
    /// Nome final, só alcançado depois de checksum válido.
    pub destino: PathBuf,
    pub total: u64,
    /// SHA-256 em hexadecimal do artefato. Sem ele o arquivo fica no parcial.
    pub sha256: Option<String>,
    /// Espaço livre medido pela sonda do host. `None` = não medido.
    pub espaco_livre: Option<u64>,
}

impl Pedido {
    pub fn novo(
        url: impl Into<String>,
        parcial: impl Into<PathBuf>,
        destino: impl Into<PathBuf>,
        total: u64,
    ) -> Self {
        Self {
            url: url.into(),
            parcial: parcial.into(),
            destino: destino.into(),
            total,
            sha256: None,
            espaco_livre: None,
        }
    }
}

/// Resultado de um download concluído e verificado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Baixado {
    pub bytes: u64,
    pub retomou: bool,
    pub verificado: bool,
}

/// Baixa (ou retoma) o artefato, verifica o checksum e só então renomeia.
///
/// `cancelado` é consultado entre blocos; quando liga, o parcial fica no disco
/// com o que já chegou e o erro é [`ErroTransporte::Cancelado`].
pub fn baixar(pedido: &Pedido, cancelado: &AtomicBool) -> Result<Baixado, ErroTransporte> {
    baixar_observando(pedido, cancelado, |_, _| {})
}

/// Igual a [`baixar`], mas avisa o progresso a cada bloco escrito.
///
/// A casca usa isto para a barra de progresso: `(baixados, total)`. Avisar só
/// quando o número muda evita redesenhar a tela à toa, e o primeiro aviso vem
/// antes do socket — assim a tela mostra "retomando de N" sem esperar o
/// primeiro byte.
pub fn baixar_observando(
    pedido: &Pedido,
    cancelado: &AtomicBool,
    mut ao_progredir: impl FnMut(u64, u64),
) -> Result<Baixado, ErroTransporte> {
    if pedido.total == 0 {
        return Err(ErroTransporte::TotalInvalido);
    }
    let url =
        reqwest::Url::parse(&pedido.url).map_err(|e| ErroTransporte::UrlInvalida(e.to_string()))?;
    let loopback = eh_loopback(&url);
    if url.scheme() != "https" && !(url.scheme() == "http" && loopback) {
        return Err(ErroTransporte::EsquemaInseguro(pedido.url.clone()));
    }

    // Espaço é recusa antes do socket: baixar para descobrir que não cabe
    // desperdiça a conexão e deixa lixo no disco.
    let ja_temos = std::fs::metadata(&pedido.parcial)
        .map(|m| m.len())
        .unwrap_or(0);
    let faltando = pedido.total.saturating_sub(ja_temos);
    if let Some(livre) = pedido.espaco_livre
        && livre < faltando
    {
        return Err(ErroTransporte::SemEspaco {
            precisa: faltando,
            livre,
        });
    }

    if let Some(pai) = pedido.parcial.parent() {
        std::fs::create_dir_all(pai).map_err(|e| io_de(&pedido.parcial, e))?;
    }

    // Parcial maior que o total é de outra release (ou lixo): recomeça.
    let mut arquivo = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(&pedido.parcial)
        .map_err(|e| io_de(&pedido.parcial, e))?;
    let mut baixado = arquivo
        .metadata()
        .map_err(|e| io_de(&pedido.parcial, e))?
        .len();
    if baixado > pedido.total {
        arquivo.set_len(0).map_err(|e| io_de(&pedido.parcial, e))?;
        baixado = 0;
    }
    let retomou = baixado > 0;

    ao_progredir(baixado, pedido.total);

    if baixado < pedido.total {
        baixado = transferir(pedido, &mut arquivo, baixado, cancelado, &mut ao_progredir)?;
    }

    arquivo.flush().map_err(|e| io_de(&pedido.parcial, e))?;
    arquivo.sync_all().map_err(|e| io_de(&pedido.parcial, e))?;
    drop(arquivo);

    let verificado = match &pedido.sha256 {
        Some(esperado) => {
            let obtido = sha256_hex(&pedido.parcial)?;
            if !obtido.eq_ignore_ascii_case(esperado) {
                // Parcial corrompido não serve para retomar: apagar evita
                // repetir a mesma falha para sempre.
                let _ = std::fs::remove_file(&pedido.parcial);
                return Err(ErroTransporte::ChecksumInvalido {
                    esperado: esperado.clone(),
                    obtido,
                });
            }
            true
        }
        None => false,
    };

    publicar(&pedido.parcial, &pedido.destino)?;
    Ok(Baixado {
        bytes: baixado,
        retomou,
        verificado,
    })
}

/// Move o parcial verificado para o nome final.
///
/// `rename` é atômico no mesmo filesystem, mas devolve `EXDEV` quando o
/// parcial e o destino estão em volumes diferentes — cache em tmpfs com
/// instalação no disco, disco externo, partição separada. O usuário veria
/// "Invalid cross-device link" **depois** de um download inteiro conferido.
///
/// Nesse caso o arquivo é copiado para um temporário no diretório do destino,
/// sincronizado e só então renomeado (atômico, mesmo volume). O parcial só sai
/// depois que o destino existe; erro no meio remove o temporário e deixa o
/// parcial intacto para a próxima tentativa.
fn publicar(parcial: &Path, destino: &Path) -> Result<(), ErroTransporte> {
    match std::fs::rename(parcial, destino) {
        Ok(()) => Ok(()),
        Err(e) if e.raw_os_error() == Some(errno_exdev()) => copiar_e_publicar(parcial, destino),
        Err(e) => Err(io_de(destino, e)),
    }
}

/// `EXDEV` no host: 18 em Linux/macOS, 17 (`ERROR_NOT_SAME_DEVICE`) no Windows.
const fn errno_exdev() -> i32 {
    if cfg!(windows) { 17 } else { 18 }
}

fn copiar_e_publicar(parcial: &Path, destino: &Path) -> Result<(), ErroTransporte> {
    let nome = destino
        .file_name()
        .ok_or_else(|| ErroTransporte::Io(format!("destino sem nome: {}", destino.display())))?;
    let temporario = destino.with_file_name(format!(
        "{}.copia-{}",
        nome.to_string_lossy(),
        std::process::id()
    ));

    let copiar = || -> std::io::Result<()> {
        let mut origem = File::open(parcial)?;
        let mut saida = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporario)?;
        std::io::copy(&mut origem, &mut saida)?;
        saida.sync_all()?;
        drop(saida);
        std::fs::rename(&temporario, destino)
    };
    // Espaço para a cópia é exigido de novo: o destino pode estar em volume
    // cheio mesmo com o download concluído no cache.
    if let Err(e) = copiar() {
        let _ = std::fs::remove_file(&temporario);
        if e.raw_os_error() == Some(28) {
            let tamanho = std::fs::metadata(parcial).map(|m| m.len()).unwrap_or(0);
            return Err(ErroTransporte::SemEspaco {
                precisa: tamanho,
                livre: 0,
            });
        }
        return Err(io_de(destino, e));
    }
    // Destino já publicado: falha ao remover o parcial não invalida o
    // resultado.
    let _ = std::fs::remove_file(parcial);
    Ok(())
}

/// Saltos de redirect aceitos (o GitHub usa um).
const MAX_REDIRECTS: usize = 5;

/// Alvo recusado pela política de redirect, carregado no erro do reqwest.
#[derive(Debug)]
struct RedirectRecusadoPara(String);

impl std::fmt::Display for RedirectRecusadoPara {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "redirect recusado para {}", self.0)
    }
}

impl std::error::Error for RedirectRecusadoPara {}

fn erro_de_redirect(e: &reqwest::Error) -> ErroTransporte {
    let mut fonte = std::error::Error::source(e);
    while let Some(atual) = fonte {
        if let Some(recusa) = atual.downcast_ref::<RedirectRecusadoPara>() {
            return ErroTransporte::RedirectRecusado(recusa.0.clone());
        }
        fonte = atual.source();
    }
    ErroTransporte::RedirectRecusado(
        e.url()
            .map(|u| u.to_string())
            .unwrap_or_else(|| "alvo desconhecido".to_string()),
    )
}

/// Host da URL como IP, quando é um literal (IPv6 vem entre colchetes).
fn ip_do_host(url: &reqwest::Url) -> Option<std::net::IpAddr> {
    let host = url.host_str()?;
    host.trim_start_matches('[')
        .trim_end_matches(']')
        .parse()
        .ok()
}

fn eh_loopback(url: &reqwest::Url) -> bool {
    match ip_do_host(url) {
        Some(ip) => ip.is_loopback(),
        None => url
            .host_str()
            .is_some_and(|d| d.eq_ignore_ascii_case("localhost")),
    }
}

/// Endereço que não é internet pública: loopback, privado, link-local
/// (metadados da nuvem), CGNAT, multicast, não especificado.
fn eh_interno(url: &reqwest::Url) -> bool {
    use std::net::{IpAddr, Ipv4Addr};
    fn v4_interno(ip: Ipv4Addr) -> bool {
        let [a, b, ..] = ip.octets();
        ip.is_loopback()
            || ip.is_private()
            || ip.is_link_local()
            || ip.is_unspecified()
            || ip.is_multicast()
            || ip.is_broadcast()
            || a == 0
            || (a == 100 && (64..128).contains(&b))
    }
    let Some(host) = url.host_str() else {
        return true;
    };
    let Some(ip) = ip_do_host(url) else {
        let d = host.trim_end_matches('.').to_ascii_lowercase();
        return d == "localhost" || d.ends_with(".localhost");
    };
    match ip {
        IpAddr::V4(v4) => v4_interno(v4),
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return v4_interno(v4);
            }
            let primeiro = v6.segments()[0];
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (primeiro & 0xfe00) == 0xfc00
                || (primeiro & 0xffc0) == 0xfe80
        }
    }
}

/// Um salto de redirect a partir de `origem` pode ir para `alvo`?
///
/// Origem pública: só `https` para host que não seja interno. Origem no
/// loopback (teste, servidor local): pode continuar no loopback, nunca sair
/// para outra rede interna nem rebaixar fora dele.
fn redirect_permitido(origem: &reqwest::Url, alvo: &reqwest::Url) -> bool {
    if eh_loopback(origem) && eh_loopback(alvo) {
        return matches!(alvo.scheme(), "http" | "https");
    }
    alvo.scheme() == "https" && !eh_interno(alvo)
}

/// Copia do socket para o parcial, retomando de `baixado`.
fn transferir(
    pedido: &Pedido,
    arquivo: &mut File,
    baixado: u64,
    cancelado: &AtomicBool,
    ao_progredir: &mut dyn FnMut(u64, u64),
) -> Result<u64, ErroTransporte> {
    let origem =
        reqwest::Url::parse(&pedido.url).map_err(|e| ErroTransporte::UrlInvalida(e.to_string()))?;
    let cliente = reqwest::blocking::Client::builder()
        // O gate de esquema da URL inicial vale para cada salto: o GitHub
        // redireciona o asset para o CDN (https público), mas um redirect não
        // pode rebaixar para http nem levar a rede interna/metadados.
        .redirect(reqwest::redirect::Policy::custom(move |tentativa| {
            if tentativa.previous().len() >= MAX_REDIRECTS {
                tentativa.error("redirects demais")
            } else if redirect_permitido(&origem, tentativa.url()) {
                tentativa.follow()
            } else {
                let alvo = tentativa.url().to_string();
                tentativa.error(RedirectRecusadoPara(alvo))
            }
        }))
        .connect_timeout(std::time::Duration::from_secs(15))
        .timeout(std::time::Duration::from_secs(600))
        .build()
        .map_err(|e| ErroTransporte::Rede(e.to_string()))?;

    let mut req = cliente.get(&pedido.url);
    if baixado > 0 {
        req = req.header("Range", format!("bytes={baixado}-"));
    }
    // Conexão derrubada antes do status não escreve byte nenhum: repetir é
    // seguro e cobre recusa transitória do runner/proxy. Depois do status,
    // quem retoma é a próxima tentativa do chamador, com o parcial no disco.
    const TENTATIVAS_DE_CONEXAO: u32 = 3;
    let mut ultimo_erro = None;
    let mut resposta = None;
    for tentativa in 0..TENTATIVAS_DE_CONEXAO {
        match req
            .try_clone()
            .unwrap_or_else(|| cliente.get(&pedido.url))
            .send()
        {
            Ok(r) => {
                resposta = Some(r);
                break;
            }
            Err(e) if e.is_redirect() => return Err(erro_de_redirect(&e)),
            Err(e) if e.is_connect() || e.is_request() => {
                ultimo_erro = Some(e.to_string());
                if tentativa + 1 < TENTATIVAS_DE_CONEXAO {
                    std::thread::sleep(std::time::Duration::from_millis(150));
                }
            }
            Err(e) => return Err(ErroTransporte::Rede(e.to_string())),
        }
    }
    let mut resposta =
        resposta.ok_or_else(|| ErroTransporte::Rede(ultimo_erro.unwrap_or_default()))?;
    let status = resposta.status().as_u16();

    // 206 continua de onde parou; 200 só é aceitável quando nada foi baixado
    // (servidor sem Range) — nesse caso recomeça do zero em vez de duplicar.
    let mut escrito = match status {
        206 => {
            // 206 só é retomada quando a faixa começa exatamente no byte que o
            // parcial já tem. Servidor/proxy que ignora o Range devolve o
            // começo do arquivo; escrever isso no offset pedido duplicaria
            // bytes, e sem checksum o resultado iria para o destino como se
            // fosse sucesso.
            let faixa = resposta
                .headers()
                .get(reqwest::header::CONTENT_RANGE)
                .and_then(|v| v.to_str().ok())
                .map(str::to_string)
                .unwrap_or_default();
            match inicio_da_faixa(&faixa) {
                Some(inicio) if inicio == baixado => baixado,
                _ => {
                    arquivo.flush().map_err(|e| io_de(&pedido.parcial, e))?;
                    return Err(ErroTransporte::FaixaInvalida {
                        esperado: baixado,
                        faixa,
                    });
                }
            }
        }
        200 => {
            arquivo.set_len(0).map_err(|e| io_de(&pedido.parcial, e))?;
            0
        }
        outro => return Err(ErroTransporte::HttpStatus(outro)),
    };
    arquivo
        .seek(SeekFrom::Start(escrito))
        .map_err(|e| io_de(&pedido.parcial, e))?;

    let mut bloco = vec![0u8; BLOCO];
    loop {
        if cancelado.load(Ordering::Relaxed) {
            arquivo.flush().map_err(|e| io_de(&pedido.parcial, e))?;
            return Err(ErroTransporte::Cancelado);
        }
        let lido = match resposta.read(&mut bloco) {
            Ok(n) => n,
            // Corpo interrompido: o que já chegou fica no parcial e a próxima
            // tentativa retoma. "Rede caiu no meio" é exatamente o caso do
            // usuário sem sinal, não um erro opaco de biblioteca.
            Err(e) => {
                if escrito < pedido.total {
                    arquivo.flush().map_err(|e| io_de(&pedido.parcial, e))?;
                    return Err(ErroTransporte::Curto {
                        esperado: pedido.total,
                        recebido: escrito,
                    });
                }
                return Err(ErroTransporte::Rede(e.to_string()));
            }
        };
        if lido == 0 {
            break;
        }
        arquivo
            .write_all(&bloco[..lido])
            .map_err(|e| io_de(&pedido.parcial, e))?;
        escrito += lido as u64;
        ao_progredir(escrito.min(pedido.total), pedido.total);
        if escrito > pedido.total {
            return Err(ErroTransporte::Excedeu {
                esperado: pedido.total,
                recebido: escrito,
            });
        }
    }

    if escrito < pedido.total {
        return Err(ErroTransporte::Curto {
            esperado: pedido.total,
            recebido: escrito,
        });
    }
    Ok(escrito)
}

/// Início da faixa em `Content-Range: bytes 400-999/1000`.
///
/// `None` cobre cabeçalho ausente ou malformado: uma resposta 206 sem faixa
/// legível não prova de onde o corpo começa.
fn inicio_da_faixa(valor: &str) -> Option<u64> {
    let resto = valor.trim().strip_prefix("bytes ")?;
    let (faixa, _total) = resto.split_once('/')?;
    let (inicio, _fim) = faixa.split_once('-')?;
    inicio.trim().parse().ok()
}

fn sha256_hex(caminho: &Path) -> Result<String, ErroTransporte> {
    let mut arquivo = File::open(caminho).map_err(|e| io_de(caminho, e))?;
    let mut hasher = Sha256::new();
    let mut bloco = vec![0u8; BLOCO];
    loop {
        let lido = arquivo.read(&mut bloco).map_err(|e| io_de(caminho, e))?;
        if lido == 0 {
            break;
        }
        hasher.update(&bloco[..lido]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

/// Erro de disco com a distinção que importa ao usuário: cheio e sem permissão
/// pedem ações diferentes, e "erro de io" não pede nenhuma.
fn io_de(caminho: &Path, erro: std::io::Error) -> ErroTransporte {
    match erro.raw_os_error() {
        // ENOSPC / EACCES: iguais em Linux e macOS.
        Some(28) => ErroTransporte::SemEspaco {
            precisa: 0,
            livre: 0,
        },
        Some(13) => ErroTransporte::Permissao(caminho.display().to_string()),
        _ => ErroTransporte::Io(erro.to_string()),
    }
}

#[cfg(test)]
mod tests;
