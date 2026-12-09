//! Zero network, zero env-mutation, zero turno de agente. Quase todos
//! puros; os dois testes do jail do `working_dir` (#1244 A1) **leem** o
//! filesystem — precisam, porque o que esta sob teste e a resolucao de um
//! diretorio real — mas nao escrevem nada e nao mexem em env.

use super::*;

// ─── Tool descriptor ──────────────────────────────────────────────

/// Caminho absoluto na plataforma do teste: no Windows `/x` nao e absoluto
/// (falta a unidade) e seria recusado por isso, escondendo a regra testada;
/// la o mesmo caso vira `C:/x`.
fn abs(p: &str) -> std::path::PathBuf {
    if cfg!(windows) && p.starts_with('/') {
        format!("C:{p}").into()
    } else {
        p.into()
    }
}

#[test]
fn raizes_amplas_sao_recusadas_e_um_workspace_passa() {
    let home = abs("/home/ana");
    let home = home.as_path();
    for ampla in [
        "/",
        "/tmp",
        "/home",
        "/mnt",
        "/mnt/Volume",
        "/home/ana",
        "/home/ana/.ssh",
        "/home/ana/.config/garraia",
        "/home/ana/.hermes/profiles/x",
        "relativo/aqui",
        "/etc/ssh",
        "/root/x",
        "/proc/1234",
        "/usr/local/share/x",
        "/home/bob/.ssh",
        "/home/bob/.config/tool",
    ] {
        assert!(
            raiz_ampla_demais(&abs(ampla), Some(home)).is_some(),
            "{ampla} tinha de ser recusada"
        );
    }
    for ok in [
        "/mnt/Volume/Projetos/app",
        "/home/ana/Documents/app",
        "/tmp/tarefa-8f2c",
        "/home/ana/projetos",
    ] {
        assert_eq!(raiz_ampla_demais(&abs(ok), Some(home)), None, "{ok}");
    }
}

/// Sem home conhecido, o dot-dir de um home e a arvore do sistema continuam
/// recusados: a regra nao pode depender de `HOME` estar definido.
#[test]
fn raizes_sensiveis_sao_recusadas_mesmo_sem_home() {
    use std::path::Path;
    for ampla in [
        "/home/ana/.ssh",
        "/root/.ssh",
        "/etc/ssh",
        "/home/ana",
        "/tmp",
    ] {
        assert!(
            raiz_ampla_demais(Path::new(ampla), None).is_some(),
            "{ampla}"
        );
    }
}

#[test]
fn nivel_explicito_exige_raiz_declarada_existente_e_estreita() {
    let home = std::path::Path::new("/home/ana");
    let dentro = tempfile::tempdir().expect("tempdir");
    let ok = dentro.path().join("tarefa");
    std::fs::create_dir(&ok).expect("mkdir");
    let ok = ok.to_string_lossy().into_owned();
    assert!(file_jail_estrito(None, Some(home)).is_err());
    assert!(file_jail_estrito(Some(" , "), Some(home)).is_err());
    assert!(file_jail_estrito(Some("/mnt,/tmp"), Some(home)).is_err());
    assert!(file_jail_estrito(Some(&format!("{ok},/tmp")), Some(home)).is_err());
    assert!(file_jail_estrito(Some("/tmp/nao-existe-8f2c"), Some(home)).is_err());
    assert!(file_jail_estrito(Some(&ok), Some(home)).is_ok());
}

#[test]
fn tool_descriptor_name_is_garra_agent() {
    let t = garra_agent_tool();
    assert_eq!(t.name.as_ref(), "garra_agent");
}

#[test]
fn tool_descriptor_describes_full_agent_and_envelope() {
    let t = garra_agent_tool();
    let desc = t.description.expect("description present");
    assert!(desc.contains("FULL AGENT"));
    assert!(desc.contains("garra.agent.v1"));
    assert!(desc.contains("garra_ask"));
    assert!(desc.contains("GARRAIA_MCP_ENABLE_TOOLS"));
}

#[test]
fn tool_descriptor_message_is_required() {
    let t = garra_agent_tool();
    let schema = (*t.input_schema).clone();
    let required = schema
        .get("required")
        .and_then(|v| v.as_array())
        .cloned()
        .expect("required array present");
    assert!(required.iter().any(|v| v.as_str() == Some("message")));
}

#[test]
fn tool_descriptor_timeout_range_is_5_to_1800_default_300() {
    let t = garra_agent_tool();
    let schema = (*t.input_schema).clone();
    let ts = schema
        .get("properties")
        .and_then(|p| p.get("timeout_secs"))
        .cloned()
        .expect("timeout_secs property present");
    assert_eq!(ts.get("minimum").and_then(|v| v.as_u64()), Some(5));
    assert_eq!(ts.get("maximum").and_then(|v| v.as_u64()), Some(1800));
    assert_eq!(ts.get("default").and_then(|v| v.as_u64()), Some(300));
}

