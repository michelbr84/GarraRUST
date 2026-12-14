//! Pulsação da associação do Telegram no Setup (#2091, S08).
//!
//! A casca consulta o lote `getUpdates` de tempos em tempos; o core decide o
//! que a tela mostra depois de cada lote. O que se prova aqui: o `/start`
//! certo associa uma única vez, código errado não promove ninguém, prazo e
//! tentativas encerram a espera, dono repetindo é idempotente, e o pedido do
//! lote não vaza o token nem aceita espera/offset fora da faixa.

use super::canais::*;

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
fn start_certo_associa_e_a_pulsacao_seguinte_e_idempotente() {
    let mut assoc = associacao();
    let certo = inicio(11, CODIGO, 7001);
    assert_eq!(
        pulsar(&mut assoc, std::slice::from_ref(&certo), T0 + 5),
        ResultadoDaPulsacao::Associado(Dono {
            usuario_id: 7001,
            chat_id: 7001
        })
    );
    // O lote seguinte costuma repetir o mesmo update antes do offset avançar:
    // não é uma segunda associação nem um erro para a tela.
    assert_eq!(
        pulsar(&mut assoc, &[certo], T0 + 6),
        ResultadoDaPulsacao::Associado(Dono {
            usuario_id: 7001,
            chat_id: 7001
        })
    );
    assert_eq!(assoc.dono().unwrap().usuario_id, 7001);
}

#[test]
fn codigo_errado_nao_associa_e_mantem_a_espera() {
    let mut assoc = associacao();
    assert_eq!(
        pulsar(
            &mut assoc,
            &[inicio(12, "outro-codigo-qualquer-01", 7001)],
            T0 + 5
        ),
        ResultadoDaPulsacao::Aguardando
    );
    assert!(assoc.dono().is_none(), "codigo errado nao promove ninguem");
    // Com o código certo depois do erro, a associação ainda acontece.
    assert!(matches!(
        pulsar(&mut assoc, &[inicio(13, CODIGO, 7001)], T0 + 6),
        ResultadoDaPulsacao::Associado(d) if d.usuario_id == 7001
    ));
}

#[test]
fn prazo_vencido_encerra_a_espera_mesmo_com_codigo_certo() {
    let mut assoc = associacao();
    assert_eq!(
        pulsar(
            &mut assoc,
            &[inicio(14, CODIGO, 7001)],
            T0 + PRAZO_ASSOCIACAO_S
        ),
        ResultadoDaPulsacao::Encerrada(ErroAssociacao::Expirado)
    );
    assert!(assoc.dono().is_none());
}

#[test]
fn lote_vazio_apos_o_prazo_encerra_a_espera() {
    let mut assoc = associacao();
    assert_eq!(
        pulsar(&mut assoc, &[], T0 + PRAZO_ASSOCIACAO_S - 1),
        ResultadoDaPulsacao::Aguardando,
        "um segundo antes do prazo o codigo ainda vale"
    );
    // No segundo exato do prazo o código já morreu (`>=`, não `>`).
    assert_eq!(
        pulsar(&mut assoc, &[], T0 + PRAZO_ASSOCIACAO_S),
        ResultadoDaPulsacao::Encerrada(ErroAssociacao::Expirado),
        "sem update nenhum a tela ainda precisa saber que o codigo morreu"
    );
}

#[test]
fn dono_associado_continua_associado_depois_do_prazo_do_codigo() {
    // O prazo é do CÓDIGO, não do vínculo: quem associou no minuto 9 não pode
    // ler "o código expirou" no pulso do minuto 11.
    let mut assoc = associacao();
    pulsar(&mut assoc, &[inicio(11, CODIGO, 7001)], T0 + 5);
    assert_eq!(
        pulsar(&mut assoc, &[], T0 + PRAZO_ASSOCIACAO_S + 1),
        ResultadoDaPulsacao::Associado(Dono {
            usuario_id: 7001,
            chat_id: 7001
        })
    );
}

