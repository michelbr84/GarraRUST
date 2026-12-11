//! Servidor de retorno do login por navegador (#2090, S07).
//!
//! O navegador do sistema abre a página de autorização e volta para
//! `http://127.0.0.1:<porta>/callback?code=...&state=...`. Este módulo é a
//! outra ponta: uma única porta efêmera em loopback, que recebe **um** retorno
//! válido e devolve a query crua para o contrato ([`super::nuvem::Conexao`])
//! decidir. A decisão não mora aqui — só o transporte.
//!
//! Regras que os testes fixam, porque errá-las é silencioso:
//!
//! * escuta apenas em `127.0.0.1` e em porta efêmera: nada exposto na rede;
//! * só `GET /callback` consome a espera; `favicon.ico`, caminho parecido
//!   (`/callbackx`), método diferente e cabeçalho gigante são respondidos e
//!   **ignorados**, senão o navegador que pede o ícone primeiro mataria o
//!   fluxo antes do retorno real;
//! * a resposta é HTML fixo: nada do que veio na URL é ecoado, então um
//!   `code` vazado na barra de endereço não reaparece na página;
//! * sem retorno dentro do prazo, a espera termina com erro — o fluxo não
//!   fica preso para sempre.

use std::io::{Read, Write};
use std::net::{Shutdown, TcpStream};
use std::time::{Duration, Instant};

use super::callback::{ErroCallback, ServidorCallback};

const PRAZO_TESTE: Duration = Duration::from_secs(5);

fn pedir(porta: u16, bruto: &str) -> String {
    let mut s = TcpStream::connect(("127.0.0.1", porta)).expect("conectar");
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    s.write_all(bruto.as_bytes()).expect("enviar");
    let _ = s.shutdown(Shutdown::Write);
    let mut resposta = String::new();
    s.read_to_string(&mut resposta).expect("ler resposta");
    resposta
}

#[test]
fn abre_porta_efemera_em_loopback_com_caminho_de_retorno() {
    let servidor = ServidorCallback::abrir().expect("abrir");
    assert!(servidor.porta() > 0, "porta efemera");
    assert_eq!(
        servidor.url_retorno(),
        format!("http://127.0.0.1:{}/callback", servidor.porta())
    );
}

#[test]
fn retorno_valido_entrega_a_query_crua_e_responde_200() {
    let servidor = ServidorCallback::abrir().expect("abrir");
    let porta = servidor.porta();
    let espera = std::thread::spawn(move || servidor.aguardar_ate(PRAZO_TESTE));

    let resposta = pedir(
        porta,
        "GET /callback?code=abc&state=s1 HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
    );
    let consulta = espera.join().expect("thread").expect("retorno");

    assert_eq!(consulta, "code=abc&state=s1");
    assert!(
        resposta.starts_with("HTTP/1.1 200"),
        "resposta 200, veio: {resposta:?}"
    );
    assert!(
        !resposta.contains("abc"),
        "a pagina nao ecoa o codigo: {resposta:?}"
    );
}

#[test]
fn pedido_de_icone_nao_consome_a_espera() {
    let servidor = ServidorCallback::abrir().expect("abrir");
    let porta = servidor.porta();
    let espera = std::thread::spawn(move || servidor.aguardar_ate(PRAZO_TESTE));

    let icone = pedir(
        porta,
        "GET /favicon.ico HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
    );
    assert!(
        icone.starts_with("HTTP/1.1 404"),
        "icone responde 404, veio: {icone:?}"
    );
    let parecido = pedir(porta, "GET /callbackx?code=abc HTTP/1.1\r\n\r\n");
    assert!(
        parecido.starts_with("HTTP/1.1 404"),
        "caminho parecido nao e o retorno: {parecido:?}"
    );

    let resposta = pedir(
        porta,
        "GET /callback?code=ok&state=s1 HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
    );
    let consulta = espera.join().expect("thread").expect("retorno");
    assert_eq!(consulta, "code=ok&state=s1");
    assert!(resposta.starts_with("HTTP/1.1 200"));
}

#[test]
fn metodo_diferente_de_get_e_recusado_sem_consumir() {
    let servidor = ServidorCallback::abrir().expect("abrir");
    let porta = servidor.porta();
    let espera = std::thread::spawn(move || servidor.aguardar_ate(PRAZO_TESTE));

    let post = pedir(porta, "POST /callback?code=abc HTTP/1.1\r\n\r\n");
    assert!(
        post.starts_with("HTTP/1.1 405"),
        "POST responde 405, veio: {post:?}"
    );

    pedir(
        porta,
        "GET /callback?code=ok&state=s1 HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
    );
    assert_eq!(
        espera.join().expect("thread").expect("retorno"),
        "code=ok&state=s1"
    );
}

#[test]
fn cabecalho_gigante_nao_trava_nem_consome_a_espera() {
    let servidor = ServidorCallback::abrir().expect("abrir");
    let porta = servidor.porta();
    let espera = std::thread::spawn(move || servidor.aguardar_ate(PRAZO_TESTE));

    let mut gigante = String::from("GET /callback?code=abc HTTP/1.1\r\nX-Preencher: ");
    gigante.push_str(&"a".repeat(32 * 1024));
    let recusa = pedir(porta, &gigante);
    assert!(
        recusa.starts_with("HTTP/1.1 431"),
        "cabeçalho grande responde 431, veio: {:?}",
        &recusa[..recusa.len().min(40)]
    );

    pedir(
        porta,
        "GET /callback?code=ok&state=s1 HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
    );
    assert_eq!(
        espera.join().expect("thread").expect("retorno"),
        "code=ok&state=s1"
    );
}

#[test]
fn sem_retorno_dentro_do_prazo_a_espera_termina() {
    let servidor = ServidorCallback::abrir().expect("abrir");
    let inicio = Instant::now();
    let erro = servidor
        .aguardar_ate(Duration::from_millis(80))
        .expect_err("prazo curto sem retorno");
    assert!(matches!(erro, ErroCallback::SemRetorno), "veio: {erro:?}");
    assert!(
        inicio.elapsed() < Duration::from_secs(2),
        "prazo curto termina rápido, levou {:?}",
        inicio.elapsed()
    );
}
