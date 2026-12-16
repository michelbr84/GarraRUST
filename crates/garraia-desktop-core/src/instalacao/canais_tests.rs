//! Testes do contrato de canais do Setup (#2091, S08).
//!
//! Rede, QR e bridge são da casca. Aqui prova-se o que a tela pode afirmar
//! antes do vínculo: quais canais aparecem, o que é um token de bot e quem
//! vira dono. A prova de conversa e os estados estão em `canais_prova_tests`.

use super::canais::*;

const ID_DO_BOT: i64 = 123_456_789;

/// Segredo fictício, montado em tempo de teste para não parecer um token
/// real a quem varre o repositório atrás de credenciais.
fn segredo() -> String {
    "x".repeat(35)
}

/// Token com a forma do BotFather (`<id>:<segredo>`).
fn token() -> String {
    format!("{ID_DO_BOT}:{}", segredo())
}

// ---------------------------------------------------------------------------
// Picker
// ---------------------------------------------------------------------------

fn capacidade(id: &str, adaptador: bool, teste: bool) -> Capacidade {
    Capacidade {
        id: id.to_owned(),
        adaptador,
        teste,
    }
}

fn ids(opcoes: &[Opcao]) -> Vec<&str> {
    opcoes.iter().map(|o| o.id.as_str()).collect()
}

#[test]
fn os_tres_caminhos_iniciais_sempre_aparecem() {
    let opcoes = oferecer(&[]);
    assert_eq!(ids(&opcoes), vec![CHAT_LOCAL, TELEGRAM, WHATSAPP]);
    assert!(opcoes.iter().all(|o| o.inicial));
}

#[test]
fn outro_canal_so_aparece_com_adaptador_e_teste() {
    let opcoes = oferecer(&[
        capacidade("discord", true, true),
        capacidade("slack", true, false),
        capacidade("imessage", false, true),
        capacidade("  ", true, true),
    ]);
    assert_eq!(
        ids(&opcoes),
        vec![CHAT_LOCAL, TELEGRAM, WHATSAPP, "discord"]
    );
    assert!(!opcoes[3].inicial);
}

#[test]
fn capacidade_declarada_nao_duplica_linha() {
    let opcoes = oferecer(&[
        capacidade(TELEGRAM, true, true),
        capacidade("discord", true, true),
        capacidade("discord", true, true),
    ]);
    assert_eq!(
        ids(&opcoes),
        vec![CHAT_LOCAL, TELEGRAM, WHATSAPP, "discord"]
    );
    assert!(opcoes[1].inicial, "o Telegram continua caminho inicial");
}

// ---------------------------------------------------------------------------
// Token do bot
// ---------------------------------------------------------------------------

#[test]
fn token_do_botfather_devolve_o_id_do_bot() {
    assert_eq!(validar_token_bot(&token()), Ok(ID_DO_BOT));
    assert_eq!(
        validar_token_bot(&format!("  {}\n", token())),
        Ok(ID_DO_BOT)
    );
    assert_eq!(
        validar_token_bot(&format!("1:{}", "aB3_-".repeat(6))),
        Ok(1)
    );
}

#[test]
fn chave_de_provedor_nao_e_token_de_bot() {
    // Só o prefixo é literal; o resto é enchimento, para a chave fictícia
    // não ter a forma de uma credencial real de provedor nenhum.
    for prefixo in [
        "sk-proj-",
        "sk-ant-",
        "sk-or-v1-",
        "sk_",
        "gsk_",
        "xai-",
        "AIza",
    ] {
        let chave = format!("{prefixo}{}", "0".repeat(40));
        assert_eq!(
            validar_token_bot(&chave),
            Err(ErroToken::PareceChaveDeProvedor),
            "{prefixo}"
        );
    }
}