#[test]
fn tentativas_esgotadas_encerram_a_espera() {
    let mut assoc = associacao();
    // As primeiras tentativas erradas só consomem o teto; a que fecha o teto
    // já devolve o terminal, para a tela pedir outro código na hora.
    for update_id in 20..20 + i64::from(TENTATIVAS_MAX) - 1 {
        assert_eq!(
            pulsar(
                &mut assoc,
                &[inicio(update_id, "codigo-errado-0123456", 7001)],
                T0 + 5
            ),
            ResultadoDaPulsacao::Aguardando
        );
    }
    assert_eq!(
        pulsar(
            &mut assoc,
            &[inicio(
                20 + i64::from(TENTATIVAS_MAX) - 1,
                "codigo-errado-0123456",
                7001
            )],
            T0 + 5
        ),
        ResultadoDaPulsacao::Encerrada(ErroAssociacao::Esgotado)
    );
    // Depois do teto, nem o código certo associa.
    assert_eq!(
        pulsar(&mut assoc, &[inicio(30, CODIGO, 7001)], T0 + 6),
        ResultadoDaPulsacao::Encerrada(ErroAssociacao::Esgotado)
    );
    assert!(assoc.dono().is_none());
}

#[test]
fn pulsacao_com_dono_ja_associado_nao_troca_de_dono() {
    let mut assoc = associacao();
    pulsar(&mut assoc, &[inicio(31, CODIGO, 7001)], T0 + 5);
    let resultado = pulsar(&mut assoc, &[inicio(32, CODIGO, 9002)], T0 + 6);
    assert!(
        matches!(resultado, ResultadoDaPulsacao::Associado(d) if d.usuario_id == 7001),
        "um segundo usuario nao herda o vinculo: {resultado:?}"
    );
}

#[test]
fn proximo_offset_avanca_alem_do_maior_update_id() {
    let lote = Lote {
        inicios: vec![inicio(11, CODIGO, 7001), inicio(14, "x", 7001)],
        maior_update_id: Some(14),
    };
    assert_eq!(proximo_offset(11, &lote), 15);
    // Lote vazio não regride o offset que a casca já tinha.
    let vazio = Lote {
        inicios: Vec::new(),
        maior_update_id: None,
    };
    assert_eq!(proximo_offset(15, &vazio), 15);
}

/// Regressão da revisão do #2237: o cursor saía só dos `/start` endereçados a
/// este bot. Um lote cheio de outra coisa (texto comum, `/start` de outro bot,
/// mensagem editada) voltava igual a cada consulta — com `limit=100`, o
/// `/start` do dono que chegasse depois nunca aparecia.
#[test]
fn lote_sem_start_nenhum_ainda_avanca_o_offset() {
    let corpo = r#"{"ok":true,"result":[
        {"update_id":50,"message":{
            "from":{"id":7001,"is_bot":false},
            "chat":{"id":7001,"type":"private"},
            "text":"oi, tudo bem?"}},
        {"update_id":51,"message":{
            "from":{"id":7001,"is_bot":false},
            "chat":{"id":7001,"type":"private"},
            "text":"/start@outro_bot k7Qp2x9Zasese-teste_01"}},
        {"update_id":52,"edited_message":{
            "from":{"id":7001,"is_bot":false},
            "chat":{"id":7001,"type":"private"},
            "text":"/start k7Qp2x9Zasese-teste_01"}},
        {"update_id":53,"message":{"text":"/start sem remetente"}}
    ]}"#;
    let lote = lote_das_atualizacoes("garra_teste_bot", 200, corpo).expect("lote valido");
    assert!(lote.inicios.is_empty(), "nada aqui e /start para nos");
    assert_eq!(lote.maior_update_id, Some(53));
    assert_eq!(
        proximo_offset(50, &lote),
        54,
        "updates ignorados tambem sao confirmados, senao o lote volta igual"
    );
}