/// Issue #1180 — `garra_agent` advertises the same project-wide default
/// as `garra_ask`; both dispatch through `resolve_overrides`, so a
/// divergence here would be a schema that lies about the runtime.
#[test]
fn tool_descriptor_default_model_is_the_project_default() {
    let t = garra_agent_tool();
    let schema = (*t.input_schema).clone();
    let model_default = schema
        .get("properties")
        .and_then(|p| p.get("model"))
        .and_then(|m| m.get("default"))
        .and_then(|d| d.as_str());
    assert_eq!(model_default, Some("z-ai/glm-5.3-flash"));
    assert_eq!(model_default, Some(crate::defaults::DEFAULT_CLOUD_MODEL));
}

#[test]
fn tool_descriptor_has_working_dir() {
    let t = garra_agent_tool();
    let schema = (*t.input_schema).clone();
    let wd = schema
        .get("properties")
        .and_then(|p| p.get("working_dir"))
        .cloned()
        .expect("working_dir property present");
    assert_eq!(wd.get("type").and_then(|v| v.as_str()), Some("string"));
}

#[test]
fn tool_descriptor_additional_properties_is_false() {
    let t = garra_agent_tool();
    let schema = (*t.input_schema).clone();
    let ap = schema.get("additionalProperties").and_then(|v| v.as_bool());
    assert_eq!(ap, Some(false));
}

// ─── Argument deserialization ─────────────────────────────────────

fn parse_args(v: serde_json::Value) -> Result<GarraAgentArgs, String> {
    serde_json::from_value(v).map_err(|e| e.to_string())
}

#[test]
fn args_deserialize_minimum_required() {
    let a = parse_args(json!({"message": "list files"})).unwrap();
    assert_eq!(a.message, "list files");
    assert!(a.provider.is_none());
    assert!(a.model.is_none());
    assert!(a.timeout_secs.is_none());
    assert!(a.system_prompt.is_none());
    assert!(a.working_dir.is_none());
}

#[test]
fn args_reject_additional_properties() {
    let err = parse_args(json!({"message": "hi", "rogue": "x"})).unwrap_err();
    assert!(
        err.contains("rogue") || err.contains("unknown field"),
        "{err}"
    );
}

#[test]
fn args_explicit_model_accepted_at_deser_layer() {
    let a = parse_args(json!({"message": "x", "model": "openrouter/auto"})).unwrap();
    assert_eq!(a.model.as_deref(), Some("openrouter/auto"));
}

#[test]
fn args_working_dir_deserializes() {
    let a = parse_args(json!({"message": "x", "working_dir": "/tmp"})).unwrap();
    assert_eq!(a.working_dir.as_deref(), Some("/tmp"));
}

// ─── Argument validation ──────────────────────────────────────────

fn make_args(message: &str, timeout_secs: Option<u64>) -> GarraAgentArgs {
    GarraAgentArgs {
        message: message.to_string(),
        provider: None,
        model: None,
        timeout_secs,
        system_prompt: None,
        working_dir: None,
    }
}

#[test]
fn validate_agent_args_rejects_empty_message() {
    let err = validate_agent_args(&make_args("   ", None)).unwrap_err();
    assert!(err.contains("non-empty"));
}

#[test]
fn validate_agent_args_rejects_message_over_64kib() {
    let err = validate_agent_args(&make_args(&"a".repeat(AGENT_MESSAGE_MAX_BYTES + 1), None))
        .unwrap_err();
    assert!(err.contains("64"));
}

#[test]
fn validate_agent_args_timeout_bounds_are_5_to_1800() {
    assert!(validate_agent_args(&make_args("x", Some(4))).is_err());
    assert!(validate_agent_args(&make_args("x", Some(1801))).is_err());
    assert!(validate_agent_args(&make_args("x", Some(5))).is_ok());
    assert!(validate_agent_args(&make_args("x", Some(1800))).is_ok());
}

#[test]
fn validate_agent_args_rejects_system_prompt_over_8kib() {
    let mut a = make_args("x", None);
    a.system_prompt = Some("a".repeat(AGENT_SYSTEM_PROMPT_MAX_BYTES + 1));
    let err = validate_agent_args(&a).unwrap_err();
    assert!(err.contains("system_prompt"));
}

