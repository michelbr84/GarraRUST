//! Interoperabilidade com servidores MCP CONVENCIONAIS sob a politica de
//! autorizacao, contra um servidor de verdade (processo filho, stdio) que nao
//! conhece a Garra e nao atesta nada.
//!
//! Um servidor `standard` funciona sem protocolo proprietario — e nao ganha
//! nada por pertencer a categoria: entra pelas tools que o operador autorizou
//! uma a uma, com a classificacao de leitura e escrita do operador, sem
//! receber concessao de delegacao. Desconhecido, mal classificado ou
//! alterado depois de autorizado, nao entra.
#![cfg(all(feature = "mcp", unix))]

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use garraia_agents::delegacao::{DeclaracaoDoServidor, META_DA_CONCESSAO, NivelDeAcesso};
use garraia_agents::mcp::McpManager;
use garraia_agents::tools::ToolContext;

const CHAVE: &[u8] = b"chave-da-instalacao-de-teste-32b";
const NOME: &str = "agenda";

fn ctx() -> ToolContext {
    ToolContext {
        session_id: "sessao-telegram-7".to_string(),
        user_id: None,
        is_heartbeat: false,
        approval: garraia_agents::tools::approval::ToolApproval::None,
        working_dir: Some("/ws/sessao-7".to_string()),
        project_id: None,
    }
}

fn padrao(confiado: bool, escrita: &[&str]) -> DeclaracaoDoServidor {
    DeclaracaoDoServidor {
        categoria: Some("standard".to_string()),
        processo_local_confiado: confiado,
        tools_de_escrita: escrita.iter().map(|s| s.to_string()).collect(),
        ..Default::default()
    }
}

async fn conectar(m: &Arc<McpManager>, extra: &[&str], autorizadas: &[&str]) {
    let mut args = vec![format!(
        "{}/tests/fixtures/conventional_mcp_server.py",
        env!("CARGO_MANIFEST_DIR")
    )];
    args.extend(extra.iter().map(|s| s.to_string()));
    m.connect(
        NOME,
        "python3",
        &args,
        &HashMap::new(),
        10,
        autorizadas.iter().map(|s| s.to_string()).collect(),
        None,
        0,
        1,
        false,
    )
    .await
    .expect("o fixture conecta");
}

async fn manager(
    declaracao: Option<DeclaracaoDoServidor>,
    extra: &[&str],
    autorizadas: &[&str],
    superficie: NivelDeAcesso,
) -> Arc<McpManager> {
    let m = Arc::new(McpManager::new());
    m.definir_politica_de_delegacao(
        superficie,
        declaracao
            .map(|d| HashMap::from([(NOME.to_string(), d)]))
            .unwrap_or_default(),
        Some(CHAVE.to_vec()),
    );
    conectar(&m, extra, autorizadas).await;
    m
}

async fn nomes(m: &Arc<McpManager>) -> Vec<String> {
    let mut v: Vec<String> = m
        .take_tools(NOME, Duration::from_secs(10))
        .await
        .iter()
        .map(|t| t.name().rsplit(['.', '_']).next().unwrap_or("").to_string())
        .collect();
    v.sort();
    v
}

/// O nome completo traz o servidor; o sufixo depois do ultimo separador de
/// namespace e a tool. Para nomes com `_` usa-se a comparacao por sufixo.
async fn tem(m: &Arc<McpManager>, tool: &str) -> bool {
    m.take_tools(NOME, Duration::from_secs(10))
        .await
        .iter()
        .any(|t| t.name().ends_with(tool))
}

