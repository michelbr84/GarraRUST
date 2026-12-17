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
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use garraia_common::ssrf;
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
    /// Host cujo DNS devolve endereço que nunca é alvo legítimo — metadados da
    /// nuvem, loopback, LAN, link-local (achado 3 da auditoria do #2191).
    #[error("alvo interno recusado: {0}")]
    AlvoInterno(String),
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
    ao_progredir: impl FnMut(u64, u64),
) -> Result<Baixado, ErroTransporte> {
    baixar_resolvendo(pedido, cancelado, &ssrf::resolve_addrs, ao_progredir)
}

/// Resolvedor de nomes: endereços para `host:porta`, ou a recusa do DNS.
///
/// É um parâmetro (e não uma chamada fixa) para o teste poder provar duas
/// coisas sem tocar em DNS real: que o nome é resolvido **uma vez** e que o
/// socket vai para o endereço conferido — não para outro que o resolvedor
/// devolveria numa segunda consulta.
type Resolvedor = dyn Fn(&str, u16) -> Result<Vec<SocketAddr>, ssrf::SsrfRejection>;

fn baixar_resolvendo(
    pedido: &Pedido,
    cancelado: &AtomicBool,
    resolver: &Resolvedor,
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
        baixado = transferir(
            pedido,
            &mut arquivo,
            baixado,
            cancelado,
            resolver,
            &mut ao_progredir,
        )?;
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

/// Alvo de uma requisição: a URL, o host e os endereços já conferidos.
///
/// Segurar esta estrutura é a prova de que a conexão só pode ir para um
/// endereço que passou pelo gate — o cliente é construído com
/// `resolve_to_addrs`, então o reqwest não consulta o DNS de novo no connect.
#[derive(Debug)]
struct Alvo {
    url: reqwest::Url,
    host: String,
    addrs: Vec<SocketAddr>,
    /// Origem no loopback (teste, servidor local): só ali `http` é aceito.
    local: bool,
}

/// Confere esquema, resolve o nome **uma vez** e recusa o conjunto inteiro se
/// algum endereço não puder ser alvo.
///
/// Antes (achado 3 da auditoria do #2191) o gate inspecionava o texto da URL:
/// `https://interno.exemplo` com DNS para `169.254.169.254` passava, e a
/// conexão resolvia de novo — janela de rebinding entre a conferência e o
/// socket. Agora o que é conferido é exatamente o endereço que será conectado.
fn vetar_com(url: reqwest::Url, resolver: &Resolvedor) -> Result<Alvo, ErroTransporte> {
    if !matches!(url.scheme(), "http" | "https") {
        return Err(ErroTransporte::EsquemaInseguro(url.to_string()));
    }
    let host = url
        .host_str()
        .ok_or_else(|| ErroTransporte::UrlInvalida(format!("url sem host: {url}")))?
        .to_string();
    let local = eh_loopback(&url);
    // `http` custa o TLS; só é aceito onde a origem é o próprio loopback.
    if url.scheme() == "http" && !local {
        return Err(ErroTransporte::EsquemaInseguro(url.to_string()));
    }

    let porta = url
        .port_or_known_default()
        .unwrap_or(if url.scheme() == "http" { 80 } else { 443 });
    let addrs = resolver(&host, porta).map_err(|e| ErroTransporte::Rede(e.to_string()))?;
    if addrs.is_empty() {
        return Err(ErroTransporte::Rede(format!(
            "host '{host}' nao resolveu nenhum endereco"
        )));
    }

    if local {
        // Origem no loopback continua no loopback: nada de LAN, CGNAT ou
        // metadados, mesmo que o nome resolva para lá.
        for addr in &addrs {
            if !addr.ip().is_loopback() {
                return Err(ErroTransporte::AlvoInterno(addr.to_string()));
            }
        }
    } else {
        // Público: `validate_addrs` é tudo-ou-nada — quem escolhe qual
        // endereço o connect usa não é nosso.
        ssrf::validate_addrs(&addrs, &host)
            .map_err(|e| ErroTransporte::AlvoInterno(e.to_string()))?;
    }

    Ok(Alvo {
        url,
        host,
        addrs,
        local,
    })
}

/// Cliente preso aos endereços conferidos, sem seguir redirect sozinho.
///
/// `redirect::none()` é deliberado: cada salto passa por [`vetar_com`] e ganha
/// seu próprio cliente preso — com o `Policy::custom` anterior o reqwest
/// resolvia o host de cada salto por conta própria, fora da conferência.
fn cliente_para(alvo: &Alvo) -> Result<reqwest::blocking::Client, ErroTransporte> {
    reqwest::blocking::Client::builder()
        .resolve_to_addrs(&alvo.host, &alvo.addrs)
        .redirect(reqwest::redirect::Policy::none())
        .https_only(!alvo.local)
        .connect_timeout(std::time::Duration::from_secs(15))
        .timeout(std::time::Duration::from_secs(600))
        .build()
        .map_err(|e| ErroTransporte::Rede(e.to_string()))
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
        // `localhost` e `*.localhost` são nomes reservados (RFC 6761): o
        // resolvedor do sistema os aponta para o loopback, e o teste de
        // fixação de DNS usa um deles para provar que a conexão vai ao
        // endereço conferido e não ao que o DNS devolveria.
        None => url.host_str().is_some_and(|d| {
            let d = d.trim_end_matches('.').to_ascii_lowercase();
            d == "localhost" || d.ends_with(".localhost")
        }),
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
    resolver: &Resolvedor,
    ao_progredir: &mut dyn FnMut(u64, u64),
) -> Result<u64, ErroTransporte> {
    let origem =
        reqwest::Url::parse(&pedido.url).map_err(|e| ErroTransporte::UrlInvalida(e.to_string()))?;
    let mut atual = vetar_com(origem.clone(), resolver)?;

    // Redirect é seguido à mão: cada salto é resolvido e conferido por
    // `vetar_com`, e o cliente seguinte nasce preso aos endereços daquele
    // salto. Deixar o reqwest seguir sozinho significava que o host do salto
    // era resolvido por ele, fora de qualquer conferência de endereço.
    let mut salto = 0usize;
    let mut resposta = loop {
        let cliente = cliente_para(&atual)?;
        let mut req = cliente.get(atual.url.clone());
        if baixado > 0 {
            req = req.header("Range", format!("bytes={baixado}-"));
        }
        // Conexão derrubada antes do status não escreve byte nenhum: repetir é
        // seguro e cobre recusa transitória do runner/proxy. Depois do status,
        // quem retoma é a próxima tentativa do chamador, com o parcial no disco.
        const TENTATIVAS_DE_CONEXAO: u32 = 3;
        let mut ultimo_erro = None;
        let mut recebida = None;
        for tentativa in 0..TENTATIVAS_DE_CONEXAO {
            match req
                .try_clone()
                .unwrap_or_else(|| cliente.get(atual.url.clone()))
                .send()
            {
                Ok(r) => {
                    recebida = Some(r);
                    break;
                }
                Err(e) if e.is_connect() || e.is_request() => {
                    ultimo_erro = Some(e.to_string());
                    if tentativa + 1 < TENTATIVAS_DE_CONEXAO {
                        std::thread::sleep(std::time::Duration::from_millis(150));
                    }
                }
                Err(e) => return Err(ErroTransporte::Rede(e.to_string())),
            }
        }
        let resposta =
            recebida.ok_or_else(|| ErroTransporte::Rede(ultimo_erro.unwrap_or_default()))?;

        let status = resposta.status().as_u16();
        if !(300..400).contains(&status) {
            break resposta;
        }

        let local = resposta
            .headers()
            .get(reqwest::header::LOCATION)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string)
            .ok_or_else(|| {
                ErroTransporte::RedirectRecusado(format!("http {status} sem Location"))
            })?;
        let proximo = atual
            .url
            .join(&local)
            .map_err(|e| ErroTransporte::RedirectRecusado(format!("{local}: {e}")))?;
        salto += 1;
        if salto > MAX_REDIRECTS {
            return Err(ErroTransporte::RedirectRecusado(proximo.to_string()));
        }
        // Nome/esquema primeiro (barato, e mantém a mensagem do alvo recusado);
        // depois o endereço que o nome resolve.
        if !redirect_permitido(&origem, &proximo) {
            return Err(ErroTransporte::RedirectRecusado(proximo.to_string()));
        }
        atual = vetar_com(proximo.clone(), resolver)
            .map_err(|_| ErroTransporte::RedirectRecusado(proximo.to_string()))?;
    };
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