#[test]
fn token_malformado_e_recusado_antes_da_rede() {
    assert_eq!(validar_token_bot("   "), Err(ErroToken::Vazio));
    let s = segredo();
    for ruim in [
        s.clone(),
        format!("abc:{s}"),
        format!(":{s}"),
        "123456789:curto".to_owned(),
        format!("123456789:{} {}", &s[..15], &s[15..]),
        format!("123456789:{s}:extra"),
        format!("123456789:{}", "x".repeat(65)),
        format!("123456789012345678901:{s}"),
        // 20 dígitos cabem na forma, mas não num id do Telegram.
        format!("99999999999999999999:{s}"),
    ] {
        assert_eq!(
            validar_token_bot(&ruim),
            Err(ErroToken::FormatoInvalido),
            "{ruim}"
        );
    }
}

// ---------------------------------------------------------------------------
// getMe
// ---------------------------------------------------------------------------

const GET_ME_OK: &str = r#"{"ok":true,"result":{"id":123456789,"is_bot":true,"first_name":"Garra","username":"garra_teste_bot"}}"#;

#[test]
fn get_me_do_bot_do_token_valida() {
    assert_eq!(
        verificar_get_me(ID_DO_BOT, 200, GET_ME_OK),
        Ok(Bot {
            id: ID_DO_BOT,
            usuario: "garra_teste_bot".to_owned(),
        })
    );
}

#[test]
fn resposta_de_outro_bot_nao_valida_o_token() {
    // Envelope perfeito, mas de um bot que não é o do token digitado: aceitar
    // mandaria o dono, com o código de associação, para o bot errado.
    let corpo = r#"{"ok":true,"result":{"id":99,"is_bot":true,"username":"bot_de_terceiro"}}"#;
    assert_eq!(
        verificar_get_me(ID_DO_BOT, 200, corpo),
        Err(FalhaTelegram::OutroBot)
    );
}

