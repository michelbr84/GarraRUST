//! #2090 (última milha): o retorno aceito entra na sessão que a tela desenha
//! e cada falha do fluxo chega com estado próprio — nunca como "conectado".
//!
//! A casca Tauri abre o navegador e empresta o relógio; a ordem (porta antes
//! da URL, retorno antes de consumir, falha em vez de conexão parcial) mora
//! aqui, onde os gates normais rodam.

use std::io::Write;
use std::net::TcpStream;
use std::time::Duration;

use super::callback::ErroCallback;
use super::nuvem::{Conexao, Estado};
use super::nuvem_fluxo::{ErroFluxo, preparar};
use super::nuvem_login::{abrir_no_navegador, aguardar, entrar, vista_de_erro_fluxo};
use super::nuvem_sessao::Sessao;
use super::oauth::ErroOauth;

const BASE: &str = "https://garra.cloud";
const STATE: &str = "estado-de-teste-123";
const VERIFIER: &str = "verifier-de-teste-0123456789-abcdefghijklmnop";

fn agora_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn navegador_volta(porta: u16, query: &str) {
    let mut fluxo = TcpStream::connect(("127.0.0.1", porta)).expect("conectar na porta do retorno");
    let pedido = format!("GET /callback?{query} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
    fluxo.write_all(pedido.as_bytes()).expect("enviar pedido");
}

#[test]
fn retorno_aceito_entra_na_sessao_como_aguardando_conta() {
    let fluxo = preparar(BASE, STATE, VERIFIER, agora_unix()).expect("fluxo preparado");
    let porta = fluxo.porta();
    let espera =
        std::thread::spawn(move || navegador_volta(porta, &format!("code=abc123&state={STATE}")));

    let mut sessao = Sessao::nova();
    let vista = entrar(fluxo, &mut sessao, Duration::from_secs(5)).expect("retorno aceito");
    espera.join().expect("thread do navegador");

    assert_eq!(vista.codigo, "aguardando_conta", "vista: {vista:?}");
    assert!(!vista.conectada(), "login sozinho nao e conexao");
    assert_eq!(sessao.vista().codigo, "aguardando_conta");
}

#[test]
fn state_divergente_chega_a_tela_e_a_sessao_nao_conecta() {
    let fluxo = preparar(BASE, STATE, VERIFIER, agora_unix()).expect("fluxo preparado");
    let porta = fluxo.porta();
    let espera = std::thread::spawn(move || navegador_volta(porta, "code=abc123&state=outro"));

    let mut sessao = Sessao::nova();
    let erro = entrar(fluxo, &mut sessao, Duration::from_secs(5)).expect_err("retorno recusado");
    espera.join().expect("thread do navegador");

    assert_eq!(erro.codigo, "state_divergente", "vista: {erro:?}");
    assert_eq!(erro.acao, Some("recomecar"));
    assert_eq!(
        sessao.vista().codigo,
        "desconectado",
        "sessao nao pode conectar"
    );
}

#[test]
fn sem_retorno_no_prazo_vira_expirado_com_recomecar() {
    let fluxo = preparar(BASE, STATE, VERIFIER, agora_unix()).expect("fluxo preparado");
    let mut sessao = Sessao::nova();

    let erro = entrar(fluxo, &mut sessao, Duration::from_millis(150)).expect_err("sem retorno");

    assert_eq!(erro.codigo, "expirado", "vista: {erro:?}");
    assert_eq!(erro.acao, Some("recomecar"));
    assert_eq!(sessao.vista().codigo, "desconectado");
}

/// A porta de retorno é local (`127.0.0.1:0`): se ela não abre, o problema é
/// deste computador, não do Garra Cloud. Mandar a pessoa "esperar o serviço"
/// seria a mesma confusão que `nuvem_vista` existe para evitar.
#[test]
fn porta_local_indisponivel_nao_culpa_o_servico() {
    let vista = vista_de_erro_fluxo(&ErroFluxo::Porta(ErroCallback::SemRetorno));
    assert_ne!(vista.estado, Estado::Indisponivel);
    assert_eq!(vista.codigo, "porta_local_indisponivel");
    assert_eq!(vista.acao, Some("tentar_de_novo"));
    assert!(
        !vista.mensagem.contains("Garra Cloud está indisponível"),
        "mensagem culpa o servico: {}",
        vista.mensagem
    );
    assert!(
        vista.mensagem.contains("neste computador"),
        "mensagem precisa apontar o computador: {}",
        vista.mensagem
    );
}

#[test]
fn verifier_recusado_vira_pedido_invalido_e_nao_culpa_o_servico() {
    let vista = vista_de_erro_fluxo(&ErroFluxo::Verifier(ErroOauth::VerifierInvalido));
    assert_eq!(vista.codigo, "pedido_invalido", "vista: {vista:?}");
    assert_eq!(vista.acao, Some("recomecar"));
    assert_ne!(vista.estado, Estado::Indisponivel);
}

#[test]
fn adotar_substitui_a_conexao_anterior_sem_conectar() {
    let primeira =
        Conexao::iniciar(BASE, STATE, "desafio", agora_unix()).expect("primeira conexao");
    let segunda =
        Conexao::iniciar(BASE, "outro-estado-123", "desafio", agora_unix()).expect("segunda");

    let mut sessao = Sessao::nova();
    let vista = sessao.adotar(primeira).expect("pedido em andamento adota");
    assert_eq!(vista.codigo, "aguardando_navegador");
    let vista = sessao.adotar(segunda).expect("pedido em andamento adota");
    assert_eq!(vista.codigo, "aguardando_navegador");
    assert!(
        !vista.conectada(),
        "adotar pedido em andamento nunca conecta"
    );
}

#[test]
fn aguardar_devolve_a_conexao_para_a_casca_adotar_depois() {
    let fluxo = preparar(BASE, STATE, VERIFIER, agora_unix()).expect("fluxo preparado");
    let porta = fluxo.porta();
    let espera =
        std::thread::spawn(move || navegador_volta(porta, &format!("code=abc123&state={STATE}")));

    // A casca espera fora do mutex da sessao; so depois adota.
    let conexao = aguardar(fluxo, Duration::from_secs(5)).expect("retorno aceito");
    espera.join().expect("thread do navegador");

    assert_eq!(conexao.estado(), Estado::AguardandoConta);
    let mut sessao = Sessao::nova();
    assert_eq!(
        sessao
            .adotar(conexao)
            .expect("aguardando conta adota")
            .codigo,
        "aguardando_conta"
    );
}

#[test]
fn abrir_no_navegador_espera_o_retorno_pelo_socket_real() {
    let fluxo = preparar(BASE, STATE, VERIFIER, agora_unix()).expect("fluxo preparado");
    let abrir = |url: &str| -> std::io::Result<()> {
        let porta: u16 = url
            .split("127.0.0.1%3A")
            .nth(1)
            .and_then(|resto| resto.split("%2F").next())
            .and_then(|p| p.parse().ok())
            .expect("url com retorno loopback");
        navegador_volta(porta, &format!("code=abc123&state={STATE}"));
        Ok(())
    };

    let conexao = abrir_no_navegador(
        fluxo,
        abrir,
        |_| panic!("navegador abriu"),
        Duration::from_secs(5),
    )
    .expect("retorno aceito");

    assert_eq!(conexao.estado(), Estado::AguardandoConta);
}

/// Navegador que não abre: a sessão mostra o link e o login continua. Quem abre
/// o link à mão volta para a mesma porta e o retorno é adotado — antes o fluxo
/// era solto junto com a porta, e o link mostrado não levava a lugar nenhum.
#[test]
fn navegador_que_nao_abre_mostra_o_link_e_o_retorno_a_mao_e_aceito() {
    let mut sessao = Sessao::nova();
    let reserva = sessao.reservar_login();
    let fluxo = preparar(BASE, STATE, VERIFIER, agora_unix()).expect("fluxo preparado");
    let porta = fluxo.porta();
    let url = fluxo.url().to_string();
    let abrir = |_: &str| -> std::io::Result<()> {
        Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "sem gerenciador de janelas",
        ))
    };
    let mut na_tela = None;

    let conexao = abrir_no_navegador(
        fluxo,
        abrir,
        |vista| {
            sessao.oferecer_link(reserva, vista);
            na_tela = Some(sessao.vista());
            navegador_volta(porta, &format!("code=abc123&state={STATE}"));
        },
        Duration::from_secs(5),
    )
    .expect("retorno do link aberto a mao");

    let vista = na_tela.expect("vista durante a espera");
    assert_eq!(vista.codigo, "navegador_indisponivel", "vista: {vista:?}");
    assert_eq!(vista.acao, Some("abrir_link"));
    assert!(!vista.conectada());
    assert_eq!(vista.url_abrir.as_deref(), Some(url.as_str()));
    assert!(url.starts_with("https://"), "url: {url}");
    assert!(url.contains(&format!("state={STATE}")), "url: {url}");
    assert!(url.contains("code_challenge="), "url: {url}");
    // Só o desafio vai para a URL; o verifier do PKCE continua no core.
    assert!(!url.contains(VERIFIER), "verifier vazou na url: {url}");
    // O `state` correlaciona o pedido: vai para a tela, não para o log.
    assert!(!format!("{vista:?}").contains(STATE), "state no Debug");

    let vista = sessao
        .adotar_reservado(reserva, conexao)
        .expect("reserva valida");
    assert_eq!(vista.codigo, "aguardando_conta");
    assert!(sessao.vista().url_abrir.is_none(), "link sobrou na sessao");
}

