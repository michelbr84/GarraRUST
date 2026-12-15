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
use crate::instalacao::canais_pareamento::{
    RecusaVinculo, Vinculo, codigo_de_modo, modo_de_codigo,
};
use crate::onboarding::{EventoNdjson, FaseQr, Modo};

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
            Vinculo::novo(invalido, Modo::Proprio).is_err(),
            "aceitou o número inválido {invalido:?}"
        );
    }
    let v = Vinculo::novo("+55 (11) 98765-4321", Modo::Proprio).expect("número válido");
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
    let mut v = Vinculo::novo(NUMERO, Modo::Proprio).unwrap();
    assert_eq!(v.aplicar(&status("done")), Err(RecusaVinculo::NaoIniciado));
    assert_eq!(v.estado(), Estado::Pendente);
    assert_eq!(*v.fase(), FaseQr::Conectando);
}

#[test]
fn qr_atualiza_a_fase_e_done_vincula_o_numero_pareado() {
    let mut v = Vinculo::novo(NUMERO, Modo::Proprio).unwrap();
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
    let mut v = Vinculo::novo(NUMERO, Modo::Proprio).unwrap();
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
    let mut v = Vinculo::novo(NUMERO, Modo::Proprio).unwrap();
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
    let mut v = Vinculo::novo(NUMERO, Modo::Proprio).unwrap();
    v.iniciar();
    v.aplicar(&qr(1)).unwrap();
    v.cancelar();
    assert!(!v.ativo());
    assert_eq!(v.aplicar(&status("done")), Err(RecusaVinculo::NaoIniciado));
    assert_eq!(v.estado(), Estado::Pendente);
}

#[test]
fn cancelar_depois_de_concluido_nao_desfaz_o_vinculo() {
    let mut v = Vinculo::novo(NUMERO, Modo::Proprio).unwrap();
    v.iniciar();
    v.aplicar(&status("done")).unwrap();
    v.cancelar();
    assert_eq!(v.estado(), Estado::Conectado);
}

#[test]
fn eventos_sem_fase_nao_mudam_nada_e_desconectar_limpa_o_vinculo() {
    let mut v = Vinculo::novo(NUMERO, Modo::Proprio).unwrap();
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
    let mut v = Vinculo::novo(NUMERO, Modo::Proprio).unwrap();
    v.iniciar();
    v.aplicar(&qr(3)).unwrap();
    v.iniciar();
    assert!(v.ativo());
    assert_eq!(*v.fase(), FaseQr::Conectando);
    assert_eq!(v.numero(), NUMERO);
}

#[test]
fn situacao_pulado_recusa_o_vinculo() {
    let mut v = Vinculo::novo(NUMERO, Modo::Proprio).unwrap();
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
    let mut v = Vinculo::novo(NUMERO, Modo::Proprio).unwrap();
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
    let mut v = Vinculo::novo(NUMERO, Modo::Proprio).unwrap();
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
    let mut v = Vinculo::novo(NUMERO, Modo::Proprio).unwrap();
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
    let mut v = Vinculo::novo(NUMERO, Modo::Proprio).unwrap();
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
    let mut v = Vinculo::novo(NUMERO, Modo::Proprio).unwrap();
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
    let mut v = Vinculo::novo(NUMERO, Modo::Proprio).unwrap();
    v.iniciar();
    v.aplicar(&qr(1)).unwrap();
    let json = serde_json::to_value(v.vista()).expect("serializa");
    let obj = json.as_object().expect("objeto");
    for chave in [
        "fase",
        "estado",
        "ativo",
        "numero",
        "codigo_falha",
        "qr",
        "modo",
        "qr_expirou",
    ] {
        assert!(obj.contains_key(chave), "campo {chave} ausente: {json}");
    }
    assert_eq!(obj["qr"]["tentativa"], 1);
    // Os dois campos novos chegam à tela pelo JSON, não pelo campo Rust: um
    // `rename`/`skip` do serde tem de reprovar aqui.
    assert_eq!(obj["modo"], "proprio");
    assert_eq!(obj["qr_expirou"], false);

    v.aplicar(&qr_depois_de_expirar(2, true)).unwrap();
    let json = serde_json::to_value(v.vista()).expect("serializa");
    assert_eq!(json["qr_expirou"], true);
}

