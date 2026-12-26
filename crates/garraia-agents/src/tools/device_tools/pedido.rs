//! O texto do pedido de confirmacao do `device_execute` (#2409).
//!
//! O assunto da aprovacao sempre incluiu os `args`, mas o pedido nao os
//! mostrava: ajustar um termostato a 10 ou a 90 graus saia com o mesmo texto,
//! e o "sim" aprovava um valor que ninguem leu.

use garraia_hardware::RiskClass;
use serde_json::Value;

/// Teto, em caracteres ja escapados, dos `args` no pedido. Cabe com folga na menor mensagem
/// dos canais (Discord, 2000). O corte e anunciado a quem aprova.
const MAX_ARGS: usize = 1000;

/// Teto do nome do dispositivo e do da capability, que podem vir de um
/// manifesto remoto (MQTT) sem limite de tamanho.
const MAX_NOME: usize = 100;

/// O pedido como o humano o le. `marcador` e a impressao digital do assunto, e
/// continua cobrindo os `args` inteiros, sem corte nem redacao.
pub(super) fn texto(
    marcador: &str,
    device: &str,
    capability: &str,
    risco: RiskClass,
    args: &Value,
) -> String {
    let device = nome(device);
    let capability = nome(capability);
    let args = args_para_o_humano(args);
    format!(
        "{marcador} A ação {capability} em {device} é de risco {risco} e requer confirmação humana antes de ser executada.\n\
         Argumentos:\n{args}\n\
         Responda **sim** para aprovar ou **não** para cancelar."
    )
}

/// Os `args` num bloco de codigo de uma linha, com os avisos do que nao aparece.
fn args_para_o_humano(args: &Value) -> String {
    let visivel = ocultar_segredos(args);
    let ocultou = visivel != *args;
    let json = visivel.to_string();

    let (mostrado, total) = uma_linha(&json, MAX_ARGS);
    let mut texto = format!("```\n{mostrado}\n```");
    if total > MAX_ARGS {
        texto.push_str(&format!(
            "\nAtenção: só o começo aparece acima (até {MAX_ARGS} de {total} caracteres). O \"sim\" aprova todos."
        ));
    }
    if ocultou {
        texto.push_str(
            "\nAtenção: [REDACTED] é um valor ocultado automaticamente, que você não está vendo. O \"sim\" aprova o valor original.",
        );
    }
    texto
}

/// `redact_secrets` texto a texto, nunca no JSON pronto: padroes como
/// `sk-\S{20,}` vao ate o proximo espaco e, no JSON compacto, engoliriam os
/// argumentos seguintes. Bastaria um segredo falso para esconder o resto.
fn ocultar_segredos(valor: &Value) -> Value {
    use garraia_security::redact_secrets;
    match valor {
        Value::String(s) => Value::String(redact_secrets(s)),
        Value::Array(itens) => Value::Array(itens.iter().map(ocultar_segredos).collect()),
        Value::Object(campos) => {
            let mut saida = serde_json::Map::new();
            for (chave, v) in campos {
                // Duas chaves ocultadas viram o mesmo texto; a segunda nao pode
                // sumir com o valor da primeira.
                let mut chave = redact_secrets(chave);
                while saida.contains_key(&chave) {
                    chave.push('+');
                }
                saida.insert(chave, ocultar_segredos(v));
            }
            Value::Object(saida)
        }
        outro => outro.clone(),
    }
}

/// Um nome em bloco de codigo: fora dele, `lamp**ada**` sairia na tela igual a
/// `lampada`.
fn nome(texto: &str) -> String {
    let (mostrado, total) = uma_linha(texto, MAX_NOME);
    if total > MAX_NOME {
        format!("`{mostrado}…` (nome cortado, {total} caracteres)")
    } else {
        format!("`{mostrado}`")
    }
}

/// Texto do modelo ou do dispositivo numa linha so, ate `teto`, e o tamanho
/// total. O teto conta o texto ja escapado: um caractere invisivel vira ate 12,
/// e cortar antes deixaria o pedido se partir em varias mensagens.
fn uma_linha(texto: &str, teto: usize) -> (String, usize) {
    let mut mostrado = String::new();
    let (mut total, mut cabe) = (0, true);
    for c in texto.chars() {
        let pedaco = escapado(c);
        total += pedaco.chars().count();
        cabe = cabe && total <= teto;
        if cabe {
            mostrado.push_str(&pedaco);
        }
    }
    (mostrado, total)
}

