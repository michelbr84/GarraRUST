//! Servidor de retorno do login por navegador (#2090, S07).
//!
//! O navegador do sistema abre a página de autorização do Garra Cloud e volta
//! para `http://127.0.0.1:<porta>/callback?code=...&state=...`. Este módulo é
//! a outra ponta: uma porta efêmera em loopback que recebe **um** retorno
//! válido e entrega a query crua ao contrato ([`super::nuvem::Conexao`]), que
//! decide se vale. Decisão não mora aqui — só o transporte.
//!
//! # O que os testes fixam
//!
//! * escuta apenas em `127.0.0.1`, em porta efêmera: nada exposto na rede;
//! * só `GET /callback` consome a espera. `favicon.ico`, caminho parecido
//!   (`/callbackx`), método diferente e cabeçalho gigante são respondidos e
//!   ignorados — o navegador pede o ícone antes do retorno e isso não pode
//!   matar o fluxo;
//! * a resposta é HTML fixo: nada da URL é ecoado, então um `code` que ficou
//!   na barra de endereço não reaparece na página;
//! * sem retorno dentro do prazo, a espera termina com erro em vez de travar.

use std::io::{ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};

/// Prazo padrão de espera: o mesmo da autorização de uso único (#2090).
pub const PRAZO_PADRAO: Duration = Duration::from_secs(600);

/// Caminho que o serviço usa para devolver o usuário ao aplicativo.
pub const CAMINHO: &str = "/callback";

/// Teto do cabeçalho aceito. O retorno real tem algumas centenas de bytes;
/// 16 KiB cobre navegador verboso sem deixar um cliente local consumir
/// memória sem limite.
const TETO_CABECALHO: usize = 16 * 1024;

/// Tempo máximo de leitura de um pedido já aceito.
const PRAZO_LEITURA: Duration = Duration::from_secs(2);

/// Intervalo entre tentativas de `accept` em porta não bloqueante.
const ESPERA_ACCEPT: Duration = Duration::from_millis(5);

/// Página devolvida ao navegador. Constante: sem interpolação, sem eco.
const PAGINA: &str = "<!doctype html><html lang=\"pt-BR\"><meta charset=\"utf-8\">\
<title>Garra</title><body style=\"font-family:system-ui;padding:2rem\">\
<h1>Pode voltar ao Garra</h1><p>O login foi recebido. Feche esta aba.</p>";

/// Falhas ao esperar o retorno.
#[derive(Debug, thiserror::Error)]
pub enum ErroCallback {
    /// A porta local não pôde ser aberta.
    #[error("nao foi possivel abrir a porta local de retorno: {0}")]
    Abrir(#[source] std::io::Error),
    /// O navegador não voltou dentro do prazo.
    #[error("o navegador nao voltou para o aplicativo a tempo")]
    SemRetorno,
}

/// Porta efêmera em loopback que aguarda o retorno do navegador.
pub struct ServidorCallback {
    listener: TcpListener,
}

impl ServidorCallback {
    /// Abre a porta efêmera em `127.0.0.1`. Só loopback, sempre.
    pub fn abrir() -> Result<Self, ErroCallback> {
        let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(ErroCallback::Abrir)?;
        listener
            .set_nonblocking(true)
            .map_err(ErroCallback::Abrir)?;
        Ok(Self { listener })
    }

    /// Porta atribuída pelo sistema operacional.
    pub fn porta(&self) -> u16 {
        self.listener
            .local_addr()
            .map(|a| a.port())
            // `local_addr` só falha se o socket foi fechado; a porta 0 aqui
            // aparece como falha de configuração, nunca como sucesso mudo.
            .unwrap_or(0)
    }

    /// URL que o serviço usa como destino do retorno.
    pub fn url_retorno(&self) -> String {
        format!("http://127.0.0.1:{}{}", self.porta(), CAMINHO)
    }

    /// Espera o retorno com o prazo padrão.
    pub fn aguardar(&self) -> Result<String, ErroCallback> {
        self.aguardar_ate(PRAZO_PADRAO)
    }

