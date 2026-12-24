//! O IP gravado em `audit_events` por `POST /v1/auth/login` nao pode ser escolhido
//! pelo cliente.
//!
//! O handler lia o primeiro valor do `X-Forwarded-For` sem conferir de quem vinha,
//! entao quem tentava senhas assinava cada tentativa com o IP que quisesse. A
//! escolha do IP tem testes de unidade em `auth_routes.rs`; aqui o caminho inteiro
//! e exercitado, do router ate a linha no Postgres.

mod common;

use std::net::SocketAddr;

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{Request, StatusCode};
use serde_json::json;
use sqlx::Row;
use tower::ServiceExt;

use common::Harness;

#[tokio::test]
async fn login_audit_records_the_connection_ip_not_the_forged_header() {
    let h = Harness::get().await;
    let email = "forged-xff@login-audit.test";

    let mut req = Request::builder()
        .method("POST")
        .uri("/v1/auth/login")
        .header("content-type", "application/json")
        .header("x-forwarded-for", "203.0.113.99")
        .body(Body::from(
            json!({"email": email, "password": "senha-errada"}).to_string(),
        ))
        .expect("request");
    req.extensions_mut()
        .insert(ConnectInfo(SocketAddr::from(([198, 51, 100, 7], 40404))));

    let resp = h.router.clone().oneshot(req).await.expect("resposta");
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);

    let rows = sqlx::query("SELECT host(ip) AS ip FROM audit_events WHERE actor_label = $1")
        .bind(email)
        .fetch_all(&h.admin_pool)
        .await
        .expect("audit_events");
    let ips: Vec<Option<String>> = rows.iter().map(|r| r.get("ip")).collect();
    assert_eq!(ips, vec![Some("198.51.100.7".to_string())]);
}
