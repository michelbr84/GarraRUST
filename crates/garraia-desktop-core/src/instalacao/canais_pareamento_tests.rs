//! Testes do vínculo do WhatsApp por QR no Setup (#2091, S08).
//!
//! O pareamento é o mesmo motor do onboarding (#1636): estes testes cobrem
//! apenas a ponte entre os eventos NDJSON e a [`Situacao`] do canal — em
//! particular as invariantes que a tela não pode violar:
//!
//! * parear NÃO é conversa aprovada;
//! * evento depois de cancelar, ou depois de o pareamento acabar, não vincula;
//! * falha de pareamento não derruba um vínculo que já existia;
//! * número inválido recusa antes de qualquer lado efeito.

use crate::instalacao::canais::{Estado, Situacao, WHATSAPP};
use crate::instalacao::canais_pareamento::{RecusaVinculo, Vinculo};
use crate::onboarding::{EventoNdjson, FaseQr};

const NUMERO: &str = "+5511987654321";

fn qr(attempt: u32) -> EventoNdjson {
    EventoNdjson::Qr {
        attempt,
        max_attempts: 4,
        previous_expired: false,
        width: 33,
        modules: vec!["1".to_owned(); 33],
    }
}

fn status(fase: &str) -> EventoNdjson {
    EventoNdjson::Status {
        status: fase.to_owned(),
    }
}

#[test]
fn numero_invalido_recusa_antes_de_qualquer_efeito() {
    // Mesma faixa do CLI (6 a 15 dígitos). Separadores são ignorados pelo
    // normalizador compartilhado — o teste do formato tolerado fica no
    // onboarding; aqui só importa recusar o que não vira número.
    for invalido in ["", "   ", "abc", "123", "+55 11 98765-43210 9999"] {
        assert!(
            Vinculo::novo(invalido).is_err(),
            "aceitou o número inválido {invalido:?}"
        );
    }
    let v = Vinculo::novo("+55 (11) 98765-4321").expect("número válido");
    assert_eq!(v.numero(), NUMERO, "o número é normalizado uma única vez");
    assert_eq!(
        v.estado(),
        Estado::Pendente,
        "pareado ainda não é conectado"
    );
    assert!(!v.ativo(), "nada começa pareando");
}

#[test]
fn evento_antes_de_iniciar_e_recusado_sem_efeito() {
    let mut v = Vinculo::novo(NUMERO).unwrap();
    assert_eq!(v.aplicar(&status("done")), Err(RecusaVinculo::NaoIniciado));
    assert_eq!(v.estado(), Estado::Pendente);
    assert_eq!(*v.fase(), FaseQr::Conectando);
}

#[test]
fn qr_atualiza_a_fase_e_done_vincula_o_numero_pareado() {
    let mut v = Vinculo::novo(NUMERO).unwrap();
    v.iniciar();
    assert!(v.ativo());
    assert_eq!(v.aplicar(&qr(2)), Ok(()));
    assert_eq!(*v.fase(), FaseQr::AguardandoQr { attempt: 2, max: 4 });
    assert_eq!(v.estado(), Estado::Pendente, "ler o QR não conecta");

    assert_eq!(v.aplicar(&status("done")), Ok(()));
    assert_eq!(*v.fase(), FaseQr::Concluido);
    assert!(!v.ativo(), "done encerra o pareamento");
    assert_eq!(
        v.estado(),
        Estado::Conectado,
        "vinculado, sem conversa aprovada"
    );
    assert_eq!(v.situacao().canal(), WHATSAPP);
}

#[test]
fn falha_encerra_o_pareamento_e_nao_vincula() {
    let mut v = Vinculo::novo(NUMERO).unwrap();
    v.iniciar();
    let erro = EventoNdjson::Error {
        code: "qr_expired".to_owned(),
        message: None,
    };
    assert_eq!(v.aplicar(&erro), Ok(()));
    assert_eq!(
        *v.fase(),
        FaseQr::Falhou {
            code: "qr_expired".to_owned()
        }
    );
    assert!(!v.ativo());
    assert_eq!(v.estado(), Estado::Pendente, "falha não vincula nada");
    assert_eq!(
        v.aplicar(&status("done")),
        Err(RecusaVinculo::NaoIniciado),
        "um done atrasado depois da falha não pode parear"
    );
    assert_eq!(v.estado(), Estado::Pendente);
}

#[test]
fn falha_depois_de_vinculado_preserva_o_vinculo() {
    let mut v = Vinculo::novo(NUMERO).unwrap();
    v.iniciar();
    v.aplicar(&status("done")).unwrap();
    v.iniciar();
    v.aplicar(&EventoNdjson::Error {
        code: "bridge_crashed".to_owned(),
        message: None,
    })
    .unwrap();
    assert_eq!(
        v.estado(),
        Estado::Conectado,
        "um novo pareamento que falha não desfaz o vínculo existente"
    );
}

#[test]
fn cancelar_impede_vinculo_posterior() {
    let mut v = Vinculo::novo(NUMERO).unwrap();
    v.iniciar();
    v.aplicar(&qr(1)).unwrap();
    v.cancelar();
    assert!(!v.ativo());
    assert_eq!(v.aplicar(&status("done")), Err(RecusaVinculo::NaoIniciado));
    assert_eq!(v.estado(), Estado::Pendente);
}

#[test]
fn cancelar_depois_de_concluido_nao_desfaz_o_vinculo() {
    let mut v = Vinculo::novo(NUMERO).unwrap();
    v.iniciar();
    v.aplicar(&status("done")).unwrap();
    v.cancelar();
    assert_eq!(v.estado(), Estado::Conectado);
}

