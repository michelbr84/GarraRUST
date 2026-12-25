//! O limite por IP das rotas pre-login (`/auth/*`, `/v1/auth/{login,signup}`,
//! `/admin/api/login` e `/admin/api/recovery/*`) nao pode ser contornado trocando
//! um cabecalho.
//!
//! O limitador antigo escolhia o balde por `X-Api-Key`, pelo prefixo do
//! `Authorization` ou pelo `X-Forwarded-For`, todos escritos pelo proprio
//! cliente e nenhum verificado: um valor novo por pedido dava um balde novo por
//! pedido, e o teto de 10/min nunca chegava. Aqui o `build_router` de verdade e
//! exercitado, com o mesmo par TCP em todos os pedidos.
//!
//! O outro lado do defeito: sem cabecalho nenhum, todos caiam em `ip:unknown`,
//! entao um cliente sozinho trancava o login de todos.

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{Request, StatusCode};
use garraia_agents::AgentRuntime;
use garraia_channels::ChannelRegistry;
use garraia_config::AppConfig;
use garraia_gateway::admin::store::AdminStore;
use garraia_gateway::push_channels::PushChannelStates;
use garraia_gateway::router::build_router;
use tokio::sync::Mutex;
use tower::ServiceExt;

mod config_dir_descartavel;

/// Teto por minuto de `RateLimitConfig::auth()`.
const TETO: usize = 10;

/// Resposta do handler a um POST sem corpo JSON: prova que o pedido passou pelo
/// limitador e chegou a rota (um 404 de rota renomeada nao conta).
const SEM_CORPO: StatusCode = StatusCode::UNSUPPORTED_MEDIA_TYPE;

const ATACANTE: &str = "198.51.100.7";
const VIZINHO: &str = "198.51.100.8";

const ROTAS: &[&str] = &[
    "/auth/login",
    "/v1/auth/login",
    "/v1/auth/signup",
    "/admin/api/login",
    "/admin/api/recovery/start",
];

fn router() -> Router {
    let state = Arc::new(config_dir_descartavel::app_state(
        AppConfig::default(),
        Arc::new(AgentRuntime::new()),
        ChannelRegistry::new(),
    ));
    let admin_store = Arc::new(Mutex::new(
        AdminStore::in_memory().expect("in-memory admin store"),
    ));
    build_router(
        state,
        PushChannelStates::empty(),
        admin_store,
        Arc::new(vec![0u8; 32]),
    )
}

async fn status(router: &Router, rota: &str, ip: &str, header: Option<(&str, &str)>) -> StatusCode {
    let mut builder = Request::builder()
        .method("POST")
        .uri(rota)
        .header("host", "127.0.0.1:3888");
    if let Some((nome, valor)) = header {
        builder = builder.header(nome, valor);
    }
    let mut req = builder.body(Body::empty()).expect("request");
    let ip: IpAddr = ip.parse().expect("ip");
    req.extensions_mut()
        .insert(ConnectInfo(SocketAddr::new(ip, 40404)));
    router
        .clone()
        .oneshot(req)
        .await
        .expect("resposta")
        .status()
}

#[tokio::test]
async fn trocar_de_cabecalho_nao_compra_balde_novo() {
    for rota in ROTAS {
        for nome in ["x-forwarded-for", "x-api-key", "authorization"] {
            let router = router();
            for i in 0..=TETO {
                let valor = match nome {
                    "x-forwarded-for" => format!("203.0.113.{i}"),
                    "x-api-key" => format!("chave-{i:04}"),
                    _ => format!("Bearer t{i:04}xyz"),
                };
                let s = status(&router, rota, ATACANTE, Some((nome, &valor))).await;
                if i < TETO {
                    assert_eq!(s, SEM_CORPO, "{rota}: pedido {i} ainda cabe no teto");
                } else {
                    assert_eq!(
                        s,
                        StatusCode::TOO_MANY_REQUESTS,
                        "{rota}: `{nome}` diferente a cada pedido furou o limite"
                    );
                }
            }
        }
    }
}

