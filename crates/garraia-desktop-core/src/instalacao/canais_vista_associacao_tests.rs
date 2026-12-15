//! #2091/S28 — a tela abre sabendo se já existe dono, sem parear de novo.
//!
//! A persistência da associação (S24) grava só o dono autorizado. O que falta é
//! a **leitura para a casca**: ao abrir a etapa do Telegram, a tela precisa
//! saber (a) que ainda não há documento (primeiro pareamento), (b) que o dono
//! já está associado e quem é, ou (c) que o documento existe mas não é
//! confiável — e então recomeçar o pareamento, nunca herdar acesso de um
//! documento ilegível.
//!
//! Estes testes travam três regras:
//!   1. ausência do documento é `primeiro_pareamento` (não é erro);
//!   2. documento válido expõe o dono e o bot, como códigos estáveis;
//!   3. documento corrompido, de outra versão ou com ids inválidos é
//!      `recomecar` com motivo — a casca nunca recebe "associado" nesses casos.

use super::canais::{Associacao, Bot, Dono};
use super::canais_persistencia::ARQUIVO_ASSOCIACAO;
use super::canais_vista::{EstadoDaAssociacao, estado_da_associacao};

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

fn associada() -> Associacao {
    super::canais_persistencia::associacao_do_documento(
        &super::canais_persistencia::DocumentoAssociacao {
            versao: super::canais_persistencia::VERSAO_ASSOCIACAO,
            bot_id: bot().id,
            bot_usuario: bot().usuario,
            dono_usuario_id: dono().usuario_id,
            dono_chat_id: dono().chat_id,
        },
    )
    .expect("documento válido")
}

fn dir_temporario(nome: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "garra-s28-{}-{}-{}",
        nome,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).expect("cria dir");
    dir
}

#[test]
fn sem_documento_e_primeiro_pareamento() {
    let dir = dir_temporario("sem-doc");
    assert_eq!(
        estado_da_associacao(&dir),
        EstadoDaAssociacao::PrimeiroPareamento
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn documento_valido_expoe_o_dono_e_serializa_como_associado() {
    let dir = dir_temporario("valido");
    super::canais_persistencia::gravar_associacao(&dir, &associada()).expect("grava");
    let estado = estado_da_associacao(&dir);
    assert_eq!(
        estado,
        EstadoDaAssociacao::Associado {
            bot_usuario: bot().usuario,
            dono_usuario_id: dono().usuario_id,
        }
    );
    let json = serde_json::to_value(&estado).expect("serializa");
    assert_eq!(json["estado"], "associado");
    assert_eq!(json["bot_usuario"], "garra_teste_bot");
    assert_eq!(json["dono_usuario_id"], 42_424);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn documento_corrompido_manda_recomecar_e_nunca_associado() {
    let dir = dir_temporario("corrompido");
    std::fs::write(dir.join(ARQUIVO_ASSOCIACAO), b"{ nao e json").expect("fixture");
    let estado = estado_da_associacao(&dir);
    assert_eq!(
        estado,
        EstadoDaAssociacao::Recomecar {
            motivo: "documento_invalido"
        },
        "JSON ilegível é documento inválido: a tela recomeça, nunca associa"
    );
    let json = serde_json::to_value(&estado).expect("serializa");
    assert_eq!(json["estado"], "recomecar");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn documento_de_outra_versao_manda_recomecar_com_motivo_proprio() {
    let dir = dir_temporario("versao");
    let json = format!(
        r#"{{"versao":{},"bot_id":{},"bot_usuario":"{}","dono_usuario_id":{},"dono_chat_id":{}}}"#,
        super::canais_persistencia::VERSAO_ASSOCIACAO + 1,
        bot().id,
        bot().usuario,
        dono().usuario_id,
        dono().chat_id
    );
    std::fs::write(dir.join(ARQUIVO_ASSOCIACAO), json).expect("fixture");
    assert_eq!(
        estado_da_associacao(&dir),
        EstadoDaAssociacao::Recomecar {
            motivo: "versao_desconhecida"
        }
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn documento_com_campo_desconhecido_manda_recomecar() {
    let dir = dir_temporario("campo-extra");
    let json = format!(
        r#"{{"versao":1,"bot_id":{},"bot_usuario":"{}","dono_usuario_id":{},"dono_chat_id":{},"codigo":"x"}}"#,
        bot().id,
        bot().usuario,
        dono().usuario_id,
        dono().chat_id
    );
    std::fs::write(dir.join(ARQUIVO_ASSOCIACAO), json).expect("fixture");
    assert_eq!(
        estado_da_associacao(&dir),
        EstadoDaAssociacao::Recomecar {
            motivo: "documento_invalido"
        }
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn ids_que_nao_formam_privado_mandam_recomecar() {
    let dir = dir_temporario("ids");
    let json = format!(
        r#"{{"versao":1,"bot_id":{},"bot_usuario":"{}","dono_usuario_id":{},"dono_chat_id":{}}}"#,
        bot().id,
        bot().usuario,
        42_424,
        42_425
    );
    std::fs::write(dir.join(ARQUIVO_ASSOCIACAO), json).expect("fixture");
    assert_eq!(
        estado_da_associacao(&dir),
        EstadoDaAssociacao::Recomecar {
            motivo: "documento_invalido"
        },
        "chat diferente do usuário não é um privado do Telegram"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn documento_que_nao_pode_ser_lido_manda_recomecar_com_motivo_de_disco() {
    let dir = dir_temporario("io");
    // Um diretório no lugar do arquivo faz a leitura falhar com erro de I/O:
    // a tela precisa recomeçar, não travar nem herdar acesso.
    std::fs::create_dir_all(dir.join(ARQUIVO_ASSOCIACAO)).expect("fixture");
    assert_eq!(
        estado_da_associacao(&dir),
        EstadoDaAssociacao::Recomecar {
            motivo: "falha_de_disco"
        }
    );
    std::fs::remove_dir_all(&dir).ok();
}
