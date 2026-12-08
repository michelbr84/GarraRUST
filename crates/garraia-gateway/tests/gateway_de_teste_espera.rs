//! A espera do `gateway_de_teste` falha com a causa, e so da o servidor por
//! pronto quando e o `/health` do gateway que responde.
//!
//! Regressao da `main` vermelha em `6af2886a`: a espera antiga saia calada no
//! teto e descartava o erro do boot, e o teste morria em `ConnectionRefused`
//! sem dizer por que o servidor nao subiu.

use std::time::Duration;

use axum::Router;
use axum::routing::get;

mod config_dir_descartavel;
mod gateway_de_teste;

/// Uma porta livre, ja com o listener, para nao haver janela entre escolher
/// e ocupar.
async fn listener_local() -> (tokio::net::TcpListener, u16) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind em porta livre");
    let porta = listener.local_addr().expect("local_addr").port();
    (listener, porta)
}

/// Uma porta em que ninguem escuta.
async fn porta_sem_servidor() -> u16 {
    listener_local().await.1
}

fn task_que_nao_termina() -> tokio::task::JoinHandle<Result<(), String>> {
    tokio::spawn(std::future::pending())
}

#[tokio::test]
#[should_panic(expected = "nao subiu na porta")]
async fn boot_que_falha_derruba_o_teste_com_o_erro_do_boot() {
    let porta = porta_sem_servidor().await;
    let servidor = tokio::spawn(async { Err::<(), _>("TLS pela metade".to_string()) });
    gateway_de_teste::esperar_health(porta, servidor, Duration::from_secs(30)).await;
}

#[tokio::test]
#[should_panic(expected = "TLS pela metade")]
async fn a_mensagem_carrega_a_causa_do_boot() {
    let porta = porta_sem_servidor().await;
    let servidor = tokio::spawn(async { Err::<(), _>("TLS pela metade".to_string()) });
    gateway_de_teste::esperar_health(porta, servidor, Duration::from_secs(30)).await;
}

#[tokio::test]
#[should_panic(expected = "encerrou sem erro antes de responder")]
async fn servidor_que_encerra_cedo_nao_e_dado_por_pronto() {
    let porta = porta_sem_servidor().await;
    let servidor = tokio::spawn(async { Ok::<(), String>(()) });
    gateway_de_teste::esperar_health(porta, servidor, Duration::from_secs(30)).await;
}

#[tokio::test]
#[should_panic(expected = "nao respondeu em")]
async fn teto_estourado_e_falha_e_nao_saida_calada() {
    let porta = porta_sem_servidor().await;
    gateway_de_teste::esperar_health(porta, task_que_nao_termina(), Duration::from_millis(300))
        .await;
}

#[tokio::test]
#[should_panic(expected = "nao respondeu em")]
async fn outro_processo_na_porta_nao_passa_por_gateway() {
    // A sonda antiga (`bind` falhou = servidor de pe) dava por pronto qualquer
    // coisa que ocupasse a porta.
    let (listener, porta) = listener_local().await;
    let intruso = Router::new().route("/health", get(|| async { "raiz" }));
    tokio::spawn(async move { axum::serve(listener, intruso).await });
    gateway_de_teste::esperar_health(porta, task_que_nao_termina(), Duration::from_millis(500))
        .await;
}

#[tokio::test]
async fn health_respondendo_ok_libera_a_espera() {
    let (listener, porta) = listener_local().await;
    let app = Router::new().route("/health", get(|| async { "ok" }));
    tokio::spawn(async move { axum::serve(listener, app).await });
    gateway_de_teste::esperar_health(porta, task_que_nao_termina(), Duration::from_secs(10)).await;
}

#[tokio::test]
async fn servidor_que_demora_a_abrir_a_porta_e_esperado() {
    let (listener, porta) = listener_local().await;
    drop(listener);
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(400)).await;
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", porta))
            .await
            .expect("a sonda nao pode ocupar a porta do servidor");
        let app = Router::new().route("/health", get(|| async { "ok" }));
        axum::serve(listener, app).await
    });
    gateway_de_teste::esperar_health(porta, task_que_nao_termina(), Duration::from_secs(10)).await;
}