#[tokio::test]
async fn um_cliente_nao_tranca_o_login_dos_outros() {
    for rota in ROTAS {
        let router = router();
        for _ in 0..TETO {
            status(&router, rota, ATACANTE, None).await;
        }
        assert_eq!(
            status(&router, rota, ATACANTE, None).await,
            StatusCode::TOO_MANY_REQUESTS,
            "{rota}: controle, o atacante esgotou o proprio balde"
        );
        assert_eq!(
            status(&router, rota, VIZINHO, None).await,
            SEM_CORPO,
            "{rota}: outro IP pagou pelo balde do atacante"
        );
    }
}

/// `login` e `signup` custam o mesmo Argon2id: alternar entre os dois nao pode
/// dobrar o teto.
#[tokio::test]
async fn login_e_signup_do_v1_dividem_o_mesmo_balde() {
    let router = router();
    for i in 0..TETO {
        let rota = ["/v1/auth/login", "/v1/auth/signup"][i % 2];
        assert_eq!(status(&router, rota, ATACANTE, None).await, SEM_CORPO);
    }
    for rota in ["/v1/auth/login", "/v1/auth/signup"] {
        assert_eq!(
            status(&router, rota, ATACANTE, None).await,
            StatusCode::TOO_MANY_REQUESTS,
            "{rota}: a outra rota ja tinha gasto o balde"
        );
    }
}

/// Renovar e encerrar a sessao apresentam um token opaco de 256 bits, nao uma
/// senha: quem ja entrou nao perde a sessao porque o IP gastou o balde do login.
#[tokio::test]
async fn balde_do_login_esgotado_nao_derruba_refresh_nem_logout() {
    let router = router();
    for _ in 0..=TETO {
        status(&router, "/v1/auth/login", ATACANTE, None).await;
    }
    assert_eq!(
        status(&router, "/v1/auth/login", ATACANTE, None).await,
        StatusCode::TOO_MANY_REQUESTS,
        "controle: o balde do login acabou"
    );
    for rota in ["/v1/auth/refresh", "/v1/auth/logout"] {
        for _ in 0..=TETO {
            assert_eq!(
                status(&router, rota, ATACANTE, None).await,
                SEM_CORPO,
                "{rota}"
            );
        }
    }
}

/// Gastar o limite do login do admin nao pode fechar a recuperacao de senha, que
/// e a outra porta do painel (e vice-versa).
#[tokio::test]
async fn login_do_admin_e_recuperacao_tem_baldes_separados() {
    let rotas = ["/admin/api/login", "/admin/api/recovery/start"];
    for (gasta, livre) in [(rotas[0], rotas[1]), (rotas[1], rotas[0])] {
        let router = router();
        for _ in 0..TETO {
            status(&router, gasta, ATACANTE, None).await;
        }
        assert_eq!(
            status(&router, gasta, ATACANTE, None).await,
            StatusCode::TOO_MANY_REQUESTS,
            "controle: {gasta} esgotado"
        );
        assert_eq!(
            status(&router, livre, ATACANTE, None).await,
            SEM_CORPO,
            "{livre}"
        );
    }
}

/// O limite e das rotas de senha, nao do sub-router: um caminho inexistente nao
/// pode gastar o balde do login. Sem o resto da cadeia, que troca o fallback.
#[tokio::test]
async fn caminho_inexistente_nao_gasta_o_balde_do_login() {
    let state = Arc::new(config_dir_descartavel::app_state(
        AppConfig::default(),
        Arc::new(AgentRuntime::new()),
        ChannelRegistry::new(),
    ));
    let router = garraia_gateway::auth_routes::router().with_state(state);
    for _ in 0..=TETO {
        assert_eq!(
            status(&router, "/nao-existe", ATACANTE, None).await,
            StatusCode::NOT_FOUND
        );
    }
    assert_eq!(
        status(&router, "/v1/auth/login", ATACANTE, None).await,
        SEM_CORPO
    );
}