#[test]
fn codigo_do_modo_vai_e_volta_e_valor_desconhecido_nao_vira_modo() {
    for modo in [Modo::Proprio, Modo::Dedicado] {
        assert_eq!(modo_de_codigo(codigo_de_modo(modo)), Some(modo));
    }
    // A casca recusa em vez de escolher: nada de caixa, espaço ou vazio
    // virando um modo "parecido".
    for estranho in ["", "Proprio", "DEDICADO", " proprio", "dedicado ", "outro"] {
        assert_eq!(modo_de_codigo(estranho), None, "{estranho:?}");
    }
}

#[test]
fn marca_de_expiracao_nao_sobrevive_a_falha_nem_a_desconexao() {
    let mut v = Vinculo::novo(NUMERO, Modo::Proprio).unwrap();
    v.iniciar();
    v.aplicar(&qr_depois_de_expirar(2, true)).unwrap();
    v.aplicar(&EventoNdjson::Error {
        code: "session_timeout".to_owned(),
        message: None,
    })
    .unwrap();
    assert_eq!(v.vista().fase, "falhou");
    assert!(
        !v.vista().qr_expirou,
        "pareamento que falhou nao segue avisando de QR expirado"
    );

    let mut v = Vinculo::novo(NUMERO, Modo::Proprio).unwrap();
    v.iniciar();
    v.aplicar(&qr_depois_de_expirar(2, true)).unwrap();
    v.desconectar();
    let vista = v.vista();
    assert!(!vista.qr_expirou, "desconectado nao carrega marca de QR");
    assert!(vista.qr.is_none(), "desconectar nao deixa matriz na tela");
}

fn qr_depois_de_expirar(attempt: u32, previous_expired: bool) -> EventoNdjson {
    EventoNdjson::Qr {
        attempt,
        max_attempts: 4,
        previous_expired,
        width: 3,
        modules: vec!["101".to_owned(), "010".to_owned(), "111".to_owned()],
    }
}

#[test]
fn modo_escolhido_chega_a_tela_com_codigo_estavel() {
    let dedicado = Vinculo::novo(NUMERO, Modo::Dedicado).expect("numero valido");
    assert_eq!(dedicado.vista().modo, "dedicado");
    let proprio = Vinculo::novo(NUMERO, Modo::Proprio).expect("numero valido");
    assert_eq!(proprio.vista().modo, "proprio");
    // O modo e uma escolha da tela: nao muda numero, estado nem cria vinculo.
    assert_eq!(proprio.vista().numero, NUMERO);
    assert_eq!(proprio.vista().estado, "pendente");
    assert_eq!(proprio.vista().fase, "conectando");
}

#[test]
fn qr_expirado_marca_a_vista_e_um_qr_novo_limpa_a_marca() {
    let mut v = Vinculo::novo(NUMERO, Modo::Proprio).unwrap();
    v.iniciar();
    assert!(!v.vista().qr_expirou, "nenhum QR ainda: nada expirou");
    v.aplicar(&qr_depois_de_expirar(2, true)).unwrap();
    assert!(
        v.vista().qr_expirou,
        "a tela precisa saber que o QR anterior expirou"
    );
    assert_eq!(v.vista().fase, "aguardando_qr");
    assert_eq!(v.vista().qr.as_ref().map(|q| q.tentativa), Some(2));
    v.aplicar(&qr_depois_de_expirar(3, false)).unwrap();
    assert!(!v.vista().qr_expirou, "QR novo limpa a marca");
}

