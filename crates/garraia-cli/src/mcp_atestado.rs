//! Atestado de delegacao do `garra mcp-server`: a tool reservada com que este
//! servidor prova, a um cliente Garra da mesma instalacao, que aplica as
//! concessoes que recebe (`garraia_agents::delegacao`).

use std::sync::Arc;

use rmcp::model::Tool;
use serde_json::{Value as JsonValue, json};

use crate::mcp_server::ServerPolicy;

/// A tool de atestado de `garraia_agents::delegacao`. Nao e para modelo: o
/// cliente Garra a chama uma vez por conexao e nunca a entrega ao LLM.
pub(crate) fn attest_tool() -> Tool {
    let schema = json!({
        "type": "object",
        "properties": { "nonce": { "type": "string", "minLength": 8, "maxLength": 128 } },
        "required": ["nonce"],
        "additionalProperties": false
    });
    let JsonValue::Object(mapa) = schema else {
        unreachable!("literal de objeto")
    };
    Tool::new(
        garraia_agents::delegacao::TOOL_DE_ATESTADO,
        "Infrastructure only: proves to a GarraIA client that this server enforces delegation grants. Not for models.",
        Arc::new(mapa),
    )
}

/// Resposta de [`attest_tool`]: o nivel maximo que este servidor aplica e o
/// HMAC dele com o nonce. `None` = sem chave ou nonce invalido.
pub(crate) fn attest_response(
    policy: &ServerPolicy,
    argumentos: &serde_json::Map<String, JsonValue>,
) -> Option<String> {
    let nonce = argumentos.get("nonce")?.as_str()?;
    if !(8..=128).contains(&nonce.len()) || !nonce.chars().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    let chave = garraia_gateway::agente_mcp::chave_de_delegacao()?;
    let nivel = policy.agent_level();
    let agente = garraia_gateway::agente_mcp::ESTE_AGENTE;
    let versao = env!("CARGO_PKG_VERSION");
    let mac = garraia_agents::delegacao::atestado(&chave, nonce, nivel, agente, versao)?;
    Some(
        json!({ "max_level": nivel.as_str(), "agent": agente, "version": versao, "mac": mac })
            .to_string(),
    )
}

/// `mcp_server::advertised_tools` com a presenca da chave da instalacao injetada, para
/// os testes nao dependerem do diretorio de config de quem os roda.
pub(crate) fn advertised_tools_com(policy: &ServerPolicy, tem_chave: bool) -> Vec<Tool> {
    let mut tools = vec![crate::mcp_server::garra_ask_tool()];
    if policy.tools_enabled() {
        tools.push(crate::mcp_agent::garra_agent_tool());
    }
    // Atestado de delegacao: so com a chave da instalacao (`mcp_atestado`).
    if tem_chave {
        tools.push(attest_tool());
    }
    tools
}
