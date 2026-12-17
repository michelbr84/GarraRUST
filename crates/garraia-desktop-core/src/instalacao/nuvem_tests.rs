use super::nuvem::{Autorizacao, CONTRATO, Conexao, ErroNuvem, Estado, HOST_NUVEM};

const BASE: &str = "https://garra.cloud";
const STATE: &str = "st-abc123";
const DESAFIO: &str = "challenge-de-prova";
const AGORA: u64 = 1_800_000_000;

fn iniciada() -> Conexao {
    Conexao::iniciar(BASE, STATE, DESAFIO, AGORA).expect("inicio valido")
}

fn autorizacao_de_contrato(contrato: u32) -> Autorizacao {
    Autorizacao {
        contrato,
        conta: "conta@teste.invalid".to_string(),
        instancia: "inst-01".to_string(),
        modelos: vec!["garra-cloud-mini".to_string()],
    }
}

fn autorizacao() -> Autorizacao {
    autorizacao_de_contrato(CONTRATO)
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
fn url_de_autorizacao_declara_a_versao_do_contrato() {
    // O pedido diz ao serviço qual contrato este cliente fala. Sem isso o
    // servidor não tem como recusar um cliente antigo antes de emitir código.
    let url = iniciada().url_autorizacao();
    assert!(
        url.contains(&format!("client_contract={CONTRATO}")),
        "url sem a versao do contrato: {url}"
    );
    assert_eq!(
        CONTRATO, 1,
        "mudar o contrato exige versao nova (o cliente antigo continua mandando a antiga)"
    );
}

#[test]
fn autorizacao_de_contrato_mais_novo_nao_conecta() {
    let mut c = iniciada();
    c.retorno("code=uma-vez&state=st-abc123", AGORA + 10)
        .expect("retorno valido");
    let erro = c
        .vincular(autorizacao_de_contrato(CONTRATO + 1))
        .unwrap_err();
    assert_eq!(
        erro,
        ErroNuvem::ContratoIncompativel {
            cliente: CONTRATO,
            servico: CONTRATO + 1
        }
    );
    assert_eq!(c.estado(), Estado::Incompativel);
    assert!(
        !c.testar_sessao("garra-cloud-mini", "inst-01"),
        "contrato incompativel nao prova sessao"
    );
    assert_eq!(
        c.conta(),
        None,
        "conta de contrato recusado nao fica vinculada"
    );
}

#[test]
fn autorizacao_de_contrato_antigo_tambem_e_recusada() {
    let mut c = iniciada();
    c.retorno("code=uma-vez&state=st-abc123", AGORA + 10)
        .expect("retorno valido");
    let erro = c
        .vincular(autorizacao_de_contrato(CONTRATO - 1))
        .unwrap_err();
    assert_eq!(
        erro,
        ErroNuvem::ContratoIncompativel {
            cliente: CONTRATO,
            servico: CONTRATO - 1
        }
    );
    assert_eq!(c.estado(), Estado::Incompativel);
}

#[test]
fn estado_incompativel_nao_se_confunde_com_cancelado_ou_expirado() {
    // A tela precisa dizer "atualize o aplicativo" e não "cancelou" ou
    // "expirou": são causas diferentes para o usuário.
    assert_ne!(Estado::Incompativel, Estado::Cancelada);
    assert_ne!(Estado::Incompativel, Estado::Expirada);
    assert_ne!(Estado::Incompativel, Estado::Indisponivel);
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

    c.vincular(autorizacao()).expect("contrato compativel");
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
    c.vincular(autorizacao()).expect("contrato compativel");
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
    c.vincular(autorizacao()).expect("contrato compativel");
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
    c.vincular(autorizacao()).expect("contrato compativel");
    assert!(c.testar_sessao("garra-cloud-mini", "inst-01"));
    c.desconectar();

    assert!(!c.testar_sessao("garra-cloud-mini", "inst-01"));
    assert_eq!(c.estado(), Estado::Desconectado);
}

#[test]
fn retorno_fora_da_etapa_iniciada_nao_ressuscita_o_fluxo() {
    // Cancelado, indisponivel e desconectado nao voltam a andar com um
    // callback atrasado: so um pedido novo abre outra autorizacao.
    let transicoes: [fn(&mut Conexao); 3] = [
        Conexao::cancelar,
        Conexao::indisponivel,
        Conexao::desconectar,
    ];
    for transicao in transicoes {
        let mut c = iniciada();
        transicao(&mut c);
        let antes = c.estado();
        let erro = c
            .retorno("code=uma-vez&state=st-abc123", AGORA + 10)
            .unwrap_err();
        assert_eq!(erro, ErroNuvem::EtapaInvalida);
        assert_eq!(c.estado(), antes);
        c.vincular(autorizacao()).expect("contrato compativel");
        assert!(!c.testar_sessao("garra-cloud-mini", "inst-01"));
    }
}

#[test]
fn expiracao_e_irreversivel_mesmo_com_relogio_recuando() {
    let mut c = iniciada();
    let consulta = "code=uma-vez&state=st-abc123";
    assert_eq!(
        c.retorno(consulta, AGORA + 601).unwrap_err(),
        ErroNuvem::Expirado
    );
    // Ajuste de NTP ou volta de suspensao: o relogio recua para dentro do prazo.
    assert_eq!(
        c.retorno(consulta, AGORA + 10).unwrap_err(),
        ErroNuvem::Expirado
    );
    assert_eq!(c.estado(), Estado::Expirada);
}

#[test]
fn base_com_userinfo_consulta_ou_fragmento_e_recusada() {
    for base in [
        "https://garra.cloud@evil.example",
        "https://usuario:senha@garra.cloud",
        "https:///caminho",
        "https://garra.cloud#f",
        "https://garra.cloud/?x=1",
        "https://garra.cloud /x",
        "https://garra.cloud\n",
    ] {
        assert_eq!(
            Conexao::iniciar(base, STATE, DESAFIO, AGORA).unwrap_err(),
            ErroNuvem::UrlInsegura,
            "base: {base:?}"
        );
    }
    assert!(Conexao::iniciar("https://garra.cloud/api/", STATE, DESAFIO, AGORA).is_ok());
}

#[test]
fn state_e_desafio_fora_do_alfabeto_de_url_sao_recusados() {
    // Interpolados sem encoding na URL: um `&` injetaria parametro no pedido.
    for ruim in ["st&scope=admin", "st abc", "st=1", "st#x", "st%26", "çã"] {
        assert_eq!(
            Conexao::iniciar(BASE, ruim, DESAFIO, AGORA).unwrap_err(),
            ErroNuvem::MaterialInvalido,
            "state: {ruim:?}"
        );
        assert_eq!(
            Conexao::iniciar(BASE, STATE, ruim, AGORA).unwrap_err(),
            ErroNuvem::MaterialInvalido,
            "desafio: {ruim:?}"
        );
    }
    assert!(Conexao::iniciar(BASE, "aZ09-._~", "aZ09-._~", AGORA).is_ok());
}

#[test]
fn prazo_satura_em_vez_de_estourar() {
    let mut c = Conexao::iniciar(BASE, STATE, DESAFIO, u64::MAX - 5).expect("inicio");
    assert_eq!(c.expira_em(), u64::MAX);
    c.retorno("code=uma-vez&state=st-abc123", u64::MAX - 1)
        .expect("retorno");
    c.vincular(autorizacao()).expect("contrato compativel");
    assert!(c.testar_sessao("garra-cloud-mini", "inst-01"));
    c.renovar(u64::MAX - 1).expect("renova");
    assert_eq!(c.expira_em(), u64::MAX);
}

#[test]
fn debug_nao_expoe_state_desafio_nem_conta() {
    let mut c = iniciada();
    c.retorno("code=uma-vez&state=st-abc123", AGORA + 10)
        .expect("retorno");
    c.vincular(autorizacao()).expect("contrato compativel");
    let texto = format!("{c:?} {:?}", autorizacao());
    for segredo in [STATE, DESAFIO, "conta@teste.invalid"] {
        assert!(!texto.contains(segredo), "Debug vazou {segredo}: {texto}");
    }
}

/// A URL termina num processo do sistema que abre o navegador; metacaractere
/// de shell ou não-ASCII na base não tem uso legítimo e é recusado.
#[test]
fn base_com_metacaractere_de_shell_e_recusada() {
    for base in [
        "https://h.invalid/a&calc",
        "https://h.invalid/a|calc",
        "https://h.invalid/a^b",
        "https://h.invalid/<x>",
        "https://h.invalid/\"x",
        "https://h.invalid/'x",
        "https://h.invalid/`x`",
        "https://h.invalid/%PATH%",
        "https://garrа.cloud",
    ] {
        assert_eq!(
            Conexao::iniciar(base, STATE, DESAFIO, AGORA).unwrap_err(),
            ErroNuvem::UrlInsegura,
            "base: {base:?}"
        );
    }
    assert!(Conexao::iniciar("https://api.garra.cloud/v1", STATE, DESAFIO, AGORA).is_ok());
}

/// A base só pode apontar para o Garra Cloud: o apex `garra.cloud` ou um
/// subdomínio `*.garra.cloud` (ASCII, sem distinção de caixa). Sem essa
/// allowlist fechada, um script na webview levava o `state`/`challenge` e o
/// `redirect_uri` loopback para um host de terceiro (#2267).
#[test]
fn base_so_aceita_garra_cloud_e_subdominios() {
    assert_eq!(HOST_NUVEM, "garra.cloud");
    for base in [
        "https://garra.cloud",
        "https://garra.cloud/api/v1",
        "https://api.garra.cloud",
        "https://a.b.garra.cloud/x",
        "https://GARRA.CLOUD",
        "https://Api.Garra.Cloud",
    ] {
        assert!(
            Conexao::iniciar(base, STATE, DESAFIO, AGORA).is_ok(),
            "base do Garra Cloud deveria passar: {base:?}"
        );
    }
    for base in [
        "https://garra.cloud.evil.example",
        "https://evilgarra.cloud",
        "https://notgarra.cloud",
        "https://garra.cloud:443",
        "https://cloud.garra.invalid",
        "https://127.0.0.1",
        "https://127.0.0.1/api",
        "https://[::1]",
        "https://",
        // Rótulo vazio ou malformado no subdomínio: nunca é host do serviço.
        "https://.garra.cloud",
        "https://..garra.cloud",
        "https://a..garra.cloud",
        "https://-a.garra.cloud",
        "https://a-.garra.cloud",
        "https://a_b.garra.cloud",
        "https://garra.cloud.",
    ] {
        assert_eq!(
            Conexao::iniciar(base, STATE, DESAFIO, AGORA).unwrap_err(),
            ErroNuvem::UrlInsegura,
            "host fora da allowlist deveria recusar: {base:?}"
        );
    }
}
