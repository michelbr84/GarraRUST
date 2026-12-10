//! Autorizacao transitiva de ponta a ponta no cliente MCP, contra um servidor
//! de verdade (processo filho, stdio).
//!
//! Um servidor so recebe delegacao de uma superficie com politica quando (1) o
//! operador declarou um nivel dentro do da superficie E (2) o servidor PROVOU,
//! com a chave da instalacao, que aplica concessoes. Declarar sem provar nao
//! basta; provar com outra chave tambem nao. Quando recebe, cada chamada leva
//! no `_meta` uma concessao selada, derivada da sessao, limitada ao menor
//! nivel entre superficie, declaracao e atestado, com prazo e id proprios.
#![cfg(all(feature = "mcp", unix))]

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use garraia_agents::delegacao::{
    Concessao, META_DA_CONCESSAO, NivelDeAcesso, RegistroDeUso, agora,
};
use garraia_agents::mcp::McpManager;
use garraia_agents::tools::ToolContext;

const CHAVE: &[u8] = b"chave-da-instalacao-de-teste-32b";

fn ctx(dir: Option<&str>) -> ToolContext {
    ToolContext {
        session_id: "sessao-telegram-42".to_string(),
        user_id: None,
        is_heartbeat: false,
        approval: garraia_agents::tools::approval::ToolApproval::None,
        working_dir: dir.map(str::to_string),
        project_id: None,
    }
}

/// Sobe o fixture `nome` e define a politica do manager.
async fn manager_com(
    nome: &str,
    atestado: &str,
    nivel_do_servidor: &str,
    declarado: Option<&str>,
    superficie: NivelDeAcesso,
    chave: Option<&[u8]>,
) -> Arc<McpManager> {
    let fixture = format!(
        "{}/tests/fixtures/delegation_mcp_server.py",
        env!("CARGO_MANIFEST_DIR")
    );
    let args = vec![
        fixture,
        "--attest".to_string(),
        atestado.to_string(),
        "--max-level".to_string(),
        nivel_do_servidor.to_string(),
        "--agent".to_string(),
        nome.to_string(),
    ];
    let hex: String = CHAVE.iter().map(|b| format!("{b:02x}")).collect();
    let env = HashMap::from([("DELEGATION_KEY_HEX".to_string(), hex)]);
    let manager = Arc::new(McpManager::new());
    manager.definir_politica_de_delegacao(
        superficie,
        HashMap::from([(
            nome.to_string(),
            garraia_agents::delegacao::DeclaracaoDoServidor {
                categoria: Some("agent".to_string()),
                nivel: declarado.map(str::to_string),
                ..Default::default()
            },
        )]),
        chave.map(<[u8]>::to_vec),
    );
    manager
        .connect(nome, "python3", &args, &env, 10, vec![], None, 0, 1, false)
        .await
        .expect("o fixture conecta");
    manager
}

async fn tools_de(m: &Arc<McpManager>, nome: &str) -> Vec<String> {
    m.take_tools(nome, Duration::from_secs(10))
        .await
        .iter()
        .map(|t| t.name().to_string())
        .collect()
}

/// `(nome, atestado, nivel do servidor, declarado, superficie, chave)`.
type Recusado<'a> = (
    &'a str,
    &'a str,
    &'a str,
    Option<&'a str>,
    NivelDeAcesso,
    Option<&'a [u8]>,
);

