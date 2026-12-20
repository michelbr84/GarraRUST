//! Sessao de pareamento do Telegram: uma passada de `getUpdates` que associa,
//! persiste e devolve a vista (#2087, S04-u).
//!
//! O que se prova aqui, sem Tauri e sem rede real: o inicio oferece o link com
//! o codigo e o prazo; o lote do `/start` certo associa, grava e avanca o
//! cursor; lote sem `/start` e `/start` de grupo avancam o cursor sem gravar;
//! falha de leitura vira codigo estavel e **nao** anda o cursor; codigo
//! expirado encerra e nao associa; o token nunca aparece em `Debug`.

use std::cell::RefCell;
use std::path::Path;

use super::canais::*;
use super::canais::{ErroAtualizacoes, Lote};
use super::canais_associacao::Persistencia;
use super::canais_associacao_sessao::{
    SessaoDePareamento, codigo_de_falha_de_leitura, codigo_de_persistencia,
};
use super::canais_persistencia::ler_associacao;

const BOT_ID: i64 = 4242;
const BOT_USUARIO: &str = "garra_teste_bot";
const CODIGO: &str = "k7Qp2x9Zasese-teste_01";
const TOKEN: &str = "4242:abcdefghijklmnopqrstuvwxyzABCDEFG";
const T0: u64 = 1_000;

fn bot() -> Bot {
    Bot {
        id: BOT_ID,
        usuario: BOT_USUARIO.to_owned(),
    }
}

fn sessao() -> SessaoDePareamento {
    SessaoDePareamento::iniciar(TOKEN, bot(), CODIGO, T0).expect("sessao valida")
}

/// Lote minimo com um `/start` do chat informado.
fn lote_start(update_id: i64, codigo: &str, tipo_do_chat: &str) -> String {
    format!(
        r#"{{"ok":true,"result":[
            {{"update_id":{update_id},"message":{{
                "message_id":3,
                "from":{{"id":7001,"is_bot":false,"first_name":"Teste"}},
                "chat":{{"id":7001,"type":"{tipo_do_chat}"}},
                "text":"/start {codigo}"}}}}
        ]}}"#
    )
}

/// Lote sem `/start`: texto comum, que so serve para o cursor.
fn lote_texto(update_id: i64) -> String {
    format!(
        r#"{{"ok":true,"result":[
            {{"update_id":{update_id},"message":{{
                "message_id":4,
                "from":{{"id":9001,"is_bot":false,"first_name":"Outro"}},
                "chat":{{"id":9001,"type":"private"}},
                "text":"oi"}}}}
        ]}}"#
    )
}

/// Transporte de teste: corpo fixo, urls registradas.
struct Resposta {
    status: u16,
    corpo: Result<String, String>,
    urls: RefCell<Vec<String>>,
}

impl Resposta {
    fn ok(corpo: String) -> Self {
        Self {
            status: 200,
            corpo: Ok(corpo),
            urls: RefCell::new(Vec::new()),
        }
    }

    fn fora() -> Self {
        Self {
            status: 0,
            corpo: Err("timeout".to_owned()),
            urls: RefCell::new(Vec::new()),
        }
    }
}

impl TransporteTelegram for Resposta {
    fn obter(&self, url: &str) -> Result<(u16, String), String> {
        self.urls.borrow_mut().push(url.to_owned());
        self.corpo
            .as_ref()
            .map(|corpo| (self.status, corpo.clone()))
            .map_err(Clone::clone)
    }
}

fn sem_documento(dir: &Path) {
    assert!(
        ler_associacao(dir).expect("ler").is_none(),
        "sem dono nao pode deixar documento no disco"
    );
}

#[test]
fn iniciar_oferece_o_link_com_o_codigo_e_o_prazo() {
    let sessao = sessao();
    let guia = sessao.guia(T0);
    assert_eq!(guia.estado, "aguardando");
    assert_eq!(
        guia.link.as_deref(),
        Some(format!("https://t.me/{BOT_USUARIO}?start={CODIGO}").as_str())
    );
    assert_eq!(guia.expira_em, Some(T0 + PRAZO_ASSOCIACAO_S));
    assert_eq!(guia.tentativas_restantes, Some(TENTATIVAS_MAX));
}

