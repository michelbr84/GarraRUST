//! O `/start` que associa vira documento persistido (#2091, S29).
//!
//! O que se prova aqui: um lote sem dono **nao** escreve nada; o `/start` certo
//! grava o documento que a tela le como `associado`; codigo errado nao grava;
//! disco que recusa nao desfaz o dono em memoria nem inventa documento.

use super::canais::*;
use super::canais::{Lote, ResultadoDaPulsacao};
use super::canais_associacao::{Persistencia, associar_e_persistir, pulsar_lote};
use super::canais_persistencia::{ErroAssociacaoDisco, ler_associacao};

const BOT_ID: i64 = 4242;
const CODIGO: &str = "k7Qp2x9Zasese-teste_01";
const T0: u64 = 1_000;

fn bot() -> Bot {
    Bot {
        id: BOT_ID,
        usuario: "garra_teste_bot".to_owned(),
    }
}

fn associacao() -> Associacao {
    Associacao::aguardar(bot(), CODIGO, T0).unwrap()
}

fn inicio(update_id: i64, codigo: &str, usuario_id: i64) -> Inicio {
    Inicio {
        update_id,
        codigo: codigo.to_owned(),
        usuario_id,
        chat_id: usuario_id,
        chat_privado: true,
        remetente_e_bot: false,
    }
}

#[test]
fn lote_sem_dono_nao_grava_documento() {
    let dir = tempfile::tempdir().expect("diretorio descartavel");
    let mut assoc = associacao();
    let passo = associar_e_persistir(dir.path(), &mut assoc, &[], T0 + 1);
    assert_eq!(passo.resultado, ResultadoDaPulsacao::Aguardando);
    assert_eq!(passo.persistencia, Persistencia::NaoAplicavel);
    assert!(
        ler_associacao(dir.path()).expect("ler").is_none(),
        "aguardando nao pode deixar documento no disco"
    );
}

#[test]
fn codigo_errado_nao_grava_documento() {
    let dir = tempfile::tempdir().expect("diretorio descartavel");
    let mut assoc = associacao();
    let errado = inicio(11, "codigo-do-outro", 7001);
    let passo = associar_e_persistir(dir.path(), &mut assoc, &[errado], T0 + 1);
    assert_eq!(passo.resultado, ResultadoDaPulsacao::Aguardando);
    assert_eq!(passo.persistencia, Persistencia::NaoAplicavel);
    assert!(
        ler_associacao(dir.path()).expect("ler").is_none(),
        "codigo divergente nao autoriza nem grava"
    );
}

#[test]
fn start_do_dono_grava_o_documento_que_a_tela_le() {
    let dir = tempfile::tempdir().expect("diretorio descartavel");
    let mut assoc = associacao();
    let certo = inicio(11, CODIGO, 7001);
    let passo = associar_e_persistir(dir.path(), &mut assoc, &[certo], T0 + 5);
    assert_eq!(
        passo.resultado,
        ResultadoDaPulsacao::Associado(Dono {
            usuario_id: 7001,
            chat_id: 7001
        })
    );
    assert_eq!(passo.persistencia, Persistencia::Gravada);
    let gravada = ler_associacao(dir.path())
        .expect("ler")
        .expect("documento gravado pelo /start");
    assert_eq!(gravada.bot().id, BOT_ID);
    assert_eq!(gravada.bot().usuario, "garra_teste_bot");
    assert_eq!(
        gravada.dono(),
        Some(Dono {
            usuario_id: 7001,
            chat_id: 7001
        })
    );
    // O estado que a tela mostra depois de reabrir sai do MESMO documento.
    assert_eq!(
        super::canais_vista::estado_da_associacao(dir.path()),
        super::canais_vista::EstadoDaAssociacao::Associado {
            bot_usuario: "garra_teste_bot".to_owned(),
            dono_usuario_id: 7001,
        }
    );
}

#[test]
fn disco_que_recusa_nao_desfaz_o_dono_nem_inventa_documento() {
    // `config_dir` apontando para um arquivo comum: qualquer criacao dentro
    // dele falha com "nao e um diretorio".
    let base = tempfile::tempdir().expect("diretorio descartavel");
    let arquivo = base.path().join("nao-e-diretorio");
    std::fs::write(&arquivo, b"x").expect("arquivo comum");
    let mut assoc = associacao();
    let certo = inicio(11, CODIGO, 7001);
    let passo = associar_e_persistir(&arquivo, &mut assoc, &[certo], T0 + 5);
    assert_eq!(
        passo.resultado,
        ResultadoDaPulsacao::Associado(Dono {
            usuario_id: 7001,
            chat_id: 7001
        }),
        "o /start associou; o disco nao muda o fato"
    );
    assert!(
        matches!(passo.persistencia, Persistencia::Falhou(_)),
        "falha de disco tem de chegar a tela, nao virar silencio: {:?}",
        passo.persistencia
    );
    // A associacao em memoria segue valida; nenhum documento apareceu.
    assert_eq!(assoc.dono().map(|d| d.usuario_id), Some(7001));
    assert!(
        matches!(ler_associacao(&arquivo), Err(ErroAssociacaoDisco::Io(_))),
        "ler um caminho que nao e diretorio e erro de disco, nao documento"
    );
}