#[tokio::test(flavor = "multi_thread")]
async fn concessao_vai_em_toda_chamada_e_so_para_quem_provou() {
    use NivelDeAcesso::{Consulta, ExecucaoRestrita, SomenteLeitura};

    // ── Quem NAO recebe delegacao ──────────────────────────────────────
    let recusados: [Recusado; 6] = [
        // Declarado `consultation`, sem prova: a declaracao sozinha nao basta.
        (
            "so-declarado",
            "none",
            "consultation",
            Some("consultation"),
            SomenteLeitura,
            Some(CHAVE),
        ),
        // Declara e "prova" com uma chave que nao e a da instalacao.
        (
            "prova-falsa",
            "wrong",
            "consultation",
            Some("consultation"),
            SomenteLeitura,
            Some(CHAVE),
        ),
        // Prova de verdade, mas o operador nao declarou nada.
        (
            "sem-declaracao",
            "good",
            "read_only",
            None,
            ExecucaoRestrita,
            Some(CHAVE),
        ),
        // Prova de verdade, declarado acima do que a superficie pode.
        (
            "acima",
            "good",
            "restricted_execution",
            Some("restricted_execution"),
            SomenteLeitura,
            Some(CHAVE),
        ),
        // Superficie de consulta nao delega a quem le arquivo.
        (
            "leitor",
            "good",
            "read_only",
            Some("read_only"),
            Consulta,
            Some(CHAVE),
        ),
        // Sem chave na instalacao ninguem prova nada.
        (
            "sem-chave",
            "good",
            "read_only",
            Some("read_only"),
            SomenteLeitura,
            None,
        ),
    ];
    for (nome, atestado, nivel, declarado, superficie, chave) in recusados {
        let m = manager_com(nome, atestado, nivel, declarado, superficie, chave).await;
        assert!(tools_de(&m, nome).await.is_empty(), "{nome}: recebeu tools");
        assert_eq!(m.nivel_de_delegacao(nome).await, None, "{nome}");
        let erro = m
            .call_tool(nome, "show_meta", HashMap::new())
            .await
            .expect_err("chamada direta tambem e recusada");
        assert!(erro.contains("not authorized"), "{nome}: {erro}");
        assert!(
            m.concessao_para_chamada(nome, "s", None, Duration::from_secs(5))
                .await
                .is_err(),
            "{nome}: emitiu concessao"
        );
        m.disconnect_all().await;
    }

    // ── Quem recebe: declarado, provado, e a concessao em cada chamada ──
    // O servidor aplica ate `read_only`; o operador declarou
    // `restricted_execution`; a superficie pode executar. Vale o MENOR.
    let nome = "ponte";
    let m = manager_com(
        nome,
        "good",
        "read_only",
        Some("restricted_execution"),
        ExecucaoRestrita,
        Some(CHAVE),
    )
    .await;
    assert_eq!(m.nivel_de_delegacao(nome).await, Some(SomenteLeitura));
    let tools = m.take_tools(nome, Duration::from_secs(10)).await;
    let nomes: Vec<&str> = tools.iter().map(|t| t.name()).collect();
    assert_eq!(
        nomes.len(),
        1,
        "a tool de atestado nao vai para o modelo: {nomes:?}"
    );
    assert!(nomes[0].ends_with("show_meta"), "{nomes:?}");

    let registro = RegistroDeUso::default();
    let mut ids = Vec::new();
    for _ in 0..2 {
        let saida = tools[0]
            .execute(&ctx(Some("/ws/sessao-42")), serde_json::json!({}))
            .await
            .expect("chamada");
        let meta: serde_json::Value = serde_json::from_str(&saida.content).expect("json");
        let selada = meta[META_DA_CONCESSAO]
            .as_str()
            .unwrap_or_else(|| panic!("sem concessao no _meta: {meta}"));
        // O destino a abre com a chave da instalacao, como destinatario.
        let c = Concessao::abrir(selada, CHAVE, nome, agora()).expect("selo valido");
        assert_eq!(c.nivel, SomenteLeitura, "menor entre os tres niveis");
        assert_eq!(c.cadeia, vec!["garra", nome]);
        assert_eq!(c.tarefa, "sessao-telegram-42");
        assert_eq!(c.workspace.as_deref(), Some("/ws/sessao-42"));
        assert!(!c.escrita && !c.rede);
        assert!(
            c.expira_em <= agora() + 60,
            "validade curta: {}",
            c.expira_em
        );
        // Outro agente nao a usa; outra chave nao a abre.
        assert!(Concessao::abrir(selada, CHAVE, "forja", agora()).is_err());
        assert!(
            Concessao::abrir(selada, b"outra-chave-com-32-bytes-ou-mais!", nome, agora()).is_err()
        );
        // Uso unico: a mesma concessao reapresentada e recusada no destino.
        assert!(registro.usar(&c, agora()).is_ok());
        assert!(registro.usar(&c, agora()).is_err());
        ids.push(c.id);
    }
    assert_ne!(ids[0], ids[1], "cada chamada leva uma concessao nova");

    // Sem diretorio na sessao a concessao nao inventa um.
    let saida = tools[0]
        .execute(&ctx(None), serde_json::json!({}))
        .await
        .unwrap();
    let meta: serde_json::Value = serde_json::from_str(&saida.content).unwrap();
    let c = Concessao::abrir(
        meta[META_DA_CONCESSAO].as_str().unwrap(),
        CHAVE,
        nome,
        agora(),
    )
    .unwrap();
    assert_eq!(c.workspace, None);
    m.disconnect_all().await;
}
