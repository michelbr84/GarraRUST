//! Testes do vinculo persistido do canal do Setup (#2092, item 1 da revisao
//! da #2199).
//!
//! O que se prova aqui: o vinculo que o teste de conversa usa nao vem da tela,
//! vem do arquivo que o proprio Setup grava depois de um pareamento (WhatsApp)
//! ou de um `/start` do dono (Telegram). Documento invalido nunca chega ao
//! disco, e documento de outra versao ou com campo desconhecido e recusado.

use std::path::PathBuf;

use super::{
    Canal, ErroVinculo, ErroVinculoDisco, VERSAO_VINCULO, VinculoGravado, gravar_vinculo,
    ler_vinculo,
};

fn dir_teste(nome: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "garra-vinculo-{}-{nome}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&d).expect("dir de teste");
    d
}

fn whatsapp(chat: &str) -> VinculoGravado {
    VinculoGravado::novo(Canal::Whatsapp, chat).expect("vinculo de teste valido")
}

#[test]
fn vinculo_gravado_volta_igual_do_disco() {
    let dir = dir_teste("ida-e-volta");
    let v = whatsapp("5531999998888");
    gravar_vinculo(&dir, &v).expect("gravar vinculo valido");
    let lido = ler_vinculo(&dir)
        .expect("ler vinculo gravado")
        .expect("arquivo presente");
    assert_eq!(lido, v);
    assert_eq!(lido.versao, VERSAO_VINCULO);
    assert_eq!(lido.canal, Canal::Whatsapp);
    assert_eq!(lido.chat, "5531999998888");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn leitura_sem_arquivo_nao_e_erro() {
    let dir = dir_teste("sem-arquivo");
    assert_eq!(
        ler_vinculo(&dir).expect("ausencia de arquivo nao e erro"),
        None
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn vinculo_sem_chat_nao_e_aceito_nem_gravado() {
    let dir = dir_teste("chat-vazio");
    assert_eq!(
        VinculoGravado::novo(Canal::Whatsapp, "   "),
        Err(ErroVinculo::ChatVazio)
    );
    // A escrita recusa o documento invalido e nao cria arquivo.
    let invalido = VinculoGravado {
        versao: VERSAO_VINCULO,
        canal: Canal::Whatsapp,
        chat: " ".to_string(),
    };
    let erro = gravar_vinculo(&dir, &invalido).expect_err("chat vazio nao grava");
    assert!(matches!(
        erro,
        ErroVinculoDisco::Invalido(ErroVinculo::ChatVazio)
    ));
    assert!(ler_vinculo(&dir).expect("nada foi gravado").is_none());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn vinculo_de_canal_inexistente_nao_e_aceito() {
    for canal in [Canal::Nenhum, Canal::Ambos] {
        assert_eq!(
            VinculoGravado::novo(canal, "5531999998888"),
            Err(ErroVinculo::CanalInvalido),
            "{canal:?} nao pode ter vinculo proprio"
        );
    }
}

#[test]
fn chat_e_normalizado_ao_gravar() {
    let dir = dir_teste("normaliza");
    let v = whatsapp("  5531999998888  ");
    assert_eq!(v.chat, "5531999998888");
    gravar_vinculo(&dir, &v).expect("gravar vinculo normalizado");
    let lido = ler_vinculo(&dir).expect("ler").expect("presente");
    assert_eq!(lido.chat, "5531999998888");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn arquivo_de_outra_versao_e_recusado() {
    let dir = dir_teste("versao");
    let caminho = super::arquivo_vinculo(&dir);
    std::fs::write(
        &caminho,
        br#"{"versao":0,"canal":"whatsapp","chat":"5531999998888"}"#,
    )
    .expect("semear arquivo antigo");
    let erro = ler_vinculo(&dir).expect_err("versao antiga nao vale");
    assert!(matches!(
        erro,
        ErroVinculoDisco::Invalido(ErroVinculo::VersaoIncompativel { encontrada: 0 })
    ));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn campo_desconhecido_no_arquivo_e_recusado() {
    let dir = dir_teste("campo-extra");
    // Um documento com campo extra nao pode entrar em vigor: e assim que um
    // segredo colado a mao nao passa por vinculo.
    std::fs::write(
        super::arquivo_vinculo(&dir),
        br#"{"versao":1,"canal":"whatsapp","chat":"5531999998888","token":"x"}"#,
    )
    .expect("semear arquivo com campo extra");
    assert!(
        ler_vinculo(&dir).is_err(),
        "campo desconhecido tem de recusar"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn arquivo_ilegivel_nao_vira_vinculo() {
    let dir = dir_teste("ilegivel");
    std::fs::write(super::arquivo_vinculo(&dir), b"{").expect("semear arquivo quebrado");
    assert!(ler_vinculo(&dir).is_err());
    std::fs::remove_dir_all(&dir).ok();
}
