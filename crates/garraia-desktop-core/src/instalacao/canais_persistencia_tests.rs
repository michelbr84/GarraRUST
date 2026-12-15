//! #2091/S24 — a associação verificada do Telegram sobrevive ao reinício.
//!
//! O que a tela precisa depois de fechar e abrir de novo não é o código de
//! pareamento (que já foi consumido e é credencial): é o **dono autorizado**,
//! ou seja, quem pode falar com o bot. Estes testes travam três regras:
//!   1. sem dono não se grava nada (o código nunca vai para o disco);
//!   2. documento de outra versão, com campo desconhecido ou com ids que não
//!      formam um privado válido é recusado — a casca recomeça, não adivinha;
//!   3. a associação restaurada autoriza só o mesmo dono e não devolve um link
//!      de início morto (`?start=` vazio).

use super::canais::Inicio;
use super::canais::{Associacao, Bot, Dono, ErroAssociacao};
use super::canais_persistencia::{
    ARQUIVO_ASSOCIACAO, DocumentoAssociacao, ErroAssociacaoDisco, VERSAO_ASSOCIACAO,
    associacao_do_documento, documento_da_associacao, gravar_associacao, ler_associacao,
};

fn bot() -> Bot {
    Bot {
        id: 777_000_111,
        usuario: "garra_teste_bot".to_owned(),
    }
}

fn dono() -> Dono {
    Dono {
        usuario_id: 42_424,
        chat_id: 42_424,
    }
}

fn inicio(codigo: &str, usuario_id: i64) -> Inicio {
    Inicio {
        update_id: 1,
        codigo: codigo.to_owned(),
        usuario_id,
        chat_id: usuario_id,
        chat_privado: true,
        remetente_e_bot: false,
    }
}

fn associada() -> Associacao {
    let mut a =
        Associacao::aguardar(bot(), "associacao_teste_01ABCDEF", 1_000).expect("código válido");
    a.registrar_start(
        &inicio("associacao_teste_01ABCDEF", dono().usuario_id),
        1_010,
    )
    .expect("associa o dono");
    a
}

fn dir_temporario(nome: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "garra-s24-{}-{}-{}",
        nome,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&dir).expect("cria diretório do teste");
    dir
}

#[test]
fn documento_nao_existe_enquanto_o_codigo_espera() {
    let a = Associacao::aguardar(bot(), "associacao_teste_01ABCDEF", 1_000).expect("código válido");
    assert!(
        documento_da_associacao(&a).is_none(),
        "sem dono não há o que persistir — e o código não pode ir para o disco"
    );
}

#[test]
fn documento_carrega_o_dono_e_nunca_o_codigo() {
    let doc = documento_da_associacao(&associada()).expect("associação com dono tem documento");
    assert_eq!(doc.versao, VERSAO_ASSOCIACAO);
    assert_eq!(doc.bot_id, bot().id);
    assert_eq!(doc.bot_usuario, bot().usuario);
    assert_eq!(doc.dono_usuario_id, dono().usuario_id);
    assert_eq!(doc.dono_chat_id, dono().chat_id);

    let json = serde_json::to_string(&doc).expect("serializa");
    assert!(
        !json.contains("associacao_teste_01ABCDEF"),
        "o código de pareamento é credencial e não sai no documento: {json}"
    );
}

