//! Testes do fluxo completo do login Cloud: porta local, URL com retorno,
//! espera do navegador e avanço do contrato — com sockets reais.

use std::io::Write;
use std::net::TcpStream;
use std::time::Duration;

use super::nuvem::Estado;
use super::nuvem_fluxo::{ErroFluxo, preparar};

const BASE: &str = "https://cloud.garraia.test";
const STATE: &str = "estado-de-teste-123";
const VERIFIER: &str = "verifier-de-teste-abcdefghijklmnopqrstuvwxyz0123456789";

/// O navegador voltando: um GET no caminho de retorno com a query esperada.
fn navegador_volta(porta: u16, query: &str) {
    let mut fluxo = TcpStream::connect(("127.0.0.1", porta)).expect("conectar na porta do retorno");
    let pedido = format!("GET /callback?{query} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
    fluxo.write_all(pedido.as_bytes()).expect("enviar pedido");
}

#[test]
fn preparar_abre_porta_e_declara_o_retorno_loopback_na_url() {
    let fluxo = preparar(BASE, STATE, VERIFIER, 1_000).expect("fluxo preparado");
    let url = fluxo.url();
    let porta = fluxo.porta();

    assert!(porta > 0, "porta efêmera precisa ser atribuída");
    assert!(url.contains("state=estado-de-teste-123"), "url: {url}");
    assert!(
        url.contains(&format!(
            "redirect_uri=http%3A%2F%2F127.0.0.1%3A{porta}%2Fcallback"
        )),
        "url sem retorno loopback: {url}"
    );
    assert!(url.contains("code_challenge_method=S256"), "url: {url}");
}

#[test]
fn navegador_voltando_conclui_o_retorno_e_avanca_para_aguardando_conta() {
    let fluxo = preparar(BASE, STATE, VERIFIER, 1_000).expect("fluxo preparado");
    let porta = fluxo.porta();
    let espera =
        std::thread::spawn(move || navegador_volta(porta, &format!("code=abc123&state={STATE}")));

    let conexao = fluxo.aguardar_e_concluir(1_001).expect("retorno aceito");
    espera.join().expect("thread do navegador");

    assert_eq!(conexao.estado(), Estado::AguardandoConta);
}

#[test]
fn state_divergente_nao_avanca_e_devolve_o_erro_do_contrato() {
    let fluxo = preparar(BASE, STATE, VERIFIER, 1_000).expect("fluxo preparado");
    let porta = fluxo.porta();
    let espera = std::thread::spawn(move || navegador_volta(porta, "code=abc123&state=outro"));

    let erro = fluxo
        .aguardar_e_concluir(1_001)
        .expect_err("state divergente é recusado");
    espera.join().expect("thread do navegador");

    assert!(matches!(erro, ErroFluxo::Contrato(_)), "erro: {erro:?}");
}

#[test]
fn verifier_invalido_e_recusado_antes_de_abrir_a_porta() {
    let erro = preparar(BASE, STATE, "curto", 1_000).expect_err("verifier curto é recusado");
    assert!(matches!(erro, ErroFluxo::Verifier(_)), "erro: {erro:?}");
}

#[test]
fn sem_navegador_o_prazo_encerra_com_sem_retorno() {
    let fluxo = preparar(BASE, STATE, VERIFIER, 1_000).expect("fluxo preparado");
    let erro = fluxo
        .aguardar_com_prazo(Duration::from_millis(80))
        .expect_err("ninguém voltou");
    assert!(matches!(erro, ErroFluxo::SemRetorno(_)), "erro: {erro:?}");
}

#[test]
fn retorno_fora_de_loopback_nao_entra_na_url() {
    let fluxo = preparar(BASE, STATE, VERIFIER, 1_000).expect("fluxo preparado");
    assert!(
        fluxo
            .url_com_retorno("http://exemplo.test/callback")
            .is_none()
    );
    assert!(
        fluxo
            .url_com_retorno("https://127.0.0.1:8443/callback")
            .is_none()
    );
    assert!(
        fluxo
            .url_com_retorno("http://127.0.0.1:8443/callback")
            .is_some()
    );
}

#[test]
fn verifier_e_devolvido_intacto_e_fica_fora_do_debug() {
    let fluxo = preparar(BASE, STATE, VERIFIER, 1_000).expect("fluxo preparado");

    assert_eq!(fluxo.verifier(), VERIFIER);
    let debug = format!("{fluxo:?}");
    assert!(!debug.contains(VERIFIER), "debug vazou o verifier: {debug}");
    assert!(!debug.contains(STATE), "debug vazou o state: {debug}");
}

/// O `verifier` do PKCE é segredo até a troca do código: o campo do `Fluxo`
/// precisa ser `Zeroizing`, para a memória ser zerada ao soltar o pedido
/// (#2267). Campo privado, então a prova é sobre o fonte.
#[test]
fn verifier_e_guardado_em_memoria_zerada_ao_soltar() {
    let fonte = include_str!("nuvem_fluxo.rs");
    let inicio = fonte
        .find("pub struct Fluxo {")
        .expect("struct Fluxo declarada");
    let fim = inicio + fonte[inicio..].find("\n}").expect("fim da struct Fluxo");
    let campo = fonte[inicio..fim]
        .lines()
        .map(str::trim)
        .find(|linha| linha.starts_with("verifier:"))
        .expect("campo `verifier` declarado no Fluxo");

    assert_eq!(campo, "verifier: Zeroizing<String>,");
}