#[test]
fn pulsacao_repetida_depois_de_associado_mantem_o_documento() {
    let dir = tempfile::tempdir().expect("diretorio descartavel");
    let mut assoc = associacao();
    let certo = inicio(11, CODIGO, 7001);
    associar_e_persistir(dir.path(), &mut assoc, std::slice::from_ref(&certo), T0 + 5);
    // O lote seguinte costuma repetir o mesmo update antes do offset avancar.
    let passo = associar_e_persistir(dir.path(), &mut assoc, &[certo], T0 + 6);
    assert_eq!(
        passo.resultado,
        ResultadoDaPulsacao::Associado(Dono {
            usuario_id: 7001,
            chat_id: 7001
        })
    );
    assert_eq!(passo.persistencia, Persistencia::Gravada);
    let gravada = ler_associacao(dir.path())
        .expect("ler")
        .expect("documento continua valido");
    assert_eq!(gravada.dono().map(|d| d.usuario_id), Some(7001));
}

#[test]
fn caminho_que_nao_e_diretorio_e_falha_de_configuracao_em_todo_so() {
    // O Windows responde `NotFound` ao abrir `arquivo_comum/filho`; sem um
    // teste proprio do diretorio, `ler_associacao` devolveria `Ok(None)`
    // ("primeiro pareamento") e esconderia a configuracao quebrada.
    let base = tempfile::tempdir().expect("diretorio descartavel");
    let arquivo = base.path().join("nao-e-diretorio");
    std::fs::write(&arquivo, b"x").expect("arquivo comum");
    match ler_associacao(&arquivo) {
        Err(ErroAssociacaoDisco::Io(motivo)) => assert!(
            motivo.contains("nao e diretorio"),
            "o motivo tem de nomear a configuracao quebrada, nao o erro cru do SO: {motivo}"
        ),
        outro => panic!("caminho que nao e diretorio tem de ser erro de disco: {outro:?}"),
    }
    // Diretório que existe e não tem o documento segue sendo "sem documento".
    let vazio = tempfile::tempdir().expect("diretorio descartavel");
    assert_eq!(
        ler_associacao(vazio.path()).expect("leitura do vazio"),
        None
    );
}

#[test]
fn lote_sem_start_avanca_o_offset_e_nao_grava() {
    // O cursor é do lote INTEIRO: um lote só de texto comum tem de avançar,
    // senão o mesmo lote volta para sempre e esconde o /start que vier depois.
    let dir = tempfile::tempdir().expect("diretorio descartavel");
    let mut assoc = associacao();
    let lote = Lote {
        inicios: Vec::new(),
        maior_update_id: Some(50),
    };
    let pulso = pulsar_lote(dir.path(), &mut assoc, &lote, 10, T0 + 5);
    assert_eq!(pulso.proximo_offset, 51, "offset avanca pelo lote inteiro");
    assert_eq!(pulso.passo.resultado, ResultadoDaPulsacao::Aguardando);
    assert_eq!(pulso.passo.persistencia, Persistencia::NaoAplicavel);
    assert_eq!(ler_associacao(dir.path()).expect("leitura"), None);
}

#[test]
fn lote_com_start_associado_grava_e_avanca_o_offset() {
    let dir = tempfile::tempdir().expect("diretorio descartavel");
    let mut assoc = associacao();
    let lote = Lote {
        inicios: vec![inicio(60, CODIGO, 7001)],
        maior_update_id: Some(60),
    };
    let pulso = pulsar_lote(dir.path(), &mut assoc, &lote, 10, T0 + 5);
    assert_eq!(pulso.proximo_offset, 61);
    assert_eq!(pulso.passo.persistencia, Persistencia::Gravada);
    let gravada = ler_associacao(dir.path())
        .expect("leitura")
        .expect("documento gravado pelo /start");
    assert_eq!(gravada.dono().map(|d| d.usuario_id), Some(7001));
}

#[test]
fn lote_antigo_nao_recua_o_offset_ja_confirmado() {
    // Um lote repetido (offset menor que o confirmado) nunca faz o cursor
    // andar para trás: seria pedir ao Telegram updates já consumidos.
    let dir = tempfile::tempdir().expect("diretorio descartavel");
    let mut assoc = associacao();
    let lote = Lote {
        inicios: Vec::new(),
        maior_update_id: Some(3),
    };
    let pulso = pulsar_lote(dir.path(), &mut assoc, &lote, 80, T0 + 5);
    assert_eq!(pulso.proximo_offset, 80);
}
