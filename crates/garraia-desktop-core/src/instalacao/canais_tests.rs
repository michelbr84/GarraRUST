//! Testes do contrato de canais do Setup (#2091, S08).
//!
//! Rede, QR e bridge são da casca. Aqui prova-se o que a tela pode afirmar:
//! quais canais aparecem, o que é um token de bot, quem vira dono, e que
//! "conectado" não é "conversa aprovada".

use super::canais::*;

/// Segredo fictício, montado em tempo de teste para não parecer um token
/// real a quem varre o repositório atrás de credenciais.
fn segredo() -> String {
    "x".repeat(35)
}

/// Token com a forma do BotFather (`<id>:<segredo>`).
fn token() -> String {
    format!("123456789:{}", segredo())
}

// ---------------------------------------------------------------------------
// Picker
// ---------------------------------------------------------------------------

fn capacidade(id: &str, adaptador: bool, teste: bool) -> Capacidade {
    Capacidade {
        id: id.to_owned(),
        adaptador,
        teste,
    }
}

fn ids(opcoes: &[Opcao]) -> Vec<&str> {
    opcoes.iter().map(|o| o.id.as_str()).collect()
}

#[test]
fn os_tres_caminhos_iniciais_sempre_aparecem() {
    let opcoes = oferecer(&[]);
    assert_eq!(ids(&opcoes), vec![CHAT_LOCAL, TELEGRAM, WHATSAPP]);
    assert!(opcoes.iter().all(|o| o.inicial));
}

#[test]
fn outro_canal_so_aparece_com_adaptador_e_teste() {
    let opcoes = oferecer(&[
        capacidade("discord", true, true),
        capacidade("slack", true, false),
        capacidade("imessage", false, true),
        capacidade("  ", true, true),
    ]);
    assert_eq!(
        ids(&opcoes),
        vec![CHAT_LOCAL, TELEGRAM, WHATSAPP, "discord"]
    );
    assert!(!opcoes[3].inicial);
}

#[test]
fn capacidade_declarada_nao_duplica_linha() {
    let opcoes = oferecer(&[
        capacidade(TELEGRAM, true, true),
        capacidade("discord", true, true),
        capacidade("discord", true, true),
    ]);
    assert_eq!(
        ids(&opcoes),
        vec![CHAT_LOCAL, TELEGRAM, WHATSAPP, "discord"]
    );
    assert!(opcoes[1].inicial, "o Telegram continua caminho inicial");
}

// ---------------------------------------------------------------------------
// Token do bot
// ---------------------------------------------------------------------------

#[test]
fn token_do_botfather_tem_forma_valida() {
    assert_eq!(validar_token_bot(&token()), Ok(()));
    assert_eq!(validar_token_bot(&format!("  {}\n", token())), Ok(()));
    assert_eq!(
        validar_token_bot(&format!("1:{}", "aB3_-".repeat(6))),
        Ok(())
    );
}

#[test]
fn chave_de_provedor_nao_e_token_de_bot() {
    for chave in [
        "sk-proj-abcdefghijklmnopqrstuvwxyz0123456789",
        "sk-ant-api03-abcdefghijklmnopqrstuvwxyz012345",
        "sk-or-v1-abcdefghijklmnopqrstuvwxyz0123456789",
        "gsk_abcdefghijklmnopqrstuvwxyz0123456789",
    ] {
        assert_eq!(
            validar_token_bot(chave),
            Err(ErroToken::PareceChaveDeProvedor),
            "{chave}"
        );
    }
}

#[test]
fn token_malformado_e_recusado_antes_da_rede() {
    assert_eq!(validar_token_bot("   "), Err(ErroToken::Vazio));
    let s = segredo();
    for ruim in [
        s.clone(),
        format!("abc:{s}"),
        format!(":{s}"),
        "123456789:curto".to_owned(),
        format!("123456789:{} {}", &s[..15], &s[15..]),
        format!("123456789:{s}:extra"),
        format!("123456789:{}", "x".repeat(65)),
        format!("123456789012345678901:{s}"),
    ] {
        assert_eq!(
            validar_token_bot(&ruim),
            Err(ErroToken::FormatoInvalido),
            "{ruim}"
        );
    }
}

// ---------------------------------------------------------------------------
// getMe
// ---------------------------------------------------------------------------

const GET_ME_OK: &str = r#"{"ok":true,"result":{"id":123456789,"is_bot":true,"first_name":"Garra","username":"garra_teste_bot"}}"#;

#[test]
fn get_me_de_um_bot_valida_o_token() {
    assert_eq!(
        verificar_get_me(200, GET_ME_OK),
        Ok(Bot {
            id: 123_456_789,
            usuario: "garra_teste_bot".to_owned(),
        })
    );
}