#[test]
fn lote_com_o_start_certo_associa_persiste_e_avanca_o_cursor() {
    let dir = tempfile::tempdir().expect("diretorio descartavel");
    let mut sessao = sessao();
    let transporte = Resposta::ok(lote_start(11, CODIGO, "private"));
    let passo = sessao.pulsar(&transporte, dir.path(), T0 + 5);
    assert_eq!(passo.guia.estado, "associado");
    assert_eq!(passo.persistencia, Persistencia::Gravada);
    assert_eq!(passo.falha_de_leitura, None);
    assert_eq!(sessao.proximo_offset(), 12, "o cursor anda um alem do lote");
    let gravada = ler_associacao(dir.path())
        .expect("ler")
        .expect("o /start certo tem de gravar");
    assert_eq!(
        gravada.dono(),
        Some(Dono {
            usuario_id: 7001,
            chat_id: 7001
        })
    );
    // A vista seguinte nao oferece o link de novo: associado nao se reassocia.
    let depois = sessao.guia(T0 + 6);
    assert_eq!(depois.estado, "associado");
    assert_eq!(depois.link, None);
}

#[test]
fn lote_sem_start_avanca_o_cursor_sem_gravar() {
    let dir = tempfile::tempdir().expect("diretorio descartavel");
    let mut sessao = sessao();
    let transporte = Resposta::ok(lote_texto(40));
    let passo = sessao.pulsar(&transporte, dir.path(), T0 + 5);
    assert_eq!(passo.guia.estado, "aguardando");
    assert_eq!(passo.persistencia, Persistencia::NaoAplicavel);
    assert_eq!(sessao.proximo_offset(), 41);
    sem_documento(dir.path());
    // A proxima consulta leva o cursor novo no pedido: sem isso o mesmo lote
    // voltaria para sempre e esconderia o `/start` que chegasse depois.
    let seguinte = Resposta::ok(r#"{"ok":true,"result":[]}"#.to_owned());
    sessao.pulsar(&seguinte, dir.path(), T0 + 6);
    let url = seguinte.urls.borrow()[0].clone();
    assert!(
        url.contains("offset=41"),
        "o pedido seguinte tem de pedir offset=41, veio {url}"
    );
}

#[test]
fn start_de_grupo_nao_associa_mas_o_cursor_avanca() {
    let dir = tempfile::tempdir().expect("diretorio descartavel");
    let mut sessao = sessao();
    let transporte = Resposta::ok(lote_start(5, CODIGO, "group"));
    let passo = sessao.pulsar(&transporte, dir.path(), T0 + 5);
    assert_eq!(passo.guia.estado, "aguardando");
    assert_eq!(passo.persistencia, Persistencia::NaoAplicavel);
    assert_eq!(sessao.proximo_offset(), 6);
    sem_documento(dir.path());
}

#[test]
fn falha_de_rede_nao_anda_o_cursor_nem_grava() {
    let dir = tempfile::tempdir().expect("diretorio descartavel");
    let mut sessao = sessao();
    let transporte = Resposta::fora();
    let passo = sessao.pulsar(&transporte, dir.path(), T0 + 5);
    assert_eq!(passo.falha_de_leitura, Some("rede"));
    assert_eq!(passo.guia.estado, "aguardando");
    assert_eq!(passo.persistencia, Persistencia::NaoAplicavel);
    assert_eq!(sessao.proximo_offset(), 0, "lote nao lido nao andou nada");
    sem_documento(dir.path());
}

#[test]
fn lote_recusado_pelo_telegram_vira_codigo_estavel() {
    let dir = tempfile::tempdir().expect("diretorio descartavel");
    let mut sessao = sessao();
    let transporte = Resposta::ok(r#"{"ok":false,"description":"nope"}"#.to_owned());
    let passo = sessao.pulsar(&transporte, dir.path(), T0 + 5);
    assert_eq!(passo.falha_de_leitura, Some("recusado"));
    assert_eq!(sessao.proximo_offset(), 0);
    sem_documento(dir.path());
    assert_eq!(
        codigo_de_falha_de_leitura(&ErroLeituraAtualizacoes::Lote(ErroAtualizacoes::Status)),
        "status"
    );
    assert_eq!(
        codigo_de_falha_de_leitura(&ErroLeituraAtualizacoes::Lote(ErroAtualizacoes::Formato)),
        "formato"
    );
    assert_eq!(
        codigo_de_falha_de_leitura(&ErroLeituraAtualizacoes::Lote(ErroAtualizacoes::Recusa)),
        "recusado"
    );
    assert_eq!(
        codigo_de_falha_de_leitura(&ErroLeituraAtualizacoes::Rede("timeout".to_owned())),
        "rede"
    );
}

#[test]
fn codigo_expirado_encerra_e_nao_associa_depois_do_prazo() {
    let dir = tempfile::tempdir().expect("diretorio descartavel");
    let mut sessao = sessao();
    let depois_do_prazo = T0 + PRAZO_ASSOCIACAO_S + 1;
    let transporte = Resposta::ok(lote_start(11, CODIGO, "private"));
    let passo = sessao.pulsar(&transporte, dir.path(), depois_do_prazo);
    assert_eq!(passo.guia.estado, "encerrada");
    assert_eq!(passo.guia.motivo, Some("expirado"));
    assert_eq!(passo.persistencia, Persistencia::NaoAplicavel);
    sem_documento(dir.path());
}

#[test]
fn cancelar_encerra_com_motivo_libera_o_token_e_nao_grava() {
    let dir = tempfile::tempdir().expect("diretorio descartavel");
    let mut sessao = sessao();
    sessao.cancelar();
    assert!(!sessao.tem_token(), "cancelar tem de liberar o token");
    assert!(sessao.encerrada());
    let guia = sessao.guia(T0 + 1);
    assert_eq!(guia.estado, "encerrada");
    assert_eq!(
        guia.motivo,
        Some("cancelado"),
        "a tela precisa saber que foi a pessoa que cancelou"
    );
    assert_eq!(guia.link, None, "cancelado nao oferece link de novo");
    sem_documento(dir.path());
}

#[test]
fn pulsar_depois_do_cancelamento_nao_toca_a_rede() {
    let dir = tempfile::tempdir().expect("diretorio descartavel");
    let mut sessao = sessao();
    sessao.cancelar();
    let transporte = Resposta::ok(lote_texto(77));
    let passo = sessao.pulsar(&transporte, dir.path(), T0 + 1);
    assert_eq!(passo.falha_de_leitura, Some("encerrada"));
    assert_eq!(passo.guia.motivo, Some("cancelado"));
    assert!(
        transporte.urls.borrow().is_empty(),
        "sessao cancelada nao pode consultar o Telegram"
    );
    sem_documento(dir.path());
}

#[test]
fn motivo_do_fim_sobrevive_ao_guia_seguinte() {
    let dir = tempfile::tempdir().expect("diretorio descartavel");
    let mut sessao = sessao();
    let depois_do_prazo = T0 + PRAZO_ASSOCIACAO_S + 1;
    let transporte = Resposta::ok(lote_start(11, CODIGO, "private"));
    let passo = sessao.pulsar(&transporte, dir.path(), depois_do_prazo);
    assert_eq!(passo.guia.motivo, Some("expirado"));
    // A vista pedida depois (pela casca, sem lote novo) nao pode trocar o
    // motivo terminal por "aguardando" so porque o token saiu da memoria.
    let guia = sessao.guia(depois_do_prazo + 1);
    assert_eq!(guia.estado, "encerrada");
    assert_eq!(guia.motivo, Some("expirado"));
    assert_eq!(guia.link, None);
}

#[test]
fn codigos_de_persistencia_sao_estaveis_para_a_tela() {
    assert_eq!(
        codigo_de_persistencia(&Persistencia::NaoAplicavel),
        "nao_aplicavel"
    );
    assert_eq!(codigo_de_persistencia(&Persistencia::Gravada), "gravada");
    assert_eq!(
        codigo_de_persistencia(&Persistencia::Falhou(
            super::canais_persistencia::ErroAssociacaoDisco::SemDono
        )),
        "falhou"
    );
}

#[test]
fn token_nao_aparece_no_debug_da_sessao() {
    let sessao = sessao();
    let texto = format!("{sessao:?}");
    assert!(
        !texto.contains(TOKEN.split(':').nth(1).unwrap()),
        "o token e credencial e nao pode sair em log: {texto}"
    );
}

#[test]
fn lote_vazio_mantem_o_codigo_vivo_e_a_vista_de_espera() {
    let dir = tempfile::tempdir().expect("diretorio descartavel");
    let mut sessao = sessao();
    let vazio: Lote = Lote {
        inicios: Vec::new(),
        maior_update_id: None,
    };
    // O contrato `Lote` vazio nao mexe no cursor: aqui o caminho e o pulsar
    // com resposta real, que precisa continuar mostrando o link.
    assert_eq!(super::canais::proximo_offset(0, &vazio), 0);
    let transporte = Resposta::ok(r#"{"ok":true,"result":[]}"#.to_owned());
    let passo = sessao.pulsar(&transporte, dir.path(), T0 + 5);
    assert_eq!(passo.guia.estado, "aguardando");
    assert_eq!(
        passo.guia.link.as_deref(),
        sessao.guia(T0 + 5).link.as_deref()
    );
    assert_eq!(sessao.proximo_offset(), 0);
    sem_documento(dir.path());
}

// --- S04-t: o token transitorio nao sobrevive ao fim da sessao -------------

#[test]
fn sucesso_no_pareamento_nao_deixa_o_token_na_memoria_nem_volta_a_rede() {
    let dir = tempfile::tempdir().expect("diretorio descartavel");
    let mut sessao = sessao();
    let transporte = Resposta::ok(lote_start(11, CODIGO, "private"));
    let passo = sessao.pulsar(&transporte, dir.path(), T0 + 5);
    assert_eq!(passo.guia.estado, "associado");
    assert_eq!(passo.persistencia, Persistencia::Gravada);
    assert!(
        !sessao.tem_token(),
        "o token do bot e transitorio: nao pode sobreviver ao pareamento"
    );
    assert!(sessao.encerrada(), "associado encerra a sessao de espera");
    let seguinte = Resposta::ok(r#"{"ok":true,"result":[]}"#.to_owned());
    let depois = sessao.pulsar(&seguinte, dir.path(), T0 + 6);
    assert_eq!(depois.falha_de_leitura, Some("encerrada"));
    assert!(
        seguinte.urls.borrow().is_empty(),
        "sessao encerrada nao pode chamar a rede"
    );
}

#[test]
fn encerrar_limpa_o_token_e_preserva_o_documento_gravado() {
    let dir = tempfile::tempdir().expect("diretorio descartavel");
    let mut sessao = sessao();
    let transporte = Resposta::ok(lote_start(11, CODIGO, "private"));
    sessao.pulsar(&transporte, dir.path(), T0 + 5);
    sessao.encerrar();
    assert!(!sessao.tem_token(), "encerrar limpa o token da memoria");
    assert!(sessao.encerrada());
    assert!(sessao.terminada(T0 + 6), "encerrada nao pulsa mais");
    let gravada = ler_associacao(dir.path())
        .expect("ler")
        .expect("encerrar nao apaga o dono ja gravado");
    assert_eq!(
        gravada.dono(),
        Some(Dono {
            usuario_id: 7001,
            chat_id: 7001
        })
    );
}

#[test]
fn encerrar_antes_de_associar_nao_grava_documento() {
    let dir = tempfile::tempdir().expect("diretorio descartavel");
    let mut sessao = sessao();
    sessao.encerrar();
    let transporte = Resposta::ok(lote_start(11, CODIGO, "private"));
    let passo = sessao.pulsar(&transporte, dir.path(), T0 + 5);
    assert_eq!(passo.falha_de_leitura, Some("encerrada"));
    assert_eq!(passo.persistencia, Persistencia::NaoAplicavel);
    assert_eq!(sessao.proximo_offset(), 0);
    assert!(
        transporte.urls.borrow().is_empty(),
        "cancelado nao consulta o Telegram"
    );
    sem_documento(dir.path());
}

// --- Codigo morto (prazo ou tentativas) tambem libera o token ---------------

#[test]
fn codigo_expirado_libera_o_token_e_nao_volta_a_rede() {
    let dir = tempfile::tempdir().expect("diretorio descartavel");
    let mut sessao = sessao();
    let depois_do_prazo = T0 + PRAZO_ASSOCIACAO_S + 1;
    let vazio = Resposta::ok(r#"{"ok":true,"result":[]}"#.to_owned());
    let passo = sessao.pulsar(&vazio, dir.path(), depois_do_prazo);
    assert_eq!(passo.guia.estado, "encerrada");
    assert!(
        !sessao.tem_token(),
        "codigo expirado: o token do bot nao pode ficar na memoria"
    );
    assert!(sessao.encerrada());
    let seguinte = Resposta::ok(r#"{"ok":true,"result":[]}"#.to_owned());
    let depois = sessao.pulsar(&seguinte, dir.path(), depois_do_prazo + 1);
    assert_eq!(depois.falha_de_leitura, Some("encerrada"));
    assert!(seguinte.urls.borrow().is_empty());
    sem_documento(dir.path());
}

#[test]
fn codigo_esgotado_por_tentativas_libera_o_token() {
    let dir = tempfile::tempdir().expect("diretorio descartavel");
    let mut sessao = sessao();
    let mut update_id = 100;
    let mut ultimo = None;
    while sessao.tem_token() && update_id < 200 {
        let transporte = Resposta::ok(lote_start(update_id, "codigoerrado0000", "private"));
        let passo = sessao.pulsar(&transporte, dir.path(), T0 + 5);
        ultimo = Some(passo.guia.estado);
        update_id += 1;
    }
    assert_eq!(
        ultimo,
        Some("encerrada"),
        "tentativas erradas esgotam o codigo"
    );
    assert!(
        !sessao.tem_token(),
        "codigo esgotado: o token nao pode ficar na memoria"
    );
    assert!(sessao.encerrada());
    sem_documento(dir.path());
}