/// O link é do login que está esperando: cancelar, falhar ou começar outro o
/// tira da tela, e um aviso atrasado do pedido antigo não o traz de volta.
#[test]
fn link_a_mao_some_com_o_login_que_o_criou() {
    let link = || {
        let mut vista = vista_de_erro_fluxo(&ErroFluxo::Navegador(std::io::Error::other("x")));
        vista.url_abrir = Some("https://garra.cloud/oauth/authorize?state=velho".into());
        vista
    };
    let mut sessao = Sessao::nova();
    let antiga = sessao.reservar_login();
    sessao.oferecer_link(antiga, link());
    assert!(sessao.vista().url_abrir.is_some());

    let nova = sessao.reservar_login();
    assert_eq!(sessao.vista().codigo, "aguardando_navegador");
    sessao.oferecer_link(antiga, link());
    assert_eq!(sessao.vista().codigo, "aguardando_navegador");

    sessao.oferecer_link(nova, link());
    sessao.liberar_reserva(nova);
    assert_eq!(sessao.vista().codigo, "desconectado");

    let reserva = sessao.reservar_login();
    sessao.oferecer_link(reserva, link());
    sessao.cancelar();
    assert_eq!(sessao.vista().codigo, "cancelada");
    assert!(sessao.vista().url_abrir.is_none());
}