#[test]
fn token_recusado_e_token_invalido() {
    let corpo = r#"{"ok":false,"error_code":401,"description":"Unauthorized"}"#;
    assert_eq!(
        verificar_get_me(ID_DO_BOT, 401, corpo),
        Err(FalhaTelegram::TokenInvalido)
    );
    assert_eq!(
        verificar_get_me(ID_DO_BOT, 404, r#"{"ok":false,"error_code":404}"#),
        Err(FalhaTelegram::TokenInvalido)
    );
    // Proxy que achata o status para 200 não transforma recusa em sucesso.
    assert_eq!(
        verificar_get_me(ID_DO_BOT, 200, corpo),
        Err(FalhaTelegram::TokenInvalido)
    );
}

#[test]
fn status_200_sem_bot_nao_valida() {
    for corpo in [
        "<html>login do wifi</html>",
        r#"{"ok":true}"#,
        // Sem `ok: true` não é resposta da API.
        r#"{"result":{"id":123456789,"is_bot":true,"username":"garra_teste_bot"}}"#,
        r#"{"ok":true,"result":{"is_bot":true,"username":"garra_teste_bot"}}"#,
        r#"{"ok":true,"result":{"id":123456789,"is_bot":true,"username":" "}}"#,
        // O usuário vai para o link de início: nada que mude o caminho.
        r#"{"ok":true,"result":{"id":123456789,"is_bot":true,"username":"x/y?z=1#bot"}}"#,
        r#"{"ok":true,"result":{"id":123456789,"is_bot":true,"username":"bot"}}"#,
    ] {
        assert_eq!(
            verificar_get_me(ID_DO_BOT, 200, corpo),
            Err(FalhaTelegram::RespostaInvalida),
            "{corpo}"
        );
    }
}

#[test]
fn conta_de_pessoa_nao_e_bot() {
    let corpo = r#"{"ok":true,"result":{"id":123456789,"is_bot":false,"username":"alguem"}}"#;
    assert_eq!(
        verificar_get_me(ID_DO_BOT, 200, corpo),
        Err(FalhaTelegram::NaoEBot)
    );
}

#[test]
fn falha_do_servidor_nao_condena_o_token() {
    assert_eq!(
        verificar_get_me(ID_DO_BOT, 502, ""),
        Err(FalhaTelegram::Servidor)
    );
    assert_eq!(
        verificar_get_me(ID_DO_BOT, 429, "{}"),
        Err(FalhaTelegram::Servidor)
    );
    // O mesmo com o status achatado para 200.
    for codigo in [429, 500, 503] {
        assert_eq!(
            verificar_get_me(
                ID_DO_BOT,
                200,
                &format!(r#"{{"ok":false,"error_code":{codigo}}}"#)
            ),
            Err(FalhaTelegram::Servidor),
            "{codigo}"
        );
    }
}

// ---------------------------------------------------------------------------
// Associação do dono
// ---------------------------------------------------------------------------

/// Código fictício no formato que a casca gera (aleatório, 16+).
pub(super) const CODIGO: &str = "k7Qp2x9Z-teste_01";
pub(super) const T0: u64 = 1_000;

fn bot() -> Bot {
    Bot {
        id: ID_DO_BOT,
        usuario: "garra_teste_bot".to_owned(),
    }
}

pub(super) fn associacao() -> Associacao {
    Associacao::aguardar(bot(), CODIGO, T0).unwrap()
}

pub(super) fn inicio(codigo: &str, usuario_id: i64) -> Inicio {
    Inicio {
        update_id: 1,
        codigo: codigo.to_owned(),
        usuario_id,
        chat_id: usuario_id,
        chat_privado: true,
        remetente_e_bot: false,
    }
}

#[test]
fn codigo_fora_do_formato_nao_abre_associacao() {
    // O código vai no parâmetro `start` do link e vale como credencial:
    // curto demais, ou com algo que quebre a URL, não entra.
    for ruim in [
        "abc",
        "k7Qp2x9Z-teste_",
        "k7Qp2x9Z teste_01",
        "k7Qp2x9Z-teste&x=1",
        "código-de-teste-01",
        &"a".repeat(65),
    ] {
        assert_eq!(
            Associacao::aguardar(bot(), ruim, T0),
            Err(ErroAssociacao::CodigoFraco),
            "{ruim}"
        );
    }
}

#[test]
fn bot_nao_iniciado_nao_autoriza_ninguem() {
    let associacao = associacao();
    assert_eq!(associacao.dono(), None);
    assert!(!associacao.autoriza(1001, 1001));
    assert_eq!(
        associacao.link_de_inicio(),
        format!("https://t.me/garra_teste_bot?start={CODIGO}")
    );
}

#[test]
fn start_com_o_codigo_associa_o_dono() {
    let mut associacao = associacao();
    let dono = associacao
        .registrar_start(&inicio(CODIGO, 1001), T0 + 30)
        .unwrap();
    assert_eq!(
        dono,
        Dono {
            usuario_id: 1001,
            chat_id: 1001
        }
    );
    assert!(associacao.autoriza(1001, 1001));
    assert!(!associacao.autoriza(2002, 2002), "chat nao autorizado");
    assert!(!associacao.autoriza(1001, -500), "dono em outro chat");
}

#[test]
fn start_sem_o_codigo_certo_nao_associa() {
    let mut associacao = associacao();
    for errado in [
        "",
        "k7Qp2x9Z-teste_02",
        "K7QP2X9Z-TESTE_01",
        "k7Qp2x9Z-teste_011",
    ] {
        assert_eq!(
            associacao.registrar_start(&inicio(errado, 1001), T0),
            Err(ErroAssociacao::CodigoDivergente),
            "{errado}"
        );
    }
    assert_eq!(associacao.dono(), None);
}

#[test]
fn start_em_grupo_ou_de_bot_nao_associa() {
    let mut associacao = associacao();
    let mut em_grupo = inicio(CODIGO, 1001);
    em_grupo.chat_privado = false;
    em_grupo.chat_id = -100_200;
    assert_eq!(
        associacao.registrar_start(&em_grupo, T0),
        Err(ErroAssociacao::ChatNaoPrivado)
    );
    let mut de_bot = inicio(CODIGO, 3003);
    de_bot.remetente_e_bot = true;
    assert_eq!(
        associacao.registrar_start(&de_bot, T0),
        Err(ErroAssociacao::RemetenteBot)
    );
    assert_eq!(associacao.dono(), None);
}

#[test]
fn privado_com_id_de_grupo_nao_associa() {
    // No privado o chat é o usuário; "privado" com outro id é grupo mal lido.
    let mut associacao = associacao();
    let mut falso_privado = inicio(CODIGO, 1001);
    falso_privado.chat_id = -500;
    assert_eq!(
        associacao.registrar_start(&falso_privado, T0),
        Err(ErroAssociacao::ChatNaoPrivado)
    );
    falso_privado.chat_id = 2002;
    assert_eq!(
        associacao.registrar_start(&falso_privado, T0),
        Err(ErroAssociacao::ChatNaoPrivado)
    );
    assert_eq!(associacao.dono(), None);
}

#[test]
fn start_sem_codigo_nao_gasta_tentativa() {
    // Quem abre o bot pela busca manda `/start` nu: não é palpite.
    let mut associacao = associacao();
    for _ in 0..(TENTATIVAS_MAX * 3) {
        assert_eq!(
            associacao.registrar_start(&inicio("  ", 9009), T0),
            Err(ErroAssociacao::CodigoDivergente)
        );
    }
    assert!(
        associacao
            .registrar_start(&inicio(CODIGO, 1001), T0)
            .is_ok()
    );
}

#[test]
fn codigo_ja_usado_nao_troca_o_dono() {
    let mut associacao = associacao();
    let dono = associacao
        .registrar_start(&inicio(CODIGO, 1001), T0)
        .unwrap();
    // O mesmo dono repetindo é idempotente, mesmo depois do prazo.
    assert_eq!(
        associacao.registrar_start(&inicio(CODIGO, 1001), T0 + PRAZO_ASSOCIACAO_S + 1),
        Ok(dono)
    );
    // Outra pessoa com o código vazado não herda o vínculo.
    assert_eq!(
        associacao.registrar_start(&inicio(CODIGO, 2002), T0),
        Err(ErroAssociacao::JaAssociado)
    );
    assert_eq!(associacao.dono(), Some(dono));
}

#[test]
fn codigo_expira_sem_dono() {
    let mut vencida = associacao();
    assert_eq!(
        vencida.registrar_start(&inicio(CODIGO, 1001), T0 + PRAZO_ASSOCIACAO_S),
        Err(ErroAssociacao::Expirado)
    );
    assert_eq!(vencida.dono(), None);

    // Um instante antes ainda vale.
    let mut no_prazo = associacao();
    assert!(
        no_prazo
            .registrar_start(&inicio(CODIGO, 1001), T0 + PRAZO_ASSOCIACAO_S - 1)
            .is_ok()
    );
}

#[test]
fn palpites_demais_queimam_o_codigo() {
    let mut associacao = associacao();
    for _ in 0..TENTATIVAS_MAX {
        assert_eq!(
            associacao.registrar_start(&inicio("palpite-errado-0001", 9009), T0),
            Err(ErroAssociacao::CodigoDivergente)
        );
    }
    // Daí em diante nem o código certo associa: a tela gera outro.
    assert_eq!(
        associacao.registrar_start(&inicio(CODIGO, 1001), T0),
        Err(ErroAssociacao::Esgotado)
    );
    assert_eq!(associacao.dono(), None);
}

#[test]
fn debug_nao_imprime_o_codigo_de_associacao() {
    let associacao = associacao();
    let texto = format!("{associacao:?} {:?}", inicio(CODIGO, 1001));
    assert!(!texto.contains(CODIGO), "{texto}");
    assert!(texto.contains("<redigido>"));
    assert!(texto.contains("garra_teste_bot"), "o resto segue legivel");
}

// ---------------------------------------------------------------------------
// getMe por HTTP (pedido + transporte)
// ---------------------------------------------------------------------------

use std::cell::Cell;

/// Transporte falso: devolve o que o teste mandar e conta as chamadas, sem
/// rede. A URL recebida fica guardada para conferir forma e redação.
struct TransporteFalso {
    resposta: Result<(u16, String), String>,
    chamadas: Cell<u32>,
    ultima_url: Cell<Option<String>>,
}

impl TransporteFalso {
    fn ok(corpo: &str) -> Self {
        Self {
            resposta: Ok((200, corpo.to_owned())),
            chamadas: Cell::new(0),
            ultima_url: Cell::new(None),
        }
    }

    fn com(resposta: Result<(u16, String), String>) -> Self {
        Self {
            resposta,
            chamadas: Cell::new(0),
            ultima_url: Cell::new(None),
        }
    }
}

impl TransporteTelegram for TransporteFalso {
    fn obter(&self, url: &str) -> Result<(u16, String), String> {
        self.chamadas.set(self.chamadas.get() + 1);
        self.ultima_url.set(Some(url.to_owned()));
        self.resposta.clone()
    }
}

/// Token de teste com a forma do BotFather, montado em tempo de compilação
/// por partes: o literal inteiro nunca aparece no fonte, e o secret scanning
/// não o confunde com um token real (o ID `123456789` não é de bot nenhum).
macro_rules! token_ok {
    () => {
        concat!(
            "123456789",
            ":",
            "AAH-_",
            "segredo_de_teste_",
            "0123456789abcdefg"
        )
    };
}

const TOKEN_OK: &str = token_ok!();

#[test]
fn pedido_aponta_para_o_get_me_com_o_token_e_redige_no_debug() {
    let pedido = pedido_get_me(TOKEN_OK).expect("token de forma valida");
    assert_eq!(pedido.id_do_token(), ID_DO_BOT);
    assert_eq!(
        pedido.url(),
        concat!("https://api.telegram.org/bot", token_ok!(), "/getMe")
    );
    // O token viaja na URL; o Debug não pode copiá-lo para log.
    let texto = format!("{pedido:?}");
    assert!(!texto.contains("AAH-_segredo"), "{texto}");
    assert!(texto.contains("<redigido>"), "{texto}");
}

#[test]
fn pedido_recusa_token_malformado_sem_chamar_o_transporte() {
    let transporte = TransporteFalso::ok(GET_ME_OK);
    assert_eq!(
        verificar_bot("nao-e-token", &transporte),
        Err(ErroVerificacaoBot::Token(ErroToken::FormatoInvalido))
    );
    assert_eq!(transporte.chamadas.get(), 0, "nada e gasto antes da forma");
}

#[test]
fn verificar_bot_envia_o_pedido_e_devolve_o_bot_do_token() {
    let transporte = TransporteFalso::ok(GET_ME_OK);
    let bot = verificar_bot(TOKEN_OK, &transporte).expect("getMe valido");
    assert_eq!(bot.id, ID_DO_BOT);
    assert_eq!(bot.usuario, "garra_teste_bot");
    assert_eq!(transporte.chamadas.get(), 1);
    let url = transporte.ultima_url.take().expect("url enviada");
    assert!(url.ends_with("/getMe"), "{url}");
}

#[test]
fn falha_do_get_me_nao_vira_sucesso_e_nao_expoe_o_token() {
    let transporte = TransporteFalso::com(Ok((
        401,
        r#"{"ok":false,"error_code":401,"description":"Unauthorized"}"#.to_owned(),
    )));
    let erro = verificar_bot(TOKEN_OK, &transporte).expect_err("401 recusa");
    assert_eq!(
        erro,
        ErroVerificacaoBot::Falha(FalhaTelegram::TokenInvalido)
    );
    let texto = format!("{erro}");
    assert!(!texto.contains("AAH-_segredo"), "{texto}");
}

#[test]
fn falha_de_rede_e_rede_e_nao_falha_de_token() {
    let transporte = TransporteFalso::com(Err("timed out".to_owned()));
    let erro = verificar_bot(TOKEN_OK, &transporte).expect_err("sem resposta");
    assert!(matches!(erro, ErroVerificacaoBot::Rede(_)), "{erro:?}");
    assert!(!format!("{erro}").contains("AAH-_segredo"));
}
