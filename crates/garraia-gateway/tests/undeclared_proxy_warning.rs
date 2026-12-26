//! `real_client_ip` tells the operator about a proxy missing from
//! `GARRAIA_TRUSTED_PROXIES`.
//!
//! One test in its own binary: the warning is logged once per process, so any
//! other caller of `real_client_ip` in the same process could spend it first.

use std::io::Write;
use std::sync::{Arc, Mutex};

use axum::http::{HeaderMap, HeaderValue};
use garraia_gateway::rate_limiter::{parse_trusted_proxies, real_client_ip};

#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<u8>>>);

impl Log {
    fn warnings(&self) -> usize {
        self.text().matches("GARRAIA_TRUSTED_PROXIES").count()
    }

    fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }
}

impl Write for Log {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn a_listed_proxy_is_silent_and_an_unlisted_one_warns_once() {
    let log = Log::default();
    let writer = log.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);

    let mut headers = HeaderMap::new();
    headers.insert("x-forwarded-for", HeaderValue::from_static("203.0.113.99"));
    let peer = "10.0.0.5".parse().unwrap();

    let listed = parse_trusted_proxies("10.0.0.5");
    assert_eq!(
        real_client_ip(&headers, peer, &listed).to_string(),
        "203.0.113.99"
    );
    assert_eq!(log.warnings(), 0, "{}", log.text());

    // Unset, and set without this proxy: the address is the proxy's either way.
    for trusted in ["", "192.0.2.1"] {
        let trusted = parse_trusted_proxies(trusted);
        assert_eq!(real_client_ip(&headers, peer, &trusted), peer);
    }
    assert_eq!(log.warnings(), 1, "{}", log.text());
    assert!(log.text().contains("10.0.0.5"), "{}", log.text());
    assert!(!log.text().contains("203.0.113.99"), "{}", log.text());
}
