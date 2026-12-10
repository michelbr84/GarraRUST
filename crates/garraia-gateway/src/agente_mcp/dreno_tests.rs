//! #2138: o turno e o dreno do canal de eventos correm juntos.
//!
//! Fora do `mod tests` de `agente_mcp.rs` para nao empurrar o arquivo acima
//! de 1500 linhas (Quality Ratchet).

use super::*;

/// O jail do gateway: so as raizes da config (sem o CWD do processo).
fn jail_de(config: &AppConfig) -> FileJail {
    FileJail::from_config_roots(&config.agent.file_roots)
}

/// Quantos `TextDelta` o provider tagarela emite: mais do que a
/// capacidade do canal, que é o ponto do teste.
const DELTAS_ACIMA_DA_CAPACIDADE: usize = EVENT_CHANNEL_CAP + 50;

/// Provider que responde em streaming com MUITOS deltas de texto — mais
/// do que o canal de eventos aguenta sem ninguém lendo.
struct Tagarela;

#[async_trait::async_trait]
impl garraia_agents::LlmProvider for Tagarela {
    fn provider_id(&self) -> &str {
        "tagarela"
    }

    async fn complete(
        &self,
        _request: &garraia_agents::LlmRequest,
    ) -> garraia_common::Result<garraia_agents::LlmResponse> {
        Err(garraia_common::Error::Agent(
            "o teste e do caminho de streaming".to_string(),
        ))
    }

    async fn stream_complete(
        &self,
        _request: &garraia_agents::LlmRequest,
    ) -> garraia_common::Result<
        std::pin::Pin<
            Box<
                dyn futures::Stream<Item = garraia_common::Result<garraia_agents::StreamEvent>>
                    + Send,
            >,
        >,
    > {
        use garraia_agents::StreamEvent;
        let mut eventos: Vec<garraia_common::Result<StreamEvent>> =
            Vec::with_capacity(DELTAS_ACIMA_DA_CAPACIDADE + 2);
        for i in 0..DELTAS_ACIMA_DA_CAPACIDADE {
            eventos.push(Ok(StreamEvent::TextDelta(format!("p{i} "))));
        }
        eventos.push(Ok(StreamEvent::MessageDelta {
            stop_reason: Some("end_turn".to_string()),
            usage: None,
        }));
        eventos.push(Ok(StreamEvent::MessageStop));
        Ok(Box::pin(futures::stream::iter(eventos)))
    }

    async fn health_check(&self) -> garraia_common::Result<bool> {
        Ok(true)
    }
}

/// #2138: turno que emite MAIS eventos do que a capacidade do canal
/// termina — não vira timeout com o modelo já tendo respondido.
///
/// O canal é limitado e o runtime espera cada envio; drenando só depois
/// do turno, o `send` de número `EVENT_CHANNEL_CAP + 1` ficava parado
/// para sempre. Com tempo virtual (`start_paused`) o impasse não custa
/// os 60 s do limite: sem ninguém pronto para rodar, o relógio pula
/// direto para o estouro e o teste reprova na hora.
#[tokio::test(start_paused = true)]
async fn turno_acima_da_capacidade_do_canal_nao_vira_timeout() {
    let config = AppConfig::default();
    let jail = jail_de(&config);
    let runtime = montar_runtime(&config, &jail, Arc::new(Tagarela), None);
    let (tx, mut rx) = tokio::sync::mpsc::channel::<TurnEvent>(EVENT_CHANNEL_CAP);
    let exec = ExecContext::default();
    let call = runtime.process_message_streaming_with_events(
        "mcp-teste-2138",
        "fala muito",
        &[],
        tx,
        None,
        None,
        Some("tagarela"),
        Some("stub"),
        None,
        None,
        &exec,
    );

    let (resultado, eventos) = turno_drenando(call, &mut rx, Duration::from_secs(60)).await;

    let resposta = resultado
        .expect("o turno nao pode estourar o tempo: o modelo ja respondeu")
        .expect("o turno tem de completar");
    assert!(resposta.contains("p0 "), "veio: {resposta:?}");
    assert!(
        resposta.contains(&format!("p{} ", DELTAS_ACIMA_DA_CAPACIDADE - 1)),
        "o fim da resposta sumiu: {resposta:?}"
    );
    let deltas = eventos
        .iter()
        .filter(|e| matches!(e, TurnEvent::TextDelta(_)))
        .count();
    assert_eq!(
        deltas, DELTAS_ACIMA_DA_CAPACIDADE,
        "o dreno tem de ver TODOS os eventos, nao so os que couberam no buffer"
    );
}