/// Vista que não é a falha do navegador não carrega link nenhum: o campo é
/// exclusivo da ação `abrir_link`, e nenhuma outra falha ganha URL de login.
#[test]
fn outras_falhas_do_fluxo_nao_carregam_link() {
    let porta = vista_de_erro_fluxo(&ErroFluxo::Porta(ErroCallback::Abrir(
        std::io::Error::other("porta"),
    )));
    assert!(porta.url_abrir.is_none(), "vista: {porta:?}");
    let sem_retorno = vista_de_erro_fluxo(&ErroFluxo::SemRetorno(ErroCallback::SemRetorno));
    assert!(sem_retorno.url_abrir.is_none(), "vista: {sem_retorno:?}");
}

/// Cancelar durante a espera do navegador (fora da trava) vence: o retorno
/// que chega depois não é adotado e a sessão continua onde o usuário a deixou.
#[test]
fn cancelar_durante_a_espera_descarta_o_retorno() {
    let mut sessao = Sessao::nova();
    let reserva = sessao.reservar_login();
    let fluxo = preparar(BASE, STATE, VERIFIER, agora_unix()).expect("fluxo preparado");
    let porta = fluxo.porta();
    let espera = std::thread::spawn(move || aguardar(fluxo, Duration::from_secs(5)));
    sessao.cancelar();
    navegador_volta(porta, &format!("code=codigo-1&state={STATE}"));
    let conexao = espera
        .join()
        .expect("thread")
        .expect("retorno aceito pelo fluxo");
    let vista = sessao
        .adotar_reservado(reserva, conexao)
        .expect_err("reserva cancelada nao adota");
    assert_eq!(vista.estado, Estado::Cancelada, "vista: {vista:?}");
    assert_eq!(sessao.vista().estado, Estado::Cancelada);
}