#[test]
fn token_recusado_e_token_invalido() {
    let corpo = r#"{"ok":false,"error_code":401,"description":"Unauthorized"}"#;
    assert_eq!(
        verificar_get_me(401, corpo),
        Err(FalhaTelegram::TokenInvalido)
    );
    assert_eq!(
        verificar_get_me(404, r#"{"ok":false,"error_code":404}"#),
        Err(FalhaTelegram::TokenInvalido)
    );
    // Proxy que achata o status para 200 não transforma recusa em sucesso.
    assert_eq!(
        verificar_get_me(200, corpo),
        Err(FalhaTelegram::TokenInvalido)
    );
}

#[test]
fn status_200_sem_bot_nao_valida() {
    assert_eq!(
        verificar_get_me(200, "<html>login do wifi</html>"),
        Err(FalhaTelegram::RespostaInvalida)
    );
    assert_eq!(
        verificar_get_me(200, r#"{"ok":true}"#),
        Err(FalhaTelegram::RespostaInvalida)
    );
    assert_eq!(
        verificar_get_me(
            200,
            r#"{"result":{"id":1,"is_bot":true,"username":"x_bot"}}"#
        ),
        Err(FalhaTelegram::RespostaInvalida),
        "sem `ok: true` nao e resposta da API"
    );
    assert_eq!(
        verificar_get_me(
            200,
            r#"{"ok":true,"result":{"id":1,"is_bot":true,"username":" "}}"#
        ),
        Err(FalhaTelegram::RespostaInvalida)
    );
}

#[test]
fn conta_de_pessoa_nao_e_bot() {
    let corpo = r#"{"ok":true,"result":{"id":42,"is_bot":false,"username":"alguem"}}"#;
    assert_eq!(verificar_get_me(200, corpo), Err(FalhaTelegram::NaoEBot));
}

#[test]
fn falha_do_servidor_nao_condena_o_token() {
    assert_eq!(verificar_get_me(502, ""), Err(FalhaTelegram::Servidor));
    assert_eq!(verificar_get_me(429, "{}"), Err(FalhaTelegram::Servidor));
}

// ---------------------------------------------------------------------------
// Associação do dono
// ---------------------------------------------------------------------------

fn bot() -> Bot {
    Bot {
        id: 123_456_789,
        usuario: "garra_teste_bot".to_owned(),
    }
}

fn inicio(codigo: &str, usuario_id: i64) -> Inicio {
    Inicio {
        codigo: codigo.to_owned(),
        usuario_id,
        chat_id: usuario_id,
        chat_privado: true,
        remetente_e_bot: false,
    }
}

#[test]
fn codigo_fraco_nao_abre_associacao() {
    assert_eq!(
        Associacao::aguardar(bot(), "abc"),
        Err(ErroAssociacao::CodigoFraco)
    );
    // O código vai no parâmetro `start` do link: nada que quebre a URL.
    for ruim in ["abc def", "abcdef&x=1", "código1", &"a".repeat(65)] {
        assert_eq!(
            Associacao::aguardar(bot(), ruim),
            Err(ErroAssociacao::CodigoFraco),
            "{ruim}"
        );
    }
}

#[test]
fn bot_nao_iniciado_nao_autoriza_ninguem() {
    let associacao = Associacao::aguardar(bot(), "k7Qp2x9Z").unwrap();
    assert_eq!(associacao.dono(), None);
    assert!(!associacao.autoriza(1001, 1001));
    assert_eq!(
        associacao.link_de_inicio(),
        "https://t.me/garra_teste_bot?start=k7Qp2x9Z"
    );
}

#[test]
fn start_com_o_codigo_associa_o_dono() {
    let mut associacao = Associacao::aguardar(bot(), "k7Qp2x9Z").unwrap();
    let dono = associacao
        .registrar_start(&inicio("k7Qp2x9Z", 1001))
        .unwrap();
    assert_eq!(
        dono,
        Dono {
            usuario_id: 1001,
            chat_id: 1001
        }
    );
    assert!(associacao.autoriza(1001, 1001));
    assert!(!associacao.autoriza(2002, 2002), "chat nao autorizado");
    assert!(!associacao.autoriza(1001, -500), "dono em outro chat");
}

#[test]
fn start_sem_o_codigo_certo_nao_associa() {
    let mut associacao = Associacao::aguardar(bot(), "k7Qp2x9Z").unwrap();
    assert_eq!(
        associacao.registrar_start(&inicio("", 1001)),
        Err(ErroAssociacao::CodigoDivergente)
    );
    assert_eq!(
        associacao.registrar_start(&inicio("k7Qp2x9z", 1001)),
        Err(ErroAssociacao::CodigoDivergente)
    );
    assert_eq!(associacao.dono(), None);
}

#[test]
fn start_em_grupo_ou_de_bot_nao_associa() {
    let mut associacao = Associacao::aguardar(bot(), "k7Qp2x9Z").unwrap();
    let mut em_grupo = inicio("k7Qp2x9Z", 1001);
    em_grupo.chat_privado = false;
    em_grupo.chat_id = -100_200;
    assert_eq!(
        associacao.registrar_start(&em_grupo),
        Err(ErroAssociacao::ChatNaoPrivado)
    );
    let mut de_bot = inicio("k7Qp2x9Z", 3003);
    de_bot.remetente_e_bot = true;
    assert_eq!(
        associacao.registrar_start(&de_bot),
        Err(ErroAssociacao::RemetenteBot)
    );
    assert_eq!(associacao.dono(), None);
}

#[test]
fn codigo_ja_usado_nao_troca_o_dono() {
    let mut associacao = Associacao::aguardar(bot(), "k7Qp2x9Z").unwrap();
    let dono = associacao
        .registrar_start(&inicio("k7Qp2x9Z", 1001))
        .unwrap();
    // O mesmo dono repetindo é idempotente.
    assert_eq!(
        associacao.registrar_start(&inicio("k7Qp2x9Z", 1001)),
        Ok(dono)
    );
    // Outra pessoa com o código vazado não herda o vínculo.
    assert_eq!(
        associacao.registrar_start(&inicio("k7Qp2x9Z", 2002)),
        Err(ErroAssociacao::JaAssociado)
    );
    assert_eq!(associacao.dono(), Some(dono));
}

// ---------------------------------------------------------------------------
// Acesso
// ---------------------------------------------------------------------------

#[test]
fn canal_pareado_nasce_restrito() {
    assert_eq!(Acesso::default(), Acesso::Restrito);
}

#[test]
fn abrir_o_canal_exige_confirmacao() {
    assert_eq!(
        escolher_acesso(Acesso::Aberto, false),
        Err(ErroAcesso::AberturaSemConfirmacao)
    );
    assert_eq!(escolher_acesso(Acesso::Aberto, true), Ok(Acesso::Aberto));
    assert_eq!(
        escolher_acesso(Acesso::Restrito, false),
        Ok(Acesso::Restrito)
    );
}

// ---------------------------------------------------------------------------
// Prova de conversa
// ---------------------------------------------------------------------------

fn evento(correlacao: &str, chat: &str, fase: Fase) -> Evento {
    Evento {
        correlacao: correlacao.to_owned(),
        chat: chat.to_owned(),
        fase,
    }
}

fn prova_fechada() -> Prova {
    let mut prova = Prova::abrir("t-1", "1001").unwrap();
    for fase in [Fase::Recebida, Fase::Processada, Fase::Respondida] {
        prova.registrar(&evento("t-1", "1001", fase)).unwrap();
    }
    prova
}

#[test]
fn prova_sem_correlacao_ou_chat_nao_abre() {
    assert!(Prova::abrir(" ", "1001").is_none());
    assert!(Prova::abrir("t-1", "").is_none());
}

#[test]
fn prova_fecha_com_as_tres_etapas_em_ordem() {
    let mut prova = Prova::abrir("t-1", "1001").unwrap();
    prova
        .registrar(&evento("t-1", "1001", Fase::Recebida))
        .unwrap();
    assert!(!prova.aprovada(), "recebida nao e resposta");
    prova
        .registrar(&evento("t-1", "1001", Fase::Processada))
        .unwrap();
    assert!(!prova.aprovada(), "processada nao e resposta");
    prova
        .registrar(&evento("t-1", "1001", Fase::Respondida))
        .unwrap();
    assert!(prova.aprovada());
}

#[test]
fn evento_de_outra_conversa_nao_entra_na_prova() {
    let mut prova = Prova::abrir("t-1", "1001").unwrap();
    assert_eq!(
        prova.registrar(&evento("t-2", "1001", Fase::Recebida)),
        Err(Recusa::OutraCorrelacao)
    );
    assert_eq!(
        prova.registrar(&evento("t-1", "2002", Fase::Recebida)),
        Err(Recusa::OutroChat)
    );
    prova
        .registrar(&evento("t-1", "1001", Fase::Recebida))
        .unwrap();
    prova
        .registrar(&evento("t-1", "1001", Fase::Processada))
        .unwrap();
    // A resposta foi para outro chat: a conversa de teste não fechou.
    assert_eq!(
        prova.registrar(&evento("t-1", "2002", Fase::Respondida)),
        Err(Recusa::OutroChat)
    );
    assert!(!prova.aprovada());
}

#[test]
fn resposta_sem_recebimento_e_fora_de_ordem() {
    let mut prova = Prova::abrir("t-1", "1001").unwrap();
    assert_eq!(
        prova.registrar(&evento("t-1", "1001", Fase::Respondida)),
        Err(Recusa::ForaDeOrdem)
    );
    prova
        .registrar(&evento("t-1", "1001", Fase::Recebida))
        .unwrap();
    assert_eq!(
        prova.registrar(&evento("t-1", "1001", Fase::Respondida)),
        Err(Recusa::ForaDeOrdem)
    );
    assert_eq!(
        prova.registrar(&evento("t-1", "1001", Fase::Recebida)),
        Err(Recusa::Duplicado)
    );
    assert!(!prova.aprovada());
}

#[test]
fn evento_depois_da_prova_fechada_e_duplicado() {
    let mut prova = prova_fechada();
    assert_eq!(
        prova.registrar(&evento("t-1", "1001", Fase::Respondida)),
        Err(Recusa::Duplicado)
    );
    assert!(prova.aprovada());
}

// ---------------------------------------------------------------------------
// Estado e resumo
// ---------------------------------------------------------------------------

#[test]
fn conectado_nao_e_conversa_aprovada() {
    let mut canal = Situacao::escolhido();
    assert_eq!(canal.estado(), Estado::Pendente);
    canal.conectar();
    assert_eq!(canal.estado(), Estado::Conectado);

    let mut incompleta = Prova::abrir("t-1", "1001").unwrap();
    incompleta
        .registrar(&evento("t-1", "1001", Fase::Recebida))
        .unwrap();
    canal.aprovar(&incompleta);
    assert_eq!(canal.estado(), Estado::Conectado);

    canal.aprovar(&prova_fechada());
    assert_eq!(canal.estado(), Estado::ConversaAprovada);
}

#[test]
fn prova_nao_aprova_canal_sem_vinculo() {
    let mut pendente = Situacao::escolhido();
    pendente.aprovar(&prova_fechada());
    assert_eq!(pendente.estado(), Estado::Pendente);
    // A prova apresentada antes do vínculo não fica guardada para depois.
    pendente.conectar();
    assert_eq!(pendente.estado(), Estado::Conectado);

    let mut pulado = Situacao::pulado();
    pulado.conectar();
    pulado.aprovar(&prova_fechada());
    assert_eq!(pulado.estado(), Estado::NaoConfigurado);
}

#[test]
fn refazer_o_teste_preserva_o_vinculo_e_desconectar_derruba_tudo() {
    let mut canal = Situacao::escolhido();
    canal.conectar();
    canal.aprovar(&prova_fechada());

    canal.refazer_teste();
    assert_eq!(canal.estado(), Estado::Conectado);

    canal.aprovar(&prova_fechada());
    canal.desconectar();
    assert_eq!(canal.estado(), Estado::Pendente);
    // Reconectar não ressuscita a prova antiga.
    canal.conectar();
    assert_eq!(canal.estado(), Estado::Conectado);
}

#[test]
fn resumo_distingue_pulado_pendente_e_aprovado() {
    let so_local = Resumo::de(&Situacao::pulado(), &Situacao::pulado());
    assert!(so_local.so_chat_local());
    assert!(!so_local.tem_pendencia(), "pulado nao e pendencia");

    let mut telegram = Situacao::escolhido();
    telegram.conectar();
    let resumo = Resumo::de(&telegram, &Situacao::pulado());
    assert_eq!(resumo.telegram, Estado::Conectado);
    assert_eq!(resumo.whatsapp, Estado::NaoConfigurado);
    assert!(!resumo.so_chat_local());
    assert!(resumo.tem_pendencia(), "conectado sem conversa e pendencia");

    telegram.aprovar(&prova_fechada());
    let resumo = Resumo::de(&telegram, &Situacao::escolhido());
    assert!(
        resumo.tem_pendencia(),
        "o WhatsApp escolhido segue pendente"
    );
    let resumo = Resumo::de(&telegram, &Situacao::pulado());
    assert!(!resumo.tem_pendencia());
}

// ---------------------------------------------------------------------------
// Executor
// ---------------------------------------------------------------------------

#[test]
fn garra_cloud_nao_sobe_ponte_local() {
    assert!(inicia_ponte_local(Executor::Local));
    assert!(!inicia_ponte_local(Executor::Nuvem));
}