    /// Espera o retorno até o prazo. Devolve a query crua (sem `?`), que o
    /// contrato valida; pedidos que não são o retorno são respondidos e
    /// ignorados.
    pub fn aguardar_ate(&self, prazo: Duration) -> Result<String, ErroCallback> {
        let limite = Instant::now() + prazo;
        loop {
            match self.listener.accept() {
                Ok((fluxo, _)) => {
                    if let Some(consulta) = atender(fluxo) {
                        return Ok(consulta);
                    }
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => {
                    if Instant::now() >= limite {
                        return Err(ErroCallback::SemRetorno);
                    }
                    std::thread::sleep(ESPERA_ACCEPT);
                }
                Err(_) => {
                    // Erro transitório de accept: segue até o prazo.
                    if Instant::now() >= limite {
                        return Err(ErroCallback::SemRetorno);
                    }
                    std::thread::sleep(ESPERA_ACCEPT);
                }
            }
            if Instant::now() >= limite {
                return Err(ErroCallback::SemRetorno);
            }
        }
    }
}

/// Atende uma conexão. Devolve a query só quando ela é o retorno válido;
/// qualquer outro pedido é respondido e descartado.
fn atender(mut fluxo: TcpStream) -> Option<String> {
    let _ = fluxo.set_nonblocking(false);
    let _ = fluxo.set_read_timeout(Some(PRAZO_LEITURA));
    let _ = fluxo.set_write_timeout(Some(PRAZO_LEITURA));

    let mut bruto = Vec::with_capacity(1024);
    let mut bloco = [0u8; 1024];
    loop {
        match fluxo.read(&mut bloco) {
            Ok(0) => break,
            Ok(n) => {
                bruto.extend_from_slice(&bloco[..n]);
                if bruto.windows(4).any(|w| w == b"\r\n\r\n") {
                    break;
                }
                if bruto.len() > TETO_CABECALHO {
                    // Consome o resto antes de responder: fechar com o cliente
                    // ainda escrevendo faz o SO devolver RST e a resposta (o
                    // 431) se perde. O consumo é limitado para um cliente
                    // local não segurar esta thread indefinidamente.
                    consumir_resto(&mut fluxo, bruto.len());
                    responder(&mut fluxo, "431 Request Header Fields Too Large", "aumente");
                    return None;
                }
            }
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => break,
            Err(_) => return None,
        }
    }

    if bruto.len() > TETO_CABECALHO {
        responder(&mut fluxo, "431 Request Header Fields Too Large", "aumente");
        return None;
    }

    let Some(linha) = primeira_linha(&bruto) else {
        responder(&mut fluxo, "400 Bad Request", "sem");
        return None;
    };
    let mut partes = linha.split_whitespace();
    let metodo = partes.next().unwrap_or("");
    let alvo = partes.next().unwrap_or("");

    let (caminho, consulta) = match alvo.split_once('?') {
        Some((c, q)) => (c, q),
        None => (alvo, ""),
    };

    if caminho != CAMINHO {
        responder(&mut fluxo, "404 Not Found", "sem");
        return None;
    }
    if metodo != "GET" {
        responder(&mut fluxo, "405 Method Not Allowed", "sem");
        return None;
    }

    responder(&mut fluxo, "200 OK", "pagina");
    Some(consulta.to_string())
}

fn primeira_linha(bruto: &[u8]) -> Option<&str> {
    let fim = bruto.windows(2).position(|w| w == b"\r\n")?;
    std::str::from_utf8(&bruto[..fim]).ok()
}

/// Lê o que o cliente ainda está enviando, sem guardar, até o fim do
/// cabeçalho, EOF ou um teto absoluto. Sem isso, fechar o socket enquanto o
/// cliente escreve provoca RST e ele nunca vê a resposta de recusa.
fn consumir_resto(fluxo: &mut TcpStream, ja_lidos: usize) {
    const TETO_DRENO: usize = 1024 * 1024;
    let mut total = ja_lidos;
    let mut bloco = [0u8; 4096];
    while total < TETO_DRENO {
        match fluxo.read(&mut bloco) {
            Ok(0) => return,
            Ok(n) => {
                total += n;
                if bloco[..n].windows(4).any(|w| w == b"\r\n\r\n") {
                    return;
                }
            }
            Err(_) => return,
        }
    }
}

/// Resposta mínima. `pagina` devolve o HTML fixo; qualquer outro valor
/// devolve um corpo curto, também sem eco do pedido.
fn responder(fluxo: &mut TcpStream, status: &str, corpo: &str) {
    let (tipo, texto) = if corpo == "pagina" {
        ("text/html; charset=utf-8", PAGINA)
    } else {
        ("text/plain; charset=utf-8", "ok")
    };
    let resposta = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {tipo}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{texto}",
        texto.len()
    );
    let _ = fluxo.write_all(resposta.as_bytes());
    let _ = fluxo.flush();
}