/// Enquanto o navegador não volta, a tela que reabre o estado vê o login em
/// andamento — não "desconectado" com ação de conectar de novo.
#[test]
fn login_reservado_aparece_como_aguardando_navegador() {
    let mut sessao = Sessao::nova();
    let _reserva = sessao.reservar_login();
    let vista = sessao.vista();
    assert_eq!(vista.estado, Estado::Iniciada, "vista: {vista:?}");
    assert_eq!(vista.codigo, "aguardando_navegador");
}

/// Cancelar um login que ainda espera o navegador é "cancelada", com a ação
/// de recomeçar — não "desconectado", como se nada tivesse sido pedido.
#[test]
fn cancelar_login_em_espera_vira_cancelada() {
    let mut sessao = Sessao::nova();
    let _reserva = sessao.reservar_login();
    let vista = sessao.cancelar();
    assert_eq!(vista.estado, Estado::Cancelada, "vista: {vista:?}");
    assert_eq!(vista.codigo, "cancelada");
    assert_eq!(vista.acao, Some("recomecar"));
}

/// Login que falhou (prazo, navegador, porta) devolve a reserva: a sessão
/// volta ao que era, sem ficar "aguardando navegador" para sempre.
#[test]
fn reserva_liberada_apos_falha_volta_ao_estado_anterior() {
    let mut sessao = Sessao::nova();
    let reserva = sessao.reservar_login();
    sessao.liberar_reserva(reserva);
    assert_eq!(sessao.vista().codigo, "desconectado");
}

/// Liberar uma reserva vencida não apaga o login mais novo em andamento.
#[test]
fn liberar_reserva_antiga_nao_toca_no_login_novo() {
    let mut sessao = Sessao::nova();
    let antiga = sessao.reservar_login();
    let _nova = sessao.reservar_login();
    sessao.liberar_reserva(antiga);
    assert_eq!(sessao.vista().codigo, "aguardando_navegador");
}

/// Sem cancelar no meio, a reserva vale e o retorno entra como antes.
#[test]
fn reserva_valida_adota_o_retorno() {
    let mut sessao = Sessao::nova();
    let reserva = sessao.reservar_login();
    let fluxo = preparar(BASE, STATE, VERIFIER, agora_unix()).expect("fluxo preparado");
    let porta = fluxo.porta();
    let espera = std::thread::spawn(move || aguardar(fluxo, Duration::from_secs(5)));
    navegador_volta(porta, &format!("code=codigo-1&state={STATE}"));
    let conexao = espera.join().expect("thread").expect("retorno aceito");
    let vista = sessao
        .adotar_reservado(reserva, conexao)
        .expect("reserva valida");
    assert_eq!(vista.estado, Estado::AguardandoConta);
}

/// Um segundo login reservado invalida o primeiro: só o mais recente adota.
#[test]
fn login_mais_recente_invalida_o_anterior() {
    let mut sessao = Sessao::nova();
    let antiga = sessao.reservar_login();
    let _nova = sessao.reservar_login();
    let fluxo = preparar(BASE, STATE, VERIFIER, agora_unix()).expect("fluxo preparado");
    let porta = fluxo.porta();
    let espera = std::thread::spawn(move || aguardar(fluxo, Duration::from_secs(5)));
    navegador_volta(porta, &format!("code=codigo-1&state={STATE}"));
    let conexao = espera.join().expect("thread").expect("retorno aceito");
    assert!(sessao.adotar_reservado(antiga, conexao).is_err());
}

