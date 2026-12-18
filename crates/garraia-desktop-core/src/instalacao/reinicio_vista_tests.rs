//! Testes da vista da retomada (#2085, S02).

use super::conferencia_execucao::{Esperado, Observado};
use super::reinicio_vista::{AcaoVista, vista};

fn esperado() -> Esperado {
    Esperado {
        id: "7c1e0f4a-2b3d-4c5e-8f60-112233445566".to_owned(),
        versao: "0.6.0".to_owned(),
    }
}

fn observado(versao: Option<&str>, id: Option<&str>) -> Observado {
    Observado {
        versao: versao.map(str::to_owned),
        id: id.map(str::to_owned),
    }
}

#[test]
fn confirmada_encerra_a_retomada() {
    let v = vista(
        &esperado(),
        &observado(Some("0.6.0"), Some(&esperado().id)),
        None,
    );
    assert_eq!(v.acao, AcaoVista::Concluida);
    assert!(v.terminal, "confirmacao encerra a jornada");
    assert!(!v.exige_usuario, "confirmacao nao pede decisao humana");
    assert_eq!(v.recusa, None);
}

#[test]
fn sem_resposta_manda_iniciar_o_servico_e_nao_reiniciar() {
    let v = vista(&esperado(), &observado(None, None), None);
    assert_eq!(v.acao, AcaoVista::IniciarServico);
    assert_eq!(v.recusa.as_deref(), Some("sem_resposta"));
    assert!(!v.terminal);
    assert!(!v.exige_usuario, "iniciar servico e passo da tela");
}

#[test]
fn versao_anterior_no_ar_pede_reinicio() {
    let v = vista(
        &esperado(),
        &observado(Some("0.5.4"), Some(&esperado().id)),
        Some("0.5.4"),
    );
    assert_eq!(v.acao, AcaoVista::Reiniciar);
    assert!(!v.terminal);
    assert!(
        !v.exige_usuario,
        "reiniciar o proprio servico nao pede decisao humana"
    );
}

#[test]
fn versao_a_frente_vira_correcao_do_registro_com_decisao_humana() {
    let v = vista(
        &esperado(),
        &observado(Some("0.7.1"), Some(&esperado().id)),
        None,
    );
    assert_eq!(v.acao, AcaoVista::CorrigirRegistro);
    assert!(
        v.exige_usuario,
        "registro que nao descreve o disco exige o dono"
    );
    assert!(!v.terminal);
}

#[test]
fn instancia_alheia_nunca_autoriza_parar_processo() {
    let v = vista(
        &esperado(),
        &observado(Some("0.6.0"), Some("0f0f0f0f-1111-2222-3333-444455556666")),
        None,
    );
    assert_eq!(v.acao, AcaoVista::CorrigirInstancia);
    assert!(v.exige_usuario);
    assert_ne!(v.acao, AcaoVista::Reiniciar);
    assert!(!v.terminal);
}

#[test]
fn fato_pela_metade_pede_releitura_do_processo() {
    let v = vista(&esperado(), &observado(Some("0.6.0"), None), None);
    assert_eq!(v.acao, AcaoVista::LerProcessoVivo);
    assert_eq!(v.recusa.as_deref(), Some("identidade_nao_relatada"));
    assert!(!v.terminal);
    assert!(!v.exige_usuario);
}

#[test]
fn detalhe_carrega_o_motivo_da_recusa() {
    let v = vista(
        &esperado(),
        &observado(Some("0.5.4"), Some(&esperado().id)),
        None,
    );
    let detalhe = v.detalhe.to_lowercase();
    assert!(
        detalhe.contains("0.5.4") && detalhe.contains("0.6.0"),
        "a tela precisa das duas versoes no texto, veio: {}",
        v.detalhe
    );
}

#[test]
fn so_a_confirmacao_e_terminal() {
    let casos = [
        (observado(Some("0.6.0"), Some(&esperado().id)), None),
        (observado(None, None), None),
        (
            observado(Some("0.5.4"), Some(&esperado().id)),
            Some("0.5.4"),
        ),
        (observado(Some("0.7.1"), Some(&esperado().id)), None),
        (
            observado(Some("0.6.0"), Some("0f0f0f0f-1111-2222-3333-444455556666")),
            None,
        ),
        (observado(Some("0.6.0"), None), None),
    ];
    for (obs, anterior) in casos {
        let v = vista(&esperado(), &obs, anterior);
        let esperado_terminal = v.acao == AcaoVista::Concluida;
        assert_eq!(v.terminal, esperado_terminal, "acao {:?}", v.acao);
    }
}

#[test]
fn vista_atravessa_a_ipc() {
    let v = vista(
        &esperado(),
        &observado(Some("0.5.4"), Some(&esperado().id)),
        None,
    );
    let json = serde_json::to_string(&v).expect("vista serializa");
    let volta: super::reinicio_vista::Vista = serde_json::from_str(&json).expect("vista volta");
    assert_eq!(volta, v);
    assert!(
        json.contains("\"reiniciar\""),
        "codigo estavel na IPC, veio: {json}"
    );
}
