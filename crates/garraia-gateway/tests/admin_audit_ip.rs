//! O IP gravado no `audit_log` do painel admin nao pode ser escolhido pelo cliente.
//!
//! Os handlers liam o primeiro valor do `X-Forwarded-For` sem conferir de quem
//! vinha, entao quem tentava senhas assinava cada tentativa com o IP que quisesse.
//! A escolha do IP tem testes de unidade em `admin/middleware.rs`; aqui o pedido
//! passa pelo `build_router` de verdade ate a linha gravada.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{Request, StatusCode, header};
use garraia_agents::AgentRuntime;
use garraia_channels::ChannelRegistry;
use garraia_config::AppConfig;
use garraia_gateway::admin::rbac::Role;
use garraia_gateway::admin::store::AdminStore;
use garraia_gateway::push_channels::PushChannelStates;
use garraia_gateway::router::build_router;
use serde_json::json;
use tokio::sync::Mutex;
use tower::ServiceExt;

mod config_dir_descartavel;

const SENHA: &str = "senha-do-painel-de-teste";

#[tokio::test]
async fn admin_login_audit_records_the_connection_ip_not_the_forged_header() {
    let store = AdminStore::in_memory().expect("store em memoria");
    store
        .create_user("dono", SENHA, Role::Admin)
        .expect("usuario de teste");
    let store = Arc::new(Mutex::new(store));
    let state = Arc::new(config_dir_descartavel::app_state(
        AppConfig::default(),
        Arc::new(AgentRuntime::new()),
        ChannelRegistry::new(),
    ));
    let router = build_router(
        state,
        PushChannelStates::empty(),
        Arc::clone(&store),
        Arc::new(vec![0u8; 32]),
    );

    // Falha e sucesso, com e sem o cabecalho forjado.
    for (senha, esperado) in [
        ("senha-errada", StatusCode::UNAUTHORIZED),
        (SENHA, StatusCode::OK),
    ] {
        for forjado in [Some("203.0.113.99"), None] {
            let mut req = Request::builder()
                .method("POST")
                .uri("/admin/api/login")
                .header(header::CONTENT_TYPE, "application/json");
            if let Some(ip) = forjado {
                req = req.header("x-forwarded-for", ip);
            }
            let mut req = req
                .body(Body::from(
                    json!({"username": "dono", "password": senha}).to_string(),
                ))
                .expect("request");
            req.extensions_mut()
                .insert(ConnectInfo(SocketAddr::from(([198, 51, 100, 7], 40404))));
            let resp = router.clone().oneshot(req).await.expect("resposta");
            assert_eq!(resp.status(), esperado);
        }
    }

    let linhas = store
        .lock()
        .await
        .list_audit_log(50, 0, None, Some("login"));
    assert_eq!(linhas.len(), 4, "uma linha por tentativa: {linhas:?}");
    for linha in &linhas {
        assert_eq!(
            linha.ip_address.as_deref(),
            Some("198.51.100.7"),
            "{linha:?}"
        );
    }
}