/// Iniciar um pedido pelo comando da casca também invalida a reserva em
/// espera: o retorno do navegador antigo não pode adotar sobre o pedido novo,
/// e a vista do pedido novo não pode ficar presa em "aguardando navegador".
#[test]
fn iniciar_pelo_comando_invalida_a_reserva_em_espera() {
    let mut sessao = Sessao::nova();
    let antiga = sessao.reservar_login();
    sessao
        .iniciar(BASE, "estado-novo-456", "desafio-novo", agora_unix())
        .expect("pedido novo");
    let conexao_antiga = Conexao::iniciar(BASE, STATE, "desafio", agora_unix()).expect("conexao");
    assert!(
        sessao.adotar_reservado(antiga, conexao_antiga).is_err(),
        "reserva anterior nao pode sobrescrever o pedido novo"
    );
    let consulta = "code=codigo-1&state=estado-novo-456";
    let vista = sessao
        .retorno(consulta, agora_unix())
        .expect("retorno do pedido novo");
    assert_eq!(vista.estado, Estado::AguardandoConta, "vista: {vista:?}");
    assert_eq!(
        sessao.vista().estado,
        Estado::AguardandoConta,
        "vista presa: {:?}",
        sessao.vista()
    );
}

/// Desconectar é o gesto de "sair"/"trocar de conta" que a tela oferece
/// depois de conectada: a conexão atual some, o pedido antigo não pode ser
/// reaberto e a tela volta a `Desconectado` — nunca fica "meio conectada".
#[test]
fn desconectar_descarta_a_conta_e_nao_reabre_o_pedido_antigo() {
    let mut sessao = Sessao::nova();
    let conexao = Conexao::iniciar(BASE, STATE, "desafio", agora_unix()).expect("conexao");
    sessao.adotar(conexao).expect("pedido em andamento adota");
    assert!(sessao.url().is_some(), "pre-condicao: pedido em andamento");

    let vista = sessao.desconectar();

    assert_eq!(vista.codigo, "desconectado", "vista: {vista:?}");
    assert_eq!(sessao.vista().codigo, "desconectado");
    assert!(
        sessao.url().is_none(),
        "URL do pedido antigo nao pode sobreviver ao desconectar"
    );
}

/// O navegador pode responder depois do clique em desconectar. Esse retorno
/// tardio não pode reconectar sozinho: a reserva morreu junto com a sessão.
#[test]
fn desconectar_durante_login_descarta_o_retorno_que_chegar_depois() {
    let mut sessao = Sessao::nova();
    let reserva = sessao.reservar_login();
    let conexao =
        Conexao::iniciar(BASE, "outro-estado-123", "desafio", agora_unix()).expect("conexao");

    let vista = sessao.desconectar();
    let adotado = sessao.adotar_reservado(reserva, conexao);

    assert_eq!(vista.codigo, "desconectado", "vista: {vista:?}");
    assert!(
        adotado.is_err(),
        "retorno apos desconectar nao pode ser adotado: {adotado:?}"
    );
    assert_eq!(sessao.vista().codigo, "desconectado");
}

/// Depois de desconectar, um login novo começa do zero (troca de conta),
/// sem herdar reserva, prazo ou cancelamento do pedido anterior.
#[test]
fn apos_desconectar_um_login_novo_comeca_do_zero() {
    let mut sessao = Sessao::nova();
    let _velha = sessao.reservar_login();
    sessao.desconectar();

    let url = sessao
        .iniciar(BASE, STATE, "desafio", agora_unix())
        .expect("login novo");

    assert!(url.contains("state="), "url: {url}");
    assert_eq!(
        sessao.vista().codigo,
        "aguardando_navegador",
        "login novo comeca como pedido em andamento, sem herdar o anterior"
    );
}