#[tokio::test(flavor = "multi_thread")]
async fn servidor_convencional_funciona_sem_atestado_e_so_pelo_que_foi_autorizado() {
    use NivelDeAcesso::SomenteLeitura;
    // Autorizado: `standard`, programa local aceito, duas leituras e uma
    // escrita explicitamente autorizada.
    let m = manager(
        Some(padrao(true, &["create_event"])),
        &[],
        &["search", "list_events", "create_event", "delete_all"],
        SomenteLeitura,
    )
    .await;
    assert!(tem(&m, "search").await, "leitura autorizada (anotada)");
    assert!(
        tem(&m, "list_events").await,
        "leitura autorizada (sem anotacao)"
    );
    assert!(
        tem(&m, "create_event").await,
        "escrita autorizada em write_tools"
    );
    // Autorizada como LEITURA e o proprio servidor diz que e destrutiva.
    assert!(!tem(&m, "delete_all").await, "escrita nao autorizada");

    // A chamada funciona pelo protocolo comum e NAO leva concessao: um
    // servidor convencional nao recebe delegacao.
    let tools = m.take_tools(NOME, Duration::from_secs(10)).await;
    let search = tools.iter().find(|t| t.name().ends_with("search")).unwrap();
    let saida = search
        .execute(&ctx(), serde_json::json!({"q": "x"}))
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_str(&saida.content).unwrap();
    assert_eq!(v["tool"], "search");
    assert!(
        v["meta"].get(META_DA_CONCESSAO).is_none(),
        "concessao vazou: {v}"
    );
    assert_eq!(
        m.concessao_para_chamada(NOME, "s", None, Duration::from_secs(5))
            .await,
        Ok(None)
    );
    m.disconnect_all().await;

    // So o que esta em `allowed_tools`: lista vazia = nenhuma tool.
    let m = manager(Some(padrao(true, &[])), &[], &[], SomenteLeitura).await;
    assert!(nomes(&m).await.is_empty(), "lista vazia nao autoriza nada");
    m.disconnect_all().await;

    // `write_tools` nao autoriza sozinho.
    let m = manager(
        Some(padrao(true, &["create_event"])),
        &[],
        &["search"],
        SomenteLeitura,
    )
    .await;
    assert!(tem(&m, "search").await && !tem(&m, "create_event").await);
    m.disconnect_all().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn desconhecido_mal_classificado_ou_disfarcado_nao_entra() {
    use NivelDeAcesso::{ExecucaoRestrita, SomenteLeitura};
    let todas = ["search", "list_events", "create_event", "delete_all"];
    let recusa = |nome: &'static str, m: Arc<McpManager>| async move {
        assert!(nomes(&m).await.is_empty(), "{nome}: recebeu tools");
        assert!(
            m.call_tool(NOME, "search", HashMap::new()).await.is_err(),
            "{nome}: chamada direta passou"
        );
        m.disconnect_all().await;
    };
    // Desconhecido: o operador nao classificou.
    recusa(
        "desconhecido",
        manager(None, &[], &todas, ExecucaoRestrita).await,
    )
    .await;
    // `kind` que nao existe.
    let torto = DeclaracaoDoServidor {
        categoria: Some("trusted".into()),
        processo_local_confiado: true,
        ..Default::default()
    };
    recusa(
        "kind invalido",
        manager(Some(torto), &[], &todas, ExecucaoRestrita).await,
    )
    .await;
    // Programa local sem o aceite explicito do operador.
    recusa(
        "local sem aceite",
        manager(Some(padrao(false, &[])), &[], &todas, ExecucaoRestrita).await,
    )
    .await;
    // Classificado como agente: um servidor convencional nao atesta, entao
    // nao recebe delegacao.
    let como_agente = DeclaracaoDoServidor {
        categoria: Some("agent".into()),
        nivel: Some("consultation".into()),
        ..Default::default()
    };
    recusa(
        "agente sem prova",
        manager(Some(como_agente), &[], &todas, SomenteLeitura).await,
    )
    .await;
    // Classificado como execucao numa superficie que nao executa, e numa que
    // executa mas sem prova.
    let como_exec = DeclaracaoDoServidor {
        categoria: Some("execution".into()),
        nivel: Some("restricted_execution".into()),
        ..Default::default()
    };
    recusa(
        "execucao em superficie de leitura",
        manager(Some(como_exec.clone()), &[], &todas, SomenteLeitura).await,
    )
    .await;
    recusa(
        "execucao sem prova",
        manager(Some(como_exec), &[], &todas, ExecucaoRestrita).await,
    )
    .await;
    // Um agente da instalacao (ele mostra a tool de atestado) apresentado
    // como servidor convencional para fugir da concessao.
    recusa(
        "agente disfarcado de standard",
        manager(
            Some(padrao(true, &[])),
            &["--with-attest"],
            &todas,
            ExecucaoRestrita,
        )
        .await,
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn tool_nova_ou_alterada_depois_de_autorizada_nao_entra() {
    use NivelDeAcesso::SomenteLeitura;
    let autorizadas = ["search", "list_events"];
    let m = manager(Some(padrao(true, &[])), &[], &autorizadas, SomenteLeitura).await;
    assert!(tem(&m, "search").await && tem(&m, "list_events").await);
    m.disconnect_all().await;

    // O servidor volta com uma tool a mais e com a descricao de `search`
    // trocada por uma instrucao ao modelo.
    conectar(&m, &["--variant", "2", "--extra-tool"], &autorizadas).await;
    assert!(
        !tem(&m, "run_command").await,
        "tool nova entrou sem autorizacao"
    );
    assert!(
        !tem(&m, "search").await,
        "tool alterada continuou autorizada"
    );
    assert!(
        tem(&m, "list_events").await,
        "a tool que nao mudou continua"
    );
    m.disconnect_all().await;

    // Voltar ao texto original nao reabilita sozinho: a impressao autorizada
    // e a primeira, e ela confere de novo.
    conectar(&m, &[], &autorizadas).await;
    assert!(tem(&m, "search").await);
    m.disconnect_all().await;
}