#[test]
fn marca_de_expiracao_nao_sobrevive_ao_cancelamento_nem_ao_done() {
    let mut v = Vinculo::novo(NUMERO, Modo::Proprio).unwrap();
    v.iniciar();
    v.aplicar(&qr_depois_de_expirar(2, true)).unwrap();
    v.cancelar();
    assert!(
        !v.vista().qr_expirou,
        "QR cancelado nao continua expirado na tela"
    );

    let mut v = Vinculo::novo(NUMERO, Modo::Proprio).unwrap();
    v.iniciar();
    v.aplicar(&qr_depois_de_expirar(2, true)).unwrap();
    v.aplicar(&status("done")).unwrap();
    assert!(
        !v.vista().qr_expirou,
        "pareado nao carrega marca de QR antigo"
    );
    assert_eq!(v.estado(), Estado::Conectado);
}

#[test]
fn trocar_de_modo_refaz_o_vinculo_porque_a_politica_muda() {
    let mut v = Vinculo::novo(NUMERO, Modo::Proprio).unwrap();
    v.iniciar();
    v.aplicar(&status("done")).unwrap();
    assert_eq!(v.estado(), Estado::Conectado);

    // Mesmo modo: nada muda — repetir a escolha nao derruba o vinculo.
    v.trocar_modo(Modo::Proprio);
    assert_eq!(v.estado(), Estado::Conectado);
    assert_eq!(v.vista().modo, "proprio");

    // Modo diferente: o numero passa a ter outro papel (proprio x dedicado),
    // entao o vinculo e a prova anteriores nao valem para a nova politica.
    v.trocar_modo(Modo::Dedicado);
    assert_eq!(v.vista().modo, "dedicado");
    assert_eq!(v.vista().numero, NUMERO);
    assert_eq!(v.estado(), Estado::Pendente);
    assert!(!v.ativo(), "trocar de modo nao deixa pareamento aberto");

    // A matriz e a marca de expiracao sao do pareamento do modo antigo: a
    // troca nao pode deixa-las na tela sob o modo novo.
    let mut v = Vinculo::novo(NUMERO, Modo::Proprio).unwrap();
    v.iniciar();
    v.aplicar(&qr_depois_de_expirar(2, true)).unwrap();
    v.trocar_modo(Modo::Dedicado);
    let vista = v.vista();
    assert!(vista.qr.is_none(), "QR do modo antigo nao fica na tela");
    assert!(!vista.qr_expirou);
}

// ── Geração do processo de pareamento (#2091) ──────────────────────────────
//
// A casca lança um sidecar por pareamento e pode ter dois vivos ao mesmo
// tempo: clicar em "Iniciar" de novo sobe o processo novo antes de o antigo
// terminar. O vínculo é um só. Sem separar as linhas por processo, o `done`
// ainda no buffer do antigo vincula o pareamento novo, e o fim do antigo é
// lido como fim do corrente.

#[test]
fn evento_de_processo_antigo_nao_toca_o_pareamento_novo() {
    let mut v = Vinculo::novo(NUMERO, Modo::Proprio).unwrap();
    v.iniciar_geracao(1);
    v.aplicar_da_geracao(1, &qr(1)).unwrap();
    // Reinício: o processo 2 já é o corrente e o 1 ainda despeja o buffer.
    v.iniciar_geracao(2);
    assert_eq!(
        v.aplicar_da_geracao(1, &status("done")),
        Err(RecusaVinculo::DeOutraGeracao),
        "o done do processo antigo não pode concluir o pareamento novo"
    );
    assert_eq!(v.estado(), Estado::Pendente);
    assert!(v.ativo(), "o pareamento novo segue em andamento");
    assert_eq!(*v.fase(), FaseQr::Conectando);

    v.aplicar_da_geracao(2, &status("done")).unwrap();
    assert_eq!(v.estado(), Estado::Conectado);
}