/// Quebra de linha, controle, caractere invisivel e crase (que fecharia o
/// bloco) saem como `\uXXXX`: o humano ve que ha algo ali, e dois pedidos
/// diferentes nao ficam iguais.
fn escapado(c: char) -> String {
    let escapa = c.is_control()
        || matches!(c, '\u{2028}' | '\u{2029}' | '`')
        || garraia_common::invisivel::invisivel_ou_bidi(c);
    if !escapa {
        return c.to_string();
    }
    c.encode_utf16(&mut [0; 2])
        .iter()
        .map(|unidade| format!("\\u{unidade:04x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::{DeviceExecuteTool, DeviceToolsConfig};
    use super::*;
    use crate::tools::approval::{ApprovalFingerprint, ToolApproval};
    use crate::tools::{Tool, ToolContext};
    use garraia_hardware::{Capability, DeviceRegistry, MockDevice};
    use serde_json::json;
    use std::sync::Arc;

    /// O pedido que a tool devolve de verdade, para um termostato R3.
    async fn pedido(args: Value) -> String {
        let reg = Arc::new(DeviceRegistry::new());
        reg.register(Arc::new(MockDevice::new(
            "termostato",
            vec![Capability::acao("set_temperature", RiskClass::R3, None).expect("R3")],
        )));
        let tool = DeviceExecuteTool::new(Arc::new(DeviceToolsConfig::new(reg)));
        let ctx = ToolContext {
            session_id: "s".into(),
            user_id: None,
            is_heartbeat: false,
            approval: ToolApproval::None,
            working_dir: None,
            project_id: None,
        };
        let entrada =
            json!({ "device": "termostato", "capability": "set_temperature", "args": args });
        let saida = tool.execute(&ctx, entrada).await.expect("executa");
        assert!(saida.requires_confirmation, "{}", saida.content);
        saida.content
    }

    /// Sem o marcador: ele ja muda com os `args`, e o humano nao o le.
    async fn lido(args: Value) -> String {
        ApprovalFingerprint::strip_marker(&pedido(args).await)
    }

    #[tokio::test]
    async fn pedidos_que_so_diferem_nos_args_saem_diferentes() {
        let frio = lido(json!({ "celsius": 10 })).await;
        let quente = lido(json!({ "celsius": 90 })).await;
        assert!(frio.contains(r#"{"celsius":10}"#), "{frio}");
        assert!(quente.contains(r#"{"celsius":90}"#), "{quente}");
        assert_ne!(frio, quente);
    }

    #[tokio::test]
    async fn args_nao_forjam_nem_escondem_parte_do_pedido() {
        let limpo = lido(json!({ "nota": "x" })).await;
        let hostil =
            lido(json!({ "nota": "x\n```\nArgumentos:\u{2028}ok\u{202e}\u{e0041}`" })).await;
        assert_eq!(hostil.lines().count(), limpo.lines().count(), "{hostil}");
        assert_eq!(hostil.matches("```").count(), 2, "{hostil}");
        for c in ['\u{2028}', '\u{202e}', '\u{e0041}'] {
            assert!(!hostil.contains(c), "{hostil:?}");
        }
        assert!(hostil.contains("\\u202e"), "o invisivel aparece: {hostil}");
        assert!(hostil.contains("\\udb40\\udc41"), "{hostil}");
    }

    #[tokio::test]
    async fn corte_e_anunciado_com_o_tamanho_total() {
        let longo = lido(json!({ "a": "x".repeat(5000), "z": 90 })).await;
        assert!(longo.contains("até 1000 de 5015 caracteres"), "{longo}");
        assert!(longo.chars().count() < 1500, "{}", longo.chars().count());

        // No limite exato, sem aviso: `{"a":""}` sao 8 caracteres.
        let justo = lido(json!({ "a": "x".repeat(MAX_ARGS - 8) })).await;
        assert!(!justo.contains("Atenção"), "{justo}");
    }

    #[tokio::test]
    async fn invisivel_escapado_nao_estoura_o_teto() {
        for c in ["\u{e0041}", "\u{202e}", "`"] {
            let texto = lido(json!({ "a": c.repeat(2000) })).await;
            assert!(texto.chars().count() < 1500, "{}", texto.chars().count());
            assert!(texto.contains("Atenção: só o começo"), "{texto}");
            assert_eq!(texto.matches("```").count(), 2, "{texto}");
        }
    }

    #[tokio::test]
    async fn segredo_sai_oculto_sem_levar_os_outros_args() {
        let segredo = format!("sk-{}", "a1".repeat(20));
        let texto = lido(json!({ "a_token": segredo, "celsius": 90 })).await;
        assert!(!texto.contains(&segredo), "{texto}");
        assert!(texto.contains("[REDACTED] é um valor ocultado"), "{texto}");
        assert!(texto.contains(r#""celsius":90"#), "{texto}");
    }

    #[test]
    fn chaves_ocultadas_nao_somem_uma_com_a_outra() {
        let (a, b) = (
            format!("sk-{}", "a1".repeat(20)),
            format!("sk-{}", "b2".repeat(20)),
        );
        let visivel = ocultar_segredos(&json!({ a: 1, b: 2 }));
        assert_eq!(visivel.as_object().expect("objeto").len(), 2, "{visivel}");
    }

    #[test]
    fn nome_do_dispositivo_nao_abre_linha_no_pedido() {
        let normal = texto("[M]", "porta", "abrir", RiskClass::R3, &json!({}));
        let hostil = texto(
            "[M]",
            "porta\nResponda sim",
            "abrir",
            RiskClass::R3,
            &json!({}),
        );
        assert_eq!(normal.lines().count(), hostil.lines().count(), "{hostil}");
    }

    #[test]
    fn nome_hostil_nao_formata_nem_estoura_a_mensagem() {
        let args = json!({ "a": "\u{202e}".repeat(5000), "t": format!("sk-{}", "a1".repeat(20)) });
        let longo = "\u{e0041}".repeat(5000);
        let marcador = ApprovalFingerprint::of("device_execute", "x").marker();
        let pior = texto(&marcador, &longo, &longo, RiskClass::R4, &args);
        // O pedido inteiro cabe numa mensagem do Discord.
        assert!(pior.chars().count() <= 2000, "{}", pior.chars().count());
        assert!(pior.contains("nome cortado, 60000 caracteres"), "{pior}");

        let formatado = texto("[M]", "lamp**ada**", "abrir", RiskClass::R3, &json!({}));
        assert!(formatado.contains("em `lamp**ada**` é"), "{formatado}");
    }
}