#[test]
fn round_trip_restaura_o_mesmo_dono_e_recusa_outro() {
    let dir = dir_temporario("roundtrip");
    gravar_associacao(&dir, &associada()).expect("grava");
    let mut lida = ler_associacao(&dir).expect("lê").expect("existe");

    // O dono repetindo o `/start` é idempotente; outro remetente não herda.
    assert_eq!(
        lida.registrar_start(&inicio("", dono().usuario_id), 9_999),
        Ok(dono()),
        "o dono restaurado continua sendo o dono"
    );
    assert_eq!(
        lida.registrar_start(&inicio("qualquer", 55_555), 9_999),
        Err(ErroAssociacao::JaAssociado),
        "outro usuário não vira dono por reinício"
    );
    assert!(lida.autoriza(dono().usuario_id, dono().chat_id));
    assert!(!lida.autoriza(55_555, 55_555));
    assert_eq!(
        lida.link_de_inicio(),
        format!("https://t.me/{}", bot().usuario),
        "sem código pendente o link não carrega `?start=` vazio"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn documento_de_outra_versao_e_recusado() {
    let doc = DocumentoAssociacao {
        versao: VERSAO_ASSOCIACAO + 1,
        bot_id: bot().id,
        bot_usuario: bot().usuario,
        dono_usuario_id: dono().usuario_id,
        dono_chat_id: dono().chat_id,
    };
    assert_eq!(
        associacao_do_documento(&doc),
        Err(ErroAssociacaoDisco::VersaoDesconhecida)
    );
}

#[test]
fn campo_desconhecido_no_arquivo_e_recusado() {
    let dir = dir_temporario("campo-extra");
    let json = format!(
        r#"{{"versao":1,"bot_id":{},"bot_usuario":"{}","dono_usuario_id":{},"dono_chat_id":{},"codigo":"x"}}"#,
        bot().id,
        bot().usuario,
        dono().usuario_id,
        dono().chat_id
    );
    std::fs::write(dir.join(ARQUIVO_ASSOCIACAO), json).expect("escreve fixture");
    assert_eq!(
        ler_associacao(&dir),
        Err(ErroAssociacaoDisco::DocumentoInvalido)
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn ids_que_nao_formam_privado_nao_restauram() {
    let mut doc = documento_da_associacao(&associada()).expect("documento");
    doc.dono_chat_id = doc.dono_usuario_id + 1;
    assert_eq!(
        associacao_do_documento(&doc),
        Err(ErroAssociacaoDisco::DocumentoInvalido),
        "chat diferente do usuário não é um privado do Telegram"
    );

    let mut doc = documento_da_associacao(&associada()).expect("documento");
    doc.dono_usuario_id = 0;
    doc.dono_chat_id = 0;
    assert_eq!(
        associacao_do_documento(&doc),
        Err(ErroAssociacaoDisco::DocumentoInvalido),
        "id não positivo não é dono"
    );

    for bot_id in [0, -1] {
        let mut doc = documento_da_associacao(&associada()).expect("documento");
        doc.bot_id = bot_id;
        assert_eq!(
            associacao_do_documento(&doc),
            Err(ErroAssociacaoDisco::DocumentoInvalido),
            "bot de id {bot_id} não existe no Telegram"
        );
    }
}

#[test]
fn associacao_viva_ja_concluida_tambem_nao_convida_com_o_codigo() {
    // `associada()` passou pelo `/start` de verdade: o código ainda está na
    // struct, mas já não vale. O link é só a conversa do bot.
    let viva = associada();
    assert!(viva.dono().is_some());
    let link = viva.link_de_inicio();
    assert!(!link.contains("?start="), "codigo morto no link: {link}");
    assert!(link.starts_with("https://t.me/"));
}

#[test]
fn usuario_de_bot_fora_do_formato_nao_restaura() {
    let mut doc = documento_da_associacao(&associada()).expect("documento");
    doc.bot_usuario = "ab".to_owned();
    assert_eq!(
        associacao_do_documento(&doc),
        Err(ErroAssociacaoDisco::DocumentoInvalido),
        "username fora de 5..=32 de [A-Za-z0-9_] não entra no link"
    );
}

#[test]
fn gravar_sem_dono_e_recusado_e_nao_deixa_arquivo() {
    let dir = dir_temporario("sem-dono");
    let a = Associacao::aguardar(bot(), "associacao_teste_01ABCDEF", 1_000).expect("código válido");
    assert_eq!(
        gravar_associacao(&dir, &a),
        Err(ErroAssociacaoDisco::SemDono)
    );
    assert!(
        !dir.join(ARQUIVO_ASSOCIACAO).exists(),
        "recusa não pode deixar documento pela metade"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn ler_arquivo_ausente_e_none_nao_erro() {
    let dir = dir_temporario("ausente");
    assert_eq!(
        ler_associacao(&dir),
        Ok(None),
        "primeira execução não é erro"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[cfg(unix)]
#[test]
fn documento_fica_com_permissao_do_dono() {
    use std::os::unix::fs::PermissionsExt;
    let dir = dir_temporario("permissoes");
    gravar_associacao(&dir, &associada()).expect("grava");
    let modo = std::fs::metadata(dir.join(ARQUIVO_ASSOCIACAO))
        .expect("stat")
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(
        modo, 0o600,
        "o documento carrega ids de conta: só o dono lê"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn assinatura_de_restaurada_nao_expoe_codigo() {
    let restaurada = Associacao::restaurada(bot(), dono());
    let debug = format!("{restaurada:?}");
    assert!(
        debug.contains("<redigido>"),
        "o campo do código sai redigido, não ausente: {debug}"
    );
    // A associação viva guarda o código de verdade: é ela que prova a redação.
    let viva = format!("{:?}", associada());
    assert!(
        !viva.contains("associacao_teste_01ABCDEF"),
        "Debug nunca imprime código: {viva}"
    );
    assert_eq!(restaurada.dono(), Some(dono()));
    // Sem código pendente, nenhum `/start` com payload casa — e o dono segue.
    assert_eq!(
        restaurada
            .clone()
            .registrar_start(&inicio("associacao_teste_01ABCDEF", dono().usuario_id), 5),
        Ok(dono())
    );
    assert_eq!(
        restaurada.erros_restantes(),
        0,
        "associação restaurada não gasta tentativas"
    );
}