#[test]
fn cursor_sai_do_lote_inteiro_e_nao_so_dos_inicios() {
    // O `/start` do dono está no meio; o que vem depois dele é ruído. O
    // cursor é o do último update, não o do `/start`.
    let corpo = r#"{"ok":true,"result":[
        {"update_id":60,"message":{
            "from":{"id":7001,"is_bot":false},
            "chat":{"id":7001,"type":"private"},
            "text":"/start k7Qp2x9Zasese-teste_01"}},
        {"update_id":61,"message":{
            "from":{"id":7001,"is_bot":false},
            "chat":{"id":7001,"type":"private"},
            "text":"funcionou?"}}
    ]}"#;
    let lote = lote_das_atualizacoes("garra_teste_bot", 200, corpo).expect("lote valido");
    assert_eq!(lote.inicios.len(), 1);
    assert_eq!(lote.inicios[0].update_id, 60);
    assert_eq!(proximo_offset(60, &lote), 62);
}

#[test]
fn proximo_offset_nunca_regride() {
    // O Telegram só devolve `update_id >= offset`; um lote que diga o
    // contrário (proxy, resposta em cache) não pode puxar o cursor para trás
    // e reabrir `/start` já processado.
    let lote = Lote {
        inicios: Vec::new(),
        maior_update_id: Some(3),
    };
    assert_eq!(proximo_offset(40, &lote), 40);
    // E o topo de `i64` satura em vez de dar a volta.
    let topo = Lote {
        inicios: Vec::new(),
        maior_update_id: Some(i64::MAX),
    };
    assert_eq!(proximo_offset(40, &topo), i64::MAX);
}

#[test]
fn update_sem_update_id_nao_entra_no_cursor() {
    let corpo = r#"{"ok":true,"result":[
        {"message":{"text":"sem id"}},
        {"update_id":"70","message":{"text":"id de tipo errado"}}
    ]}"#;
    let lote = lote_das_atualizacoes("garra_teste_bot", 200, corpo).expect("lote valido");
    assert_eq!(lote.maior_update_id, None);
    assert_eq!(proximo_offset(70, &lote), 70);
}

#[test]
fn pedido_de_atualizacoes_limita_offset_e_espera() {
    let token = format!("{BOT_ID}:abcdefghijklmnopqrstuvwxyzABCDEFG");
    let pedido = pedido_atualizacoes(&token, -4, 9_999).expect("token valido");
    assert_eq!(pedido.offset(), 0, "offset negativo nao pode ser enviado");
    assert_eq!(pedido.espera_s(), ESPERA_MAX_S, "espera tem teto");
    assert!(pedido.url().contains("offset=0"));
    assert!(pedido.url().contains(&format!("timeout={ESPERA_MAX_S}")));
    assert!(pedido.url().starts_with("https://api.telegram.org/bot"));
    assert!(pedido.url().contains("/getUpdates?offset=0"));
}

#[test]
fn pedido_de_atualizacoes_nao_vaza_o_token_no_debug() {
    let token = format!("{BOT_ID}:abcdefghijklmnopqrstuvwxyzABCDEFG");
    let pedido = pedido_atualizacoes(&token, 15, 10).expect("token valido");
    let texto = format!("{pedido:?}");
    assert!(
        !texto.contains("abcdefghijklmnopqrstuvwxyz"),
        "Debug do pedido nao pode expor o token: {texto}"
    );
    assert!(texto.contains("15"), "offset continua visivel: {texto}");
}

#[test]
fn token_invalido_nao_monta_pedido_de_atualizacoes() {
    assert_eq!(
        pedido_atualizacoes("nao-e-token", 0, 10),
        Err(ErroToken::FormatoInvalido)
    );
}

