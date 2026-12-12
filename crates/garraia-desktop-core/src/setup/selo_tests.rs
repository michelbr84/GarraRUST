//! Testes do selo da instalacao e da revisao da configuracao (#2092, S09).
//!
//! A evidencia da conversa e amarrada a identidade da instalacao e a revisao
//! da configuracao efetiva: sem esses dois valores estaveis, trocar de conta,
//! de modelo ou de diretorio passaria como "mesma instalacao" e o teste antigo
//! continuaria valendo.

use super::selo::*;
use super::*;
use crate::setup::Intencao;

fn destino() -> Destino {
    let raiz = if cfg!(windows) {
        "C:\\garra"
    } else {
        "/tmp/garra"
    };
    Destino::novo(
        format!("{raiz}/prog"),
        format!("{raiz}/dados"),
        format!("{raiz}/modelos"),
    )
    .expect("destino de teste valido")
}

fn escolhas() -> Escolhas {
    Escolhas::nova(Intencao::Instalar, destino())
}

const ID: &str = "0123456789abcdef0123456789abcdef";

#[test]
fn identidade_cria_uma_vez_e_reusa_o_mesmo_id() {
    let dir = tempfile::tempdir().unwrap();
    let primeiro = identidade_com(dir.path(), ID).expect("primeira identidade");
    assert_eq!(primeiro, ID);
    assert!(
        dir.path().join(ARQUIVO_SELO).is_file(),
        "o selo tem de existir no disco"
    );

    // Outro candidato nao troca a identidade de uma instalacao existente.
    let outro = identidade_com(dir.path(), "ffffffffffffffffffffffffffffffff")
        .expect("identidade existente");
    assert_eq!(
        outro, ID,
        "a identidade da instalacao nao pode mudar depois de criada"
    );
}

#[test]
fn candidato_invalido_e_recusado_sem_gravar_nada() {
    let dir = tempfile::tempdir().unwrap();
    for ruim in [
        "",
        "curto",
        "0123456789ABCDEF0123456789ABCDEF",
        &"g".repeat(32),
    ] {
        assert!(
            identidade_com(dir.path(), ruim).is_err(),
            "identidade {ruim:?} nao pode ser aceita"
        );
    }
    assert!(
        !dir.path().join(ARQUIVO_SELO).exists(),
        "recusa nao pode deixar selo pela metade"
    );
}

#[test]
fn selo_ilegivel_e_erro_e_nao_identidade_nova() {
    let dir = tempfile::tempdir().unwrap();
    let arquivo = dir.path().join(ARQUIVO_SELO);
    std::fs::write(
        &arquivo,
        br#"{"versao":1,"id":"0123456789abcdef0123456789abcdef","extra":1}"#,
    )
    .unwrap();
    assert!(
        identidade_com(dir.path(), "ffffffffffffffffffffffffffffffff").is_err(),
        "campo desconhecido no selo tem de ser erro, nunca reinstalacao silenciosa"
    );
    let texto = std::fs::read_to_string(&arquivo).unwrap();
    assert!(
        texto.contains("extra"),
        "o arquivo existente nao pode ser sobrescrito quando a leitura falha"
    );
}

#[test]
fn revisao_da_configuracao_muda_com_as_escolhas_e_e_estavel() {
    let base = escolhas();
    let r1 = revisao_das_escolhas(&base);
    let r2 = revisao_das_escolhas(&base);
    assert_eq!(r1, r2, "mesma configuracao tem de dar a mesma revisao");
    assert_eq!(r1.len(), 32);
    assert!(r1.bytes().all(|b| b.is_ascii_hexdigit()));

    let mut outro_modelo = base.clone();
    outro_modelo.backend = Backend::Online {
        modelo: "gpt-5".to_string(),
    };
    assert_ne!(
        r1,
        revisao_das_escolhas(&outro_modelo),
        "trocar o modelo tem de mudar a revisao da configuracao"
    );

    let mut outro_canal = base.clone();
    outro_canal.canal = Canal::Telegram;
    assert_ne!(
        r1,
        revisao_das_escolhas(&outro_canal),
        "trocar o canal tem de mudar a revisao da configuracao"
    );
}

#[test]
fn contexto_do_teste_usa_a_revisao_e_a_identidade_atuais() {
    let e = escolhas();
    let ctx = super::conversa::contexto_para_teste(&e, ID, "0.6.0", "chat-1", 1_000);
    assert_eq!(ctx.canal, e.canal);
    assert_eq!(ctx.instalacao, ID);
    assert_eq!(ctx.versao_programa, "0.6.0");
    assert_eq!(ctx.chat, "chat-1");
    assert_eq!(ctx.revisao_config, revisao_das_escolhas(&e));
    assert_eq!(ctx.agora, 1_000);
}