#[test]
fn falha_de_processo_antigo_nao_derruba_o_pareamento_novo() {
    let mut v = Vinculo::novo(NUMERO, Modo::Proprio).unwrap();
    v.iniciar_geracao(1);
    v.iniciar_geracao(2);
    v.aplicar_da_geracao(2, &qr(1)).unwrap();
    assert_eq!(
        v.aplicar_da_geracao(
            1,
            &EventoNdjson::Error {
                code: "bridge_crashed".to_owned(),
                message: None,
            }
        ),
        Err(RecusaVinculo::DeOutraGeracao)
    );
    assert!(v.ativo());
    assert!(v.vista().qr.is_some(), "o QR do processo corrente fica");
}

#[test]
fn processo_que_morre_sem_concluir_para_o_pareamento() {
    let mut v = Vinculo::novo(NUMERO, Modo::Proprio).unwrap();
    v.iniciar_geracao(7);
    v.aplicar_da_geracao(7, &qr(2)).unwrap();

    assert!(v.encerrar(7), "o fim do processo corrente muda a vista");
    let vista = v.vista();
    assert!(!vista.ativo, "não há mais processo: nada está pareando");
    assert!(
        vista.qr.is_none(),
        "QR de processo morto não fica desenhado"
    );
    assert!(!vista.qr_expirou);
    assert_eq!(vista.estado, "pendente", "morrer não é vincular");
    assert_ne!(vista.fase, "falhou", "sem `error` não há código de falha");
    assert_ne!(vista.fase, "concluido");
    assert_eq!(
        v.aplicar_da_geracao(7, &status("done")),
        Err(RecusaVinculo::NaoIniciado),
        "linha que chega depois do fim do processo não vincula"
    );
}

#[test]
fn fim_de_processo_antigo_nao_para_o_pareamento_novo() {
    let mut v = Vinculo::novo(NUMERO, Modo::Proprio).unwrap();
    v.iniciar_geracao(1);
    v.iniciar_geracao(2);
    v.aplicar_da_geracao(2, &qr(1)).unwrap();

    assert!(!v.encerrar(1), "o fim do antigo não é o fim do corrente");
    assert!(v.ativo());
    assert!(v.vista().qr.is_some());
    assert!(v.da_geracao(2));
    assert!(!v.da_geracao(1));
}

#[test]
fn fim_do_processo_depois_de_concluir_ou_cancelar_nao_muda_nada() {
    // `done` e depois o processo sai: o vínculo continua concluído.
    let mut v = Vinculo::novo(NUMERO, Modo::Proprio).unwrap();
    v.iniciar_geracao(3);
    v.aplicar_da_geracao(3, &status("done")).unwrap();
    let antes = v.clone();
    assert!(!v.encerrar(3));
    assert_eq!(v, antes);
    assert_eq!(v.vista().fase, "concluido");

    // Falha anunciada e depois o processo sai: o código de falha fica.
    let mut v = Vinculo::novo(NUMERO, Modo::Proprio).unwrap();
    v.iniciar_geracao(4);
    v.aplicar_da_geracao(
        4,
        &EventoNdjson::Error {
            code: "qr_expired".to_owned(),
            message: None,
        },
    )
    .unwrap();
    assert!(!v.encerrar(4));
    assert_eq!(v.vista().codigo_falha.as_deref(), Some("qr_expired"));

    // Cancelado pela pessoa: o fim do processo morto não é novidade.
    let mut v = Vinculo::novo(NUMERO, Modo::Proprio).unwrap();
    v.iniciar_geracao(5);
    v.cancelar();
    assert!(!v.encerrar(5));
}

#[test]
fn processo_que_morre_preserva_o_vinculo_ja_concluido() {
    let mut v = Vinculo::novo(NUMERO, Modo::Proprio).unwrap();
    v.iniciar_geracao(1);
    v.aplicar_da_geracao(1, &status("done")).unwrap();
    v.iniciar_geracao(2);
    assert!(v.encerrar(2));
    assert_eq!(
        v.estado(),
        Estado::Conectado,
        "um novo pareamento que morre não desfaz o vínculo existente"
    );
    assert!(!v.ativo());
}
