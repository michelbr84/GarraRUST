//! Sobe o `GatewayServer` de um teste e so devolve quando ele responde.
//!
//! Os tres binarios que montam o servidor inteiro (`auth_test`,
//! `gateway_integration`, `voice_e2e_test`) tinham cada um a sua copia da
//! mesma espera, com dois defeitos:
//!
//! 1. **A sonda era um `bind` na porta do proprio servidor.** A cada 100 ms o
//!    teste abria um listener em `127.0.0.1:{port}` para ver se a porta ja
//!    estava ocupada. Se o `bind` do servidor caisse dentro dessa janela, era
//!    o servidor que perdia a porta, e o teste tinha derrubado o que esperava.
//! 2. **O erro do boot era descartado** (`let _ = server.run().await`) e o
//!    laco saia calado no teto. O teste seguia para a primeira requisicao e
//!    falhava com `ConnectionRefused`, 30 s depois, sem o motivo.
//!
//! Foi assim que a `main` ficou vermelha em `6af2886a` (job `Gateway
//! Integration (Postgres)`, `status_endpoint_returns_session_count`): 30 s de
//! espera, `Connection refused`, e nenhuma linha dizendo por que o servidor
//! nao subiu.
//!
//! Aqui a sonda e um `GET /health` — nao disputa a porta e nao confunde outro
//! processo na mesma porta com o gateway — e tanto o boot que falha quanto o
//! teto estourado viram `panic!` com a causa.
//!
//! Cada binario usa so parte deste modulo, dai o `allow(dead_code)`.
#![allow(dead_code)]

use std::time::Duration;

use garraia_config::AppConfig;
use garraia_gateway::GatewayServer;

/// Teto da espera. O bootstrap completo (runtime, pools de DB) leva dezenas
/// de segundos num runner frio de CI.
const TETO: Duration = Duration::from_secs(30);

/// Intervalo entre sondas.
const PASSO: Duration = Duration::from_millis(100);

/// Sobe o gateway em segundo plano na porta de `config` e espera o
/// `/health` responder.
///
/// Desvia o config dir antes de construir o servidor (#2021): quem sobe o
/// gateway por aqui nao tem como esquecer, e o binario precisa declarar
/// `mod config_dir_descartavel;`.
///
/// # Panics
///
/// Se o `run()` terminar antes de o servidor responder (com o erro dele na
/// mensagem) ou se o teto estourar.
pub async fn subir(config: AppConfig) {
    crate::config_dir_descartavel::isolar();
    let porta = config.gateway.port;
    let servidor = tokio::spawn(async move { GatewayServer::new(config).run().await });
    esperar_health(porta, servidor, TETO).await;
}

/// A espera de [`subir`], separada do `GatewayServer` para poder ser testada
/// com uma task qualquer no lugar do servidor.
pub async fn esperar_health<E: std::fmt::Display>(
    porta: u16,
    mut servidor: tokio::task::JoinHandle<Result<(), E>>,
    teto: Duration,
) {
    let cliente = reqwest::Client::builder()
        .timeout(Duration::from_secs(2))
        .build()
        .expect("montar o cliente da sonda");
    let url = format!("http://127.0.0.1:{porta}/health");
    let prazo = tokio::time::Instant::now() + teto;

    loop {
        // Antes da sonda: um servidor que ja morreu nao vai responder, e o
        // motivo dele vale mais que o `ConnectionRefused` da sonda.
        if servidor.is_finished() {
            match (&mut servidor).await {
                Ok(Ok(())) => panic!(
                    "o gateway de teste encerrou sem erro antes de responder na porta {porta}"
                ),
                Ok(Err(e)) => panic!("o gateway de teste nao subiu na porta {porta}: {e}"),
                Err(e) => panic!("a task do gateway de teste morreu (porta {porta}): {e}"),
            }
        }

        if let Ok(resp) = cliente.get(&url).send().await
            && resp.status().is_success()
            && resp.text().await.is_ok_and(|corpo| corpo == "ok")
        {
            return;
        }

        assert!(
            tokio::time::Instant::now() < prazo,
            "o gateway de teste nao respondeu em {url} dentro de {teto:?} (o boot segue rodando, sem erro)"
        );
        tokio::time::sleep(PASSO).await;
    }
}
