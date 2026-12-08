use super::nuvem::{Autorizacao, Conexao, ErroNuvem, Estado};

const BASE: &str = "https://garra.cloud";
const STATE: &str = "st-abc123";
const DESAFIO: &str = "challenge-de-prova";
const AGORA: u64 = 1_800_000_000;

fn iniciada() -> Conexao {
    Conexao::iniciar(BASE, STATE, DESAFIO, AGORA).expect("inicio valido")
}

fn autorizacao() -> Autorizacao {
    Autorizacao {
        conta: "conta@teste.invalid".to_string(),
        instancia: "inst-01".to_string(),
        modelos: vec!["garra-cloud-mini".to_string()],
    }
}

#[test]
fn inicio_exige_https_e_material_de_correlacao() {
    let erro = Conexao::iniciar("http://garra.cloud", STATE, DESAFIO, AGORA).unwrap_err();
    assert_eq!(erro, ErroNuvem::UrlInsegura);
    assert_eq!(
        Conexao::iniciar(BASE, "", DESAFIO, AGORA).unwrap_err(),
        ErroNuvem::MaterialVazio
    );
    assert_eq!(
        Conexao::iniciar(BASE, STATE, "", AGORA).unwrap_err(),
        ErroNuvem::MaterialVazio
    );
    assert_eq!(iniciada().estado(), Estado::Iniciada);
}

#[test]
fn url_de_autorizacao_leva_state_e_desafio_sem_credencial() {
    let c = iniciada();
    let url = c.url_autorizacao();
    assert!(url.starts_with("https://garra.cloud/"), "url: {url}");
    assert!(url.contains("state=st-abc123"));
    assert!(url.contains("code_challenge=challenge-de-prova"));
    for proibido in ["token", "secret", "api_key", "password"] {
        assert!(!url.contains(proibido), "url nao pode conter {proibido}");
    }
    assert_eq!(c.expira_em(), AGORA + 600);
}

#[test]
fn retorno_com_state_divergente_nao_avanca() {
    let mut c = iniciada();
    let erro = c
        .retorno("code=uma-vez&state=outro", AGORA + 10)
        .unwrap_err();
    assert_eq!(erro, ErroNuvem::StateDivergente);
    assert_eq!(c.estado(), Estado::Iniciada);
}

#[test]
fn retorno_sem_codigo_e_credencial_na_url_sao_recusados() {
    let mut c = iniciada();
    assert_eq!(
        c.retorno("state=st-abc123", AGORA + 10).unwrap_err(),
        ErroNuvem::CodigoAusente
    );
    assert_eq!(c.estado(), Estado::Iniciada);

    let mut c = iniciada();
    assert_eq!(
        c.retorno("code=x&state=st-abc123&access_token=abc", AGORA + 10)
            .unwrap_err(),
        ErroNuvem::CredencialNaUrl
    );
    assert_eq!(c.estado(), Estado::Iniciada, "url contaminada nao conecta");
}

#[test]
fn retorno_duplicado_e_replay() {
    let mut c = iniciada();
    c.retorno("code=uma-vez&state=st-abc123", AGORA + 10)
        .expect("primeiro retorno");
    assert_eq!(
        c.retorno("code=uma-vez&state=st-abc123", AGORA + 11)
            .unwrap_err(),
        ErroNuvem::Replay
    );
    assert_ne!(c.estado(), Estado::Conectada, "replay nao reconecta");
}

#[test]
fn retorno_depois_do_prazo_expira_e_nao_cancela() {
    let mut c = iniciada();
    let erro = c
        .retorno("code=uma-vez&state=st-abc123", AGORA + 601)
        .unwrap_err();
    assert_eq!(erro, ErroNuvem::Expirado);
    assert_eq!(c.estado(), Estado::Expirada);

    let mut c = iniciada();
    c.cancelar();
    assert_eq!(c.estado(), Estado::Cancelada);
    assert_ne!(
        Estado::Expirada,
        Estado::Cancelada,
        "estados distintos para o usuario"
    );
}

#[test]
fn sessao_so_conecta_apos_vinculo_e_prova_no_mesmo_modelo() {
    let mut c = iniciada();
    c.retorno("code=uma-vez&state=st-abc123", AGORA + 10)
        .expect("retorno valido");
    assert_eq!(c.estado(), Estado::AguardandoConta);
    assert!(!c.testar_sessao("garra-cloud-mini", "inst-01"));
    assert_eq!(c.estado(), Estado::AguardandoConta, "sem prova nao conecta");

    c.vincular(autorizacao());
    assert!(
        !c.testar_sessao("outro-modelo", "inst-01"),
        "modelo diferente"
    );
    assert!(
        !c.testar_sessao("garra-cloud-mini", "inst-02"),
        "instancia errada"
    );
    assert_eq!(c.estado(), Estado::AguardandoConta);

    assert!(c.testar_sessao("garra-cloud-mini", "inst-01"));
    assert_eq!(c.estado(), Estado::Conectada);
    assert_eq!(c.conta(), Some("conta@teste.invalid"));
}

#[test]
fn renovar_preserva_conexao_e_prazo_novo() {
    let mut c = iniciada();
    c.retorno("code=uma-vez&state=st-abc123", AGORA + 10)
        .unwrap();
    c.vincular(autorizacao());
    assert!(c.testar_sessao("garra-cloud-mini", "inst-01"));

    c.renovar(AGORA + 500).expect("renovacao valida");
    assert_eq!(c.estado(), Estado::Conectada);
    assert_eq!(c.expira_em(), AGORA + 500 + 600);

    let erro = c.renovar(AGORA + 500 + 601).unwrap_err();
    assert_eq!(erro, ErroNuvem::Expirado);
    assert_eq!(c.estado(), Estado::Expirada);
}

#[test]
fn desconectar_limpa_conta_e_permite_nova_conexao() {
    let mut c = iniciada();
    c.retorno("code=uma-vez&state=st-abc123", AGORA + 10)
        .unwrap();
    c.vincular(autorizacao());
    assert!(c.testar_sessao("garra-cloud-mini", "inst-01"));

    c.desconectar();
    assert_eq!(c.estado(), Estado::Desconectado);
    assert_eq!(c.conta(), None);

    let mut c = iniciada();
    c.indisponivel();
    assert_eq!(c.estado(), Estado::Indisponivel);
    assert_ne!(Estado::Indisponivel, Estado::Desconectado);
}

#[test]
fn desconectar_nao_autoriza_uso_de_sessao_antiga() {
    let mut c = iniciada();
    c.retorno("code=uma-vez&state=st-abc123", AGORA + 10)
        .unwrap();
    c.vincular(autorizacao());
    assert!(c.testar_sessao("garra-cloud-mini", "inst-01"));
    c.desconectar();

    assert!(!c.testar_sessao("garra-cloud-mini", "inst-01"));
    assert_eq!(c.estado(), Estado::Desconectado);
}
