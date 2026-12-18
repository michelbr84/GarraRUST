//! Testes da leitura do `/api/health` para a conferência pós-restart (#2085, S02).
//!
//! O corpo do health entra como texto: é o que a casca recebe. Nenhum caso
//! abaixo presume fato que o processo não relatou — ausência e formato inválido
//! nunca viram "igual ao esperado".

use super::conferencia_execucao::{Esperado, Observado};
use super::conferencia_health::{observado_do_health, vista_do_health};
use super::reinicio_vista::AcaoVista;

const ID_ESPERADO: &str = "7c1e0f4a-2b3d-4c5e-8f60-112233445566";

fn esperado() -> Esperado {
    Esperado {
        id: ID_ESPERADO.to_owned(),
        versao: "0.6.0".to_owned(),
    }
}

fn health(versao: &str, id: Option<&str>) -> String {
    let mut corpo = serde_json::json!({
        "status": "healthy",
        "version": versao,
        "gateway_url": "http://127.0.0.1:3888",
    });
    if let Some(id) = id {
        corpo["instalacao_id"] = serde_json::Value::String(id.to_owned());
    }
    corpo.to_string()
}

#[test]
fn health_completo_vira_observado_dos_dois_fatos() {
    let observado = observado_do_health(&health("0.6.0", Some(ID_ESPERADO)));
    assert_eq!(
        observado,
        Observado {
            versao: Some("0.6.0".to_owned()),
            id: Some(ID_ESPERADO.to_owned()),
        }
    );
}

#[test]
fn vista_do_health_completo_conclui_a_retomada() {
    let v = vista_do_health(&esperado(), &health("0.6.0", Some(ID_ESPERADO)), None);
    assert_eq!(v.acao, AcaoVista::Concluida);
    assert!(v.terminal);
    assert!(!v.exige_usuario);
    assert_eq!(v.recusa, None);
}

#[test]
fn health_sem_identidade_nao_autoriza_conclusao() {
    // #2289 removeu o campo quando o processo não subiu com identidade; o
    // health "verde" não pode fechar a jornada sem o fato.
    let v = vista_do_health(&esperado(), &health("0.6.0", None), None);
    assert_eq!(v.acao, AcaoVista::LerProcessoVivo);
    assert_eq!(v.recusa.as_deref(), Some("identidade_nao_relatada"));
    assert!(!v.terminal, "sem identidade a jornada nao termina");
    assert!(!v.exige_usuario, "reler o processo e passo da tela");
}

#[test]
fn corpo_de_outro_servico_nao_vira_fato() {
    // Sem `gateway_url` não é o health de um gateway GarraIA: mesmo que traga
    // `version`, nada aqui é fato desta instalação.
    let outro = r#"{"status":"healthy","version":"0.6.0","instalacao_id":"7c1e0f4a-2b3d-4c5e-8f60-112233445566"}"#;
    assert_eq!(observado_do_health(outro), Observado::default());
    let v = vista_do_health(&esperado(), outro, None);
    assert_eq!(v.acao, AcaoVista::IniciarServico);
    assert_eq!(v.recusa.as_deref(), Some("sem_resposta"));
}

#[test]
fn corpo_que_nao_e_json_nao_vira_fato() {
    assert_eq!(observado_do_health("<html>ok</html>"), Observado::default());
    assert_eq!(observado_do_health(""), Observado::default());
}

#[test]
fn versao_fora_do_alfabeto_nao_vira_fato() {
    let corpo = health("0.6.0 com espaço", Some(ID_ESPERADO));
    let observado = observado_do_health(&corpo);
    assert_eq!(observado.versao, None);
    assert_eq!(observado.id.as_deref(), Some(ID_ESPERADO));
    let v = vista_do_health(&esperado(), &corpo, None);
    assert_eq!(v.recusa.as_deref(), Some("versao_nao_relatada"));
    assert!(!v.terminal);
}

#[test]
fn identidade_malformada_e_tratada_como_ausente() {
    for id in ["x/y", "../outra", "-comeca-com-hifen", "com espaço", ""] {
        let observado = observado_do_health(&health("0.6.0", Some(id)));
        assert_eq!(observado.id, None, "id invalido nao pode virar fato: {id}");
    }
}

#[test]
fn identidade_que_nao_e_string_e_tratada_como_ausente() {
    let corpo = r#"{"status":"healthy","version":"0.6.0","gateway_url":"http://127.0.0.1:3888","instalacao_id":12345}"#;
    let observado = observado_do_health(corpo);
    assert_eq!(observado.versao.as_deref(), Some("0.6.0"));
    assert_eq!(observado.id, None);
}

#[test]
fn outra_instalacao_confirmada_pede_correcao_e_nao_rollback() {
    let outra = "9b8c7d6e-5f40-4a1b-8c2d-0e1f2a3b4c5d";
    let v = vista_do_health(&esperado(), &health("0.6.0", Some(outra)), None);
    assert_eq!(v.acao, AcaoVista::CorrigirInstancia);
    assert_eq!(v.recusa.as_deref(), Some("instancia_divergente"));
    assert!(v.exige_usuario, "processo alheio nao e parado pela tela");
}

#[test]
fn versao_anterior_no_ar_pede_reinicio() {
    let v = vista_do_health(
        &esperado(),
        &health("0.5.4", Some(ID_ESPERADO)),
        Some("0.5.4"),
    );
    assert_eq!(v.acao, AcaoVista::Reiniciar);
    assert_eq!(v.recusa.as_deref(), Some("versao_divergente"));
    assert!(!v.terminal);
    assert!(
        !v.exige_usuario,
        "reiniciar o proprio servico e passo da tela"
    );
}
