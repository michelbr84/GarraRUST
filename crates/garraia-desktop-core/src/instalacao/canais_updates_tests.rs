//! Leitura do lote `getUpdates` do Telegram (#2091, S08).
//!
//! A casca recebe o lote HTTP e precisa transformá-lo em [`Inicio`]. O que se
//! prova aqui é só a leitura: qual `/start` conta, de quem, em que chat, e o
//! que é recusado antes de chegar a [`Associacao::registrar_start`]. Nada de
//! rede: o corpo é texto.

use super::canais::*;

const BOT: &str = "GarraDoMichel_bot";

/// Um lote mínimo com um `/start` privado válido.
fn lote_start(codigo: &str, tipo_do_chat: &str, e_bot: bool) -> String {
    format!(
        r#"{{"ok":true,"result":[
            {{"update_id":11,"message":{{
                "message_id":3,
                "from":{{"id":7001,"is_bot":{e_bot},"first_name":"Teste"}},
                "chat":{{"id":7001,"type":"{tipo_do_chat}"}},
                "text":"/start {codigo}"}}}}
        ]}}"#
    )
}

#[test]
fn le_start_privado_valido_com_campos_mapeados() {
    let inicios = inicios_das_atualizacoes(
        BOT,
        200,
        &lote_start("abcDEF123456789xyz", "private", false),
    )
    .expect("lote valido");
    assert_eq!(inicios.len(), 1);
    let i = &inicios[0];
    assert_eq!(i.codigo, "abcDEF123456789xyz");
    assert_eq!(i.usuario_id, 7001);
    assert_eq!(i.chat_id, 7001);
    assert!(i.chat_privado);
    assert!(!i.remetente_e_bot);
}

#[test]
fn start_sem_codigo_conta_tentativa_com_codigo_vazio() {
    let corpo = r#"{"ok":true,"result":[{"update_id":1,"message":{
        "from":{"id":7001,"is_bot":false},
        "chat":{"id":7001,"type":"private"},
        "text":"/start"}}]}"#;
    let inicios = inicios_das_atualizacoes(BOT, 200, corpo).expect("lote valido");
    assert_eq!(inicios.len(), 1, "um /start sem codigo ainda e tentativa");
    assert_eq!(inicios[0].codigo, "");
}

#[test]
fn start_de_outro_bot_nao_e_o_nosso_start() {
    let corpo = lote_start("abcDEF123456789xyz", "private", false).replace(
        "/start abcDEF123456789xyz",
        "/start@OutroBot abcDEF123456789xyz",
    );
    let inicios = inicios_das_atualizacoes(BOT, 200, &corpo).expect("lote valido");
    assert!(inicios.is_empty(), "comando de outro bot nao associa");
}

#[test]
fn start_mencionando_o_nosso_bot_vale() {
    let corpo = lote_start("abcDEF123456789xyz", "private", false).replace(
        "/start abcDEF123456789xyz",
        "/start@GarraDoMichel_bot abcDEF123456789xyz",
    );
    let inicios = inicios_das_atualizacoes(BOT, 200, &corpo).expect("lote valido");
    assert_eq!(inicios.len(), 1);
    assert_eq!(inicios[0].codigo, "abcDEF123456789xyz");
}

#[test]
fn grupo_e_remetente_bot_chegam_marcados_para_a_associacao_recusar() {
    let grupo = inicios_das_atualizacoes(
        BOT,
        200,
        &lote_start("abcDEF123456789xyz", "supergroup", false),
    )
    .expect("lote valido");
    assert_eq!(grupo.len(), 1);
    assert!(
        !grupo[0].chat_privado,
        "grupo tem de chegar como nao-privado"
    );

    let bot =
        inicios_das_atualizacoes(BOT, 200, &lote_start("abcDEF123456789xyz", "private", true))
            .expect("lote valido");
    assert!(
        bot[0].remetente_e_bot,
        "remetente bot tem de chegar marcado"
    );
}

#[test]
fn atualizacoes_sem_message_ou_sem_texto_sao_ignoradas() {
    let corpo = r#"{"ok":true,"result":[
        {"update_id":1,"edited_message":{"text":"/start abcDEF123456789xyz"}},
        {"update_id":2,"channel_post":{"text":"/start abcDEF123456789xyz"}},
        {"update_id":3,"message":{"from":{"id":1,"is_bot":false},"chat":{"id":1,"type":"private"}}},
        {"update_id":4,"message":{"from":{"id":1,"is_bot":false},"chat":{"id":1,"type":"private"},"text":"oi"}}
    ]}"#;
    let inicios = inicios_das_atualizacoes(BOT, 200, corpo).expect("lote valido");
    assert!(
        inicios.is_empty(),
        "so message.text iniciando com /start conta"
    );
}

#[test]
fn lote_vazio_devolve_lista_vazia() {
    let inicios =
        inicios_das_atualizacoes(BOT, 200, r#"{"ok":true,"result":[]}"#).expect("lote valido");
    assert!(inicios.is_empty());
}

#[test]
fn status_fora_de_200_json_invalido_e_ok_falso_sao_recusa() {
    let corpo = lote_start("abcDEF123456789xyz", "private", false);
    assert_eq!(
        inicios_das_atualizacoes(BOT, 500, &corpo),
        Err(ErroAtualizacoes::Status)
    );
    assert_eq!(
        inicios_das_atualizacoes(BOT, 200, "<html>nao e json</html>"),
        Err(ErroAtualizacoes::Formato)
    );
    assert_eq!(
        inicios_das_atualizacoes(
            BOT,
            200,
            r#"{"ok":false,"error_code":401,"description":"Unauthorized"}"#
        ),
        Err(ErroAtualizacoes::Recusa)
    );
    assert_eq!(
        inicios_das_atualizacoes(BOT, 200, r#"{"ok":true}"#),
        Err(ErroAtualizacoes::Formato),
        "sem result nao ha lote"
    );
}

#[test]
fn ordem_do_lote_e_preservada() {
    let corpo = r#"{"ok":true,"result":[
        {"update_id":1,"message":{"from":{"id":101,"is_bot":false},"chat":{"id":101,"type":"private"},"text":"/start aaaaaaaaaaaaaaaa"}},
        {"update_id":2,"message":{"from":{"id":102,"is_bot":false},"chat":{"id":102,"type":"private"},"text":"/start bbbbbbbbbbbbbbbb"}}
    ]}"#;
    let inicios = inicios_das_atualizacoes(BOT, 200, corpo).expect("lote valido");
    let ids: Vec<i64> = inicios.iter().map(|i| i.usuario_id).collect();
    assert_eq!(
        ids,
        vec![101, 102],
        "o primeiro /start do lote e o primeiro"
    );
}