#[test]
fn leitura_usa_o_transporte_e_devolve_os_inicios() {
    struct Fixo {
        url_vista: std::cell::RefCell<Vec<String>>,
    }
    impl TransporteTelegram for Fixo {
        fn obter(&self, url: &str) -> Result<(u16, String), String> {
            self.url_vista.borrow_mut().push(url.to_owned());
            Ok((
                200,
                r#"{"ok":true,"result":[{"update_id":40,"message":{
                    "from":{"id":7001,"is_bot":false},
                    "chat":{"id":7001,"type":"private"},
                    "text":"/start k7Qp2x9Zasese-teste_01"}}]}"#
                    .to_owned(),
            ))
        }
    }
    let token = format!("{BOT_ID}:abcdefghijklmnopqrstuvwxyzABCDEFG");
    let pedido = pedido_atualizacoes(&token, 40, 1).expect("token valido");
    let transporte = Fixo {
        url_vista: std::cell::RefCell::new(Vec::new()),
    };
    let lote = ler_atualizacoes(&pedido, "garra_teste_bot", &transporte).expect("lote valido");
    assert_eq!(lote.inicios.len(), 1);
    assert_eq!(lote.inicios[0].update_id, 40);
    assert_eq!(lote.inicios[0].codigo, CODIGO);
    assert_eq!(proximo_offset(pedido.offset(), &lote), 41);
    assert_eq!(transporte.url_vista.borrow().len(), 1, "uma requisicao");
}

#[test]
fn falha_de_rede_na_leitura_do_lote_nao_entrega_inicios() {
    struct Fora;
    impl TransporteTelegram for Fora {
        fn obter(&self, _url: &str) -> Result<(u16, String), String> {
            Err("timeout".to_owned())
        }
    }
    let token = format!("{BOT_ID}:abcdefghijklmnopqrstuvwxyzABCDEFG");
    let pedido = pedido_atualizacoes(&token, 0, 1).expect("token valido");
    assert!(matches!(
        ler_atualizacoes(&pedido, "garra_teste_bot", &Fora),
        Err(ErroLeituraAtualizacoes::Rede(_))
    ));
}

/// Regressão da revisão do #2237: o cliente HTTP costuma repetir a URL na
/// mensagem de erro, e a URL do Telegram carrega o token no caminho. O erro
/// que a casca pode logar não repete o token, venha ele do `getUpdates` ou do
/// `getMe`.
#[test]
fn erro_de_rede_nao_repete_o_token_que_o_transporte_ecoou() {
    struct Ecoa;
    impl TransporteTelegram for Ecoa {
        fn obter(&self, url: &str) -> Result<(u16, String), String> {
            Err(format!(
                "error sending request for url ({url}): operation timed out; \
                 retry {}",
                url.replace(':', "%3A")
            ))
        }
    }
    let segredo = "abcdefghijklmnopqrstuvwxyzABCDEFG";
    let token = format!("{BOT_ID}:{segredo}");

    let pedido = pedido_atualizacoes(&token, 0, 1).expect("token valido");
    let erro = ler_atualizacoes(&pedido, "garra_teste_bot", &Ecoa).expect_err("rede fora");
    for texto in [format!("{erro}"), format!("{erro:?}")] {
        assert!(!texto.contains(segredo), "token no erro do lote: {texto}");
        assert!(texto.contains("<redigido>"), "{texto}");
        assert!(texto.contains("getUpdates"), "o resto da mensagem fica");
    }

    let erro = verificar_bot(&token, &Ecoa).expect_err("rede fora");
    for texto in [format!("{erro}"), format!("{erro:?}")] {
        assert!(!texto.contains(segredo), "token no erro do getMe: {texto}");
        assert!(texto.contains("<redigido>"), "{texto}");
    }
}

#[test]
fn erro_de_rede_sem_url_passa_intacto() {
    struct Fora;
    impl TransporteTelegram for Fora {
        fn obter(&self, _url: &str) -> Result<(u16, String), String> {
            Err("dns: nome nao resolvido".to_owned())
        }
    }
    let token = format!("{BOT_ID}:abcdefghijklmnopqrstuvwxyzABCDEFG");
    let pedido = pedido_atualizacoes(&token, 0, 1).expect("token valido");
    assert_eq!(
        ler_atualizacoes(&pedido, "garra_teste_bot", &Fora),
        Err(ErroLeituraAtualizacoes::Rede(
            "dns: nome nao resolvido".to_owned()
        ))
    );
}
