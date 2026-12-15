//! #2091/S27 — a associação gravada só vale para o bot desta instalação.
//!
//! O S24 gravou o dono em disco para o Setup não reabrir o canal a cada
//! reinício. Falta a outra metade da regra "não assumir posse da configuração
//! de outra instalação": quando o token do bot muda (troca de bot), o dono
//! gravado é de **outro** bot e não pode ser reaproveitado — senão a tela
//! mostraria "associado" sem que ninguém tivesse conversado com o bot novo.
//! A identidade é o `bot_id` do Telegram: renomear o bot (mesmo id, outro
//! `@usuario`) mantém a associação e o link passa a usar o nome atual.

use super::canais::{Associacao, Bot, Dono};
use super::canais_persistencia::{
    ARQUIVO_ASSOCIACAO, ErroAssociacaoDisco, associacao_do_bot, gravar_associacao,
};

fn bot(id: i64, usuario: &str) -> Bot {
    Bot {
        id,
        usuario: usuario.to_owned(),
    }
}

fn associada(b: Bot) -> Associacao {
    Associacao::restaurada(
        b,
        Dono {
            usuario_id: 42_424,
            chat_id: 42_424,
        },
    )
}

fn dir(tag: &str) -> std::path::PathBuf {
    let p = std::env::temp_dir().join(format!("garra-2091-s27-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).expect("criar diretorio de teste");
    p
}

/// Troca de bot: o documento do bot antigo não associa a instalação nova.
#[test]
fn documento_de_outro_bot_e_recusado_e_a_tela_recomeca_o_pareamento() {
    let d = dir("outro");
    gravar_associacao(&d, &associada(bot(111, "bot_antigo"))).expect("gravar do bot antigo");

    let atual = bot(222, "bot_novo");
    let erro = associacao_do_bot(&d, &atual).expect_err("dono do bot antigo nao vale para o novo");
    assert_eq!(erro, ErroAssociacaoDisco::DeOutroBot);

    // E o documento do bot antigo continua intacto: recusar não apaga o que
    // um dia foi um pareamento verdadeiro do outro bot.
    let bytes = std::fs::read(d.join(ARQUIVO_ASSOCIACAO)).expect("documento preservado");
    let antigo = b"bot_antigo";
    assert!(bytes.windows(antigo.len()).any(|w| w == antigo));
    let _ = std::fs::remove_dir_all(&d);
}

/// Renomear o bot (mesmo `id`, outro `@usuario`) mantém a associação e o
/// link de reinício passa a usar o nome atual — não o gravado.
#[test]
fn bot_renomeado_mantem_a_associacao_com_o_nome_atual() {
    let d = dir("renomeado");
    gravar_associacao(&d, &associada(bot(333, "bot_velho"))).expect("gravar com o nome antigo");

    let atual = bot(333, "bot_renomeado");
    let recuperada = associacao_do_bot(&d, &atual)
        .expect("mesmo bot, nome novo")
        .expect("associacao existente");
    assert_eq!(recuperada.bot().id, 333);
    assert_eq!(recuperada.bot().usuario, "bot_renomeado");
    let dono = recuperada.dono().expect("dono preservado");
    assert_eq!(dono.usuario_id, 42_424);
    let _ = std::fs::remove_dir_all(&d);
}

/// Primeiro pareamento: diretório ainda sem documento não é erro.
#[test]
fn sem_documento_e_primeiro_pareamento() {
    let d = dir("primeiro");
    let atual = bot(444, "bot_primeiro");
    assert_eq!(
        associacao_do_bot(&d, &atual).expect("ausencia nao e erro"),
        None
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// Documento corrompido continua recusado nesta porta — não vira `Ok(None)`
/// (que a tela interpretaria como "primeiro pareamento" e poderia sobrescrever
/// em silêncio o arquivo de um dono real).
#[test]
fn documento_invalido_nao_e_tratado_como_primeiro_pareamento() {
    let d = dir("invalido");
    std::fs::write(d.join(ARQUIVO_ASSOCIACAO), b"{\"versao\":1,").expect("gravar lixo");
    let erro = associacao_do_bot(&d, &bot(555, "bot_x")).expect_err("lixo nao e ausencia");
    assert_eq!(erro, ErroAssociacaoDisco::DocumentoInvalido);
    let _ = std::fs::remove_dir_all(&d);
}