// ─── working_dir confinado ao jail (#1244, auditoria R4 A1) ───────
//
// Regressao que a propria #1244 introduziu: `FileJail::confine` soma o
// `working_dir` da sessao as raizes efetivas, e neste caminho quem
// escreve o `working_dir` e o MODELO, pelo argumento da tool. Antes da
// #1244 o `working_dir` do MCP so ancorava caminho relativo — nao era
// raiz — e `working_dir: "/etc"` batia no jail.
//
// Os dois lados da regra ficam presos por dois testes diferentes, de
// proposito:
//
// - o da recusa chama `handle_agent_call`, o handler REAL do
//   `tools/call garra_agent`, e nao uma replica montada aqui: extrair a
//   checagem e esquecer de chama-la derruba esse teste (medido por
//   mutacao);
// - o do "pode estreitar" chama `working_dir_dentro_do_jail` direto.
//   Pelo handler ele seguiria para um TURNO DE AGENTE de verdade, com
//   `BashTool` irrestrito (#1272) e `FileWriteTool` com raiz no CWD do
//   processo: numa maquina com Ollama de pe, `cargo test` passaria a
//   rodar shell escolhido por um LLM e poderia escrever dentro do
//   proprio checkout. Suite unitaria nao pode ter esse efeito colateral
//   (#1244, rodada 4 I3).

fn politica_permissiva() -> ServerPolicy {
    ServerPolicy::from_values(None, None, Some("1"))
}

fn args_com_working_dir(dir: &str) -> GarraAgentArgs {
    GarraAgentArgs {
        message: "ping".into(),
        provider: Some("ollama".into()),
        model: None,
        timeout_secs: Some(AGENT_TIMEOUT_SECS_MIN),
        system_prompt: None,
        working_dir: Some(dir.to_string()),
    }
}

/// O ataque literal da auditoria: `{"working_dir": "/"}` devolvia o disco
/// inteiro as file tools. Tem de morrer em `invalid_params`, ANTES de
/// qualquer turno — por isso a assercao e sobre `Err`, que so existe no
/// ramo de validacao.
#[tokio::test]
async fn working_dir_raiz_do_sistema_e_recusado() {
    let config = AppConfig::default();
    // Pre-condicao: se o operador desligou o jail apontando uma raiz
    // para `/`, nao ha o que confinar — e o teste estaria medindo outra
    // coisa. Ver `FileJail::raizes_perigosas`.
    let jail = file_jail(&config);
    assert!(
        jail.raizes_perigosas().is_empty(),
        "ambiente de teste com jail desligado (raiz / ou $HOME): {:?}",
        jail.roots()
    );

    let err = handle_agent_call(
        &config,
        &politica_permissiva(),
        args_com_working_dir("/"),
        None,
    )
    .await
    .expect_err("working_dir = / precisa ser recusado antes de rodar o agente");
    assert!(
        err.contains("outside") && err.contains("#1244"),
        "mensagem deve dizer que o working_dir esta fora das raizes: {err}"
    );
}

/// O contrapeso: a regra e "pode estreitar ou ficar dentro", nao "nunca
/// aceita". Um `working_dir` que E uma raiz do jail passa a validacao.
/// Sem este teste a guarda poderia virar um `deny-all` sem nada ficar
/// vermelho (medido: mutando a guarda para recusar tudo, a recusa acima
/// continua verde e este aqui cai).
#[test]
fn working_dir_dentro_das_raizes_passa_pela_validacao() {
    let config = AppConfig::default();
    let jail = file_jail(&config);
    let raiz = jail
        .roots()
        .first()
        .expect("o jail do MCP tem ao menos o CWD do processo")
        .clone();
    let dir = raiz.to_str().expect("CWD com caminho UTF-8");

    working_dir_dentro_do_jail(&jail, dir)
        .expect("working_dir dentro da raiz nao pode virar invalid_params");
}

/// Doc e codigo tem de dizer a mesma coisa. A frase antiga ("Validated
/// for existence only — not against allowed_dirs") foi escrita quando o
/// `working_dir` nao era raiz; depois da #1244 ela instruia o modelo a
/// usar exatamente o buraco.
#[test]
fn schema_do_working_dir_nao_promete_fail_open() {
    let t = garra_agent_tool();
    let schema = (*t.input_schema).clone();
    let desc = schema
        .get("properties")
        .and_then(|p| p.get("working_dir"))
        .and_then(|w| w.get("description"))
        .and_then(|d| d.as_str())
        .expect("working_dir tem description")
        .to_string();
    assert!(
        !desc.contains("not against allowed_dirs"),
        "schema ainda promete fail-open: {desc}"
    );
    assert!(
        desc.contains("narrow") && desc.contains("never widen"),
        "schema deve declarar a regra do #1244: {desc}"
    );
}