#[test]
fn eventos_sem_fase_nao_mudam_nada_e_desconectar_limpa_o_vinculo() {
    let mut v = Vinculo::novo(NUMERO).unwrap();
    v.iniciar();
    v.aplicar(&qr(1)).unwrap();
    let antes = v.fase().clone();
    v.aplicar(&EventoNdjson::Log {
        message: Some("aguardando leitura".to_owned()),
    })
    .unwrap();
    v.aplicar(&EventoNdjson::Desconhecido).unwrap();
    assert_eq!(*v.fase(), antes);

    v.aplicar(&status("done")).unwrap();
    v.desconectar();
    assert_eq!(v.estado(), Estado::Pendente);
    assert!(!v.ativo());
}

#[test]
fn iniciar_de_novo_reinicia_a_fase_e_preserva_o_numero() {
    let mut v = Vinculo::novo(NUMERO).unwrap();
    v.iniciar();
    v.aplicar(&qr(3)).unwrap();
    v.iniciar();
    assert!(v.ativo());
    assert_eq!(*v.fase(), FaseQr::Conectando);
    assert_eq!(v.numero(), NUMERO);
}

#[test]
fn situacao_pulado_recusa_o_vinculo() {
    let mut v = Vinculo::novo(NUMERO).unwrap();
    // Um canal marcado como pulado não vira escolhido por um evento tardio.
    *v.situacao_mut() = Situacao::pulado(WHATSAPP);
    v.iniciar();
    assert_eq!(
        v.aplicar(&status("done")),
        Err(RecusaVinculo::CanalNaoEscolhido),
        "done não pode promover um canal pulado"
    );
    assert_eq!(v.estado(), Estado::NaoConfigurado);
}

// ── Vista para a tela do Setup (S89) ────────────────────────────────────────
//
// A tela desenha o QR a partir da MATRIZ e decide o passo pelos códigos
// estáveis; nunca pelo texto. Enquanto o pareamento está ativo, o snapshot tem
// de refletir a fase corrente; depois de concluir/cancelar, a matriz sai da
// vista (não pode ficar um QR morto na tela).

#[test]
fn vista_ativa_traz_fase_qr_e_codigos() {
    let mut v = Vinculo::novo(NUMERO).unwrap();
    v.iniciar();
    v.aplicar(&qr(2)).unwrap();
    let vista = v.vista();
    assert_eq!(vista.fase, "aguardando_qr");
    assert_eq!(vista.estado, "pendente");
    assert!(vista.ativo);
    assert_eq!(vista.numero, v.numero());
    assert_eq!(vista.codigo_falha, None);
    let m = vista.qr.expect("QR ativo tem matriz");
    assert_eq!((m.tentativa, m.max, m.largura), (2, 4, 33));
    assert_eq!(m.modulos.len(), 33);
}

#[test]
fn vista_apos_falha_traz_codigo_e_sem_matriz() {
    let mut v = Vinculo::novo(NUMERO).unwrap();
    v.iniciar();
    v.aplicar(&qr(1)).unwrap();
    v.aplicar(&EventoNdjson::Error {
        code: "session_timeout".to_owned(),
        message: Option::None,
    })
    .unwrap();
    let vista = v.vista();
    assert_eq!(vista.fase, "falhou");
    assert_eq!(vista.codigo_falha.as_deref(), Some("session_timeout"));
    assert!(vista.qr.is_none(), "QR morto não fica na tela");
    assert!(!vista.ativo);
    assert_eq!(vista.estado, "pendente");
}

#[test]
fn vista_apos_done_esta_conectada_sem_matriz() {
    let mut v = Vinculo::novo(NUMERO).unwrap();
    v.iniciar();
    v.aplicar(&qr(1)).unwrap();
    v.aplicar(&status("done")).unwrap();
    let vista = v.vista();
    assert_eq!(vista.fase, "concluido");
    assert_eq!(vista.estado, "conectado", "parear não é conversa aprovada");
    assert!(vista.qr.is_none());
    assert!(!vista.ativo);
}

#[test]
fn vista_muda_de_fase_sem_qr_limpa_a_matriz() {
    let mut v = Vinculo::novo(NUMERO).unwrap();
    v.iniciar();
    v.aplicar(&qr(1)).unwrap();
    v.aplicar(&status("authenticated")).unwrap();
    let vista = v.vista();
    assert_eq!(vista.fase, "autenticado");
    assert!(vista.qr.is_none(), "fora do QR não há matriz a desenhar");
    assert!(vista.ativo, "sincronizar ainda é o mesmo pareamento");
}

#[test]
fn vista_cancelada_limpa_matriz_e_preserva_numero() {
    let mut v = Vinculo::novo(NUMERO).unwrap();
    v.iniciar();
    v.aplicar(&qr(1)).unwrap();
    v.cancelar();
    let vista = v.vista();
    assert!(!vista.ativo);
    assert!(vista.qr.is_none());
    assert_eq!(vista.fase, "aguardando_qr", "a fase não regride sozinha");
    assert_eq!(vista.numero, v.numero());
}

#[test]
fn vista_serializa_com_codigos_estaveis() {
    let mut v = Vinculo::novo(NUMERO).unwrap();
    v.iniciar();
    v.aplicar(&qr(1)).unwrap();
    let json = serde_json::to_value(v.vista()).expect("serializa");
    let obj = json.as_object().expect("objeto");
    for chave in ["fase", "estado", "ativo", "numero", "codigo_falha", "qr"] {
        assert!(obj.contains_key(chave), "campo {chave} ausente: {json}");
    }
    assert_eq!(obj["qr"]["tentativa"], 1);
}
