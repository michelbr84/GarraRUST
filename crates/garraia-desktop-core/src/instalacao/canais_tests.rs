//! Testes do contrato de canais do Setup (#2091, S08).
//!
//! Rede, QR e bridge são da casca. Aqui prova-se o que a tela pode afirmar:
//! quais canais aparecem, o que é um token de bot, quem vira dono, e que
//! "conectado" não é "conversa aprovada".

use super::canais::*;

const ID_DO_BOT: i64 = 123_456_789;

/// Segredo fictício, montado em tempo de teste para não parecer um token
/// real a quem varre o repositório atrás de credenciais.
fn segredo() -> String {
    "x".repeat(35)
}

/// Token com a forma do BotFather (`<id>:<segredo>`).
fn token() -> String {
    format!("{ID_DO_BOT}:{}", segredo())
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
fn token_do_botfather_devolve_o_id_do_bot() {
    assert_eq!(validar_token_bot(&token()), Ok(ID_DO_BOT));
    assert_eq!(
        validar_token_bot(&format!("  {}\n", token())),
        Ok(ID_DO_BOT)
    );
    assert_eq!(
        validar_token_bot(&format!("1:{}", "aB3_-".repeat(6))),
        Ok(1)
    );
}

#[test]
fn chave_de_provedor_nao_e_token_de_bot() {
    // Só o prefixo é literal; o resto é enchimento, para a chave fictícia
    // não ter a forma de uma credencial real de provedor nenhum.
    for prefixo in [
        "sk-proj-",
        "sk-ant-",
        "sk-or-v1-",
        "sk_",
        "gsk_",
        "xai-",
        "AIza",
    ] {
        let chave = format!("{prefixo}{}", "0".repeat(40));
        assert_eq!(
            validar_token_bot(&chave),
            Err(ErroToken::PareceChaveDeProvedor),
            "{prefixo}"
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
        // 20 dígitos cabem na forma, mas não num id do Telegram.
        format!("99999999999999999999:{s}"),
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
fn get_me_do_bot_do_token_valida() {
    assert_eq!(
        verificar_get_me(ID_DO_BOT, 200, GET_ME_OK),
        Ok(Bot {
            id: ID_DO_BOT,
            usuario: "garra_teste_bot".to_owned(),
        })
    );
}

#[test]
fn resposta_de_outro_bot_nao_valida_o_token() {
    // Envelope perfeito, mas de um bot que não é o do token digitado: aceitar
    // mandaria o dono, com o código de associação, para o bot errado.
    let corpo = r#"{"ok":true,"result":{"id":99,"is_bot":true,"username":"bot_de_terceiro"}}"#;
    assert_eq!(
        verificar_get_me(ID_DO_BOT, 200, corpo),
        Err(FalhaTelegram::OutroBot)
    );
}

#[test]
fn token_recusado_e_token_invalido() {
    let corpo = r#"{"ok":false,"error_code":401,"description":"Unauthorized"}"#;
    assert_eq!(
        verificar_get_me(ID_DO_BOT, 401, corpo),
        Err(FalhaTelegram::TokenInvalido)
    );
    assert_eq!(
        verificar_get_me(ID_DO_BOT, 404, r#"{"ok":false,"error_code":404}"#),
        Err(FalhaTelegram::TokenInvalido)
    );
    // Proxy que achata o status para 200 não transforma recusa em sucesso.
    assert_eq!(
        verificar_get_me(ID_DO_BOT, 200, corpo),
        Err(FalhaTelegram::TokenInvalido)
    );
}

#[test]
fn status_200_sem_bot_nao_valida() {
    for corpo in [
        "<html>login do wifi</html>",
        r#"{"ok":true}"#,
        // Sem `ok: true` não é resposta da API.
        r#"{"result":{"id":123456789,"is_bot":true,"username":"garra_teste_bot"}}"#,
        r#"{"ok":true,"result":{"is_bot":true,"username":"garra_teste_bot"}}"#,
        r#"{"ok":true,"result":{"id":123456789,"is_bot":true,"username":" "}}"#,
        // O usuário vai para o link de início: nada que mude o caminho.
        r#"{"ok":true,"result":{"id":123456789,"is_bot":true,"username":"x/y?z=1#bot"}}"#,
        r#"{"ok":true,"result":{"id":123456789,"is_bot":true,"username":"bot"}}"#,
    ] {
        assert_eq!(
            verificar_get_me(ID_DO_BOT, 200, corpo),
            Err(FalhaTelegram::RespostaInvalida),
            "{corpo}"
        );
    }
}

#[test]
fn conta_de_pessoa_nao_e_bot() {
    let corpo = r#"{"ok":true,"result":{"id":123456789,"is_bot":false,"username":"alguem"}}"#;
    assert_eq!(
        verificar_get_me(ID_DO_BOT, 200, corpo),
        Err(FalhaTelegram::NaoEBot)
    );
}

#[test]
fn falha_do_servidor_nao_condena_o_token() {
    assert_eq!(
        verificar_get_me(ID_DO_BOT, 502, ""),
        Err(FalhaTelegram::Servidor)
    );
    assert_eq!(
        verificar_get_me(ID_DO_BOT, 429, "{}"),
        Err(FalhaTelegram::Servidor)
    );
    // O mesmo com o status achatado para 200.
    for codigo in [429, 500, 503] {
        assert_eq!(
            verificar_get_me(
                ID_DO_BOT,
                200,
                &format!(r#"{{"ok":false,"error_code":{codigo}}}"#)
            ),
            Err(FalhaTelegram::Servidor),
            "{codigo}"
        );
    }
}

// ---------------------------------------------------------------------------
// Associação do dono
// ---------------------------------------------------------------------------

/// Código fictício no formato que a casca gera (aleatório, 16+).
const CODIGO: &str = "k7Qp2x9Z-teste_01";
const T0: u64 = 1_000;

fn bot() -> Bot {
    Bot {
        id: ID_DO_BOT,
        usuario: "garra_teste_bot".to_owned(),
    }
}

fn associacao() -> Associacao {
    Associacao::aguardar(bot(), CODIGO, T0).unwrap()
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
fn codigo_fora_do_formato_nao_abre_associacao() {
    // O código vai no parâmetro `start` do link e vale como credencial:
    // curto demais, ou com algo que quebre a URL, não entra.
    for ruim in [
        "abc",
        "k7Qp2x9Z-teste_",
        "k7Qp2x9Z teste_01",
        "k7Qp2x9Z-teste&x=1",
        "código-de-teste-01",
        &"a".repeat(65),
    ] {
        assert_eq!(
            Associacao::aguardar(bot(), ruim, T0),
            Err(ErroAssociacao::CodigoFraco),
            "{ruim}"
        );
    }
}

#[test]
fn bot_nao_iniciado_nao_autoriza_ninguem() {
    let associacao = associacao();
    assert_eq!(associacao.dono(), None);
    assert!(!associacao.autoriza(1001, 1001));
    assert_eq!(
        associacao.link_de_inicio(),
        format!("https://t.me/garra_teste_bot?start={CODIGO}")
    );
}

#[test]
fn start_com_o_codigo_associa_o_dono() {
    let mut associacao = associacao();
    let dono = associacao
        .registrar_start(&inicio(CODIGO, 1001), T0 + 30)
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
    let mut associacao = associacao();
    for errado in [
        "",
        "k7Qp2x9Z-teste_02",
        "K7QP2X9Z-TESTE_01",
        "k7Qp2x9Z-teste_011",
    ] {
        assert_eq!(
            associacao.registrar_start(&inicio(errado, 1001), T0),
            Err(ErroAssociacao::CodigoDivergente),
            "{errado}"
        );
    }
    assert_eq!(associacao.dono(), None);
}

#[test]
fn start_em_grupo_ou_de_bot_nao_associa() {
    let mut associacao = associacao();
    let mut em_grupo = inicio(CODIGO, 1001);
    em_grupo.chat_privado = false;
    em_grupo.chat_id = -100_200;
    assert_eq!(
        associacao.registrar_start(&em_grupo, T0),
        Err(ErroAssociacao::ChatNaoPrivado)
    );
    let mut de_bot = inicio(CODIGO, 3003);
    de_bot.remetente_e_bot = true;
    assert_eq!(
        associacao.registrar_start(&de_bot, T0),
        Err(ErroAssociacao::RemetenteBot)
    );
    assert_eq!(associacao.dono(), None);
}

#[test]
fn privado_com_id_de_grupo_nao_associa() {
    // No privado o chat é o usuário; "privado" com outro id é grupo mal lido.
    let mut associacao = associacao();
    let mut falso_privado = inicio(CODIGO, 1001);
    falso_privado.chat_id = -500;
    assert_eq!(
        associacao.registrar_start(&falso_privado, T0),
        Err(ErroAssociacao::ChatNaoPrivado)
    );
    falso_privado.chat_id = 2002;
    assert_eq!(
        associacao.registrar_start(&falso_privado, T0),
        Err(ErroAssociacao::ChatNaoPrivado)
    );
    assert_eq!(associacao.dono(), None);
}

#[test]
fn start_sem_codigo_nao_gasta_tentativa() {
    // Quem abre o bot pela busca manda `/start` nu: não é palpite.
    let mut associacao = associacao();
    for _ in 0..(TENTATIVAS_MAX * 3) {
        assert_eq!(
            associacao.registrar_start(&inicio("  ", 9009), T0),
            Err(ErroAssociacao::CodigoDivergente)
        );
    }
    assert!(
        associacao
            .registrar_start(&inicio(CODIGO, 1001), T0)
            .is_ok()
    );
}

#[test]
fn codigo_ja_usado_nao_troca_o_dono() {
    let mut associacao = associacao();
    let dono = associacao
        .registrar_start(&inicio(CODIGO, 1001), T0)
        .unwrap();
    // O mesmo dono repetindo é idempotente, mesmo depois do prazo.
    assert_eq!(
        associacao.registrar_start(&inicio(CODIGO, 1001), T0 + PRAZO_ASSOCIACAO_S + 1),
        Ok(dono)
    );
    // Outra pessoa com o código vazado não herda o vínculo.
    assert_eq!(
        associacao.registrar_start(&inicio(CODIGO, 2002), T0),
        Err(ErroAssociacao::JaAssociado)
    );
    assert_eq!(associacao.dono(), Some(dono));
}

#[test]
fn codigo_expira_sem_dono() {
    let mut vencida = associacao();
    assert_eq!(
        vencida.registrar_start(&inicio(CODIGO, 1001), T0 + PRAZO_ASSOCIACAO_S),
        Err(ErroAssociacao::Expirado)
    );
    assert_eq!(vencida.dono(), None);

    // Um instante antes ainda vale.
    let mut no_prazo = associacao();
    assert!(
        no_prazo
            .registrar_start(&inicio(CODIGO, 1001), T0 + PRAZO_ASSOCIACAO_S - 1)
            .is_ok()
    );
}

#[test]
fn palpites_demais_queimam_o_codigo() {
    let mut associacao = associacao();
    for _ in 0..TENTATIVAS_MAX {
        assert_eq!(
            associacao.registrar_start(&inicio("palpite-errado-0001", 9009), T0),
            Err(ErroAssociacao::CodigoDivergente)
        );
    }
    // Daí em diante nem o código certo associa: a tela gera outro.
    assert_eq!(
        associacao.registrar_start(&inicio(CODIGO, 1001), T0),
        Err(ErroAssociacao::Esgotado)
    );
    assert_eq!(associacao.dono(), None);
}

#[test]
fn debug_nao_imprime_o_codigo_de_associacao() {
    let associacao = associacao();
    let texto = format!("{associacao:?} {:?}", inicio(CODIGO, 1001));
    assert!(!texto.contains(CODIGO), "{texto}");
    assert!(texto.contains("<redigido>"));
    assert!(texto.contains("garra_teste_bot"), "o resto segue legivel");
}

// ---------------------------------------------------------------------------
// Prova de conversa
// ---------------------------------------------------------------------------

fn evento(canal: &str, correlacao: &str, chat: &str, fase: Fase) -> Evento {
    Evento {
        canal: canal.to_owned(),
        correlacao: correlacao.to_owned(),
        chat: chat.to_owned(),
        fase,
    }
}

fn tg(correlacao: &str, chat: &str, fase: Fase) -> Evento {
    evento(TELEGRAM, correlacao, chat, fase)
}

fn prova_fechada(canal: &str, chat: &str) -> Prova {
    let mut prova = Prova::abrir(canal, "t-1", chat).unwrap();
    for fase in [Fase::Recebida, Fase::Processada, Fase::Respondida] {
        prova.registrar(&evento(canal, "t-1", chat, fase)).unwrap();
    }
    prova
}

#[test]
fn prova_sem_canal_correlacao_ou_chat_nao_abre() {
    assert!(Prova::abrir(" ", "t-1", "1001").is_none());
    assert!(Prova::abrir(TELEGRAM, " ", "1001").is_none());
    assert!(Prova::abrir(TELEGRAM, "t-1", "").is_none());
}

#[test]
fn prova_fecha_com_as_tres_etapas_em_ordem() {
    let mut prova = Prova::abrir(TELEGRAM, "t-1", "1001").unwrap();
    prova.registrar(&tg("t-1", "1001", Fase::Recebida)).unwrap();
    assert!(!prova.aprovada(), "recebida nao e resposta");
    // Espaço em volta do id não impede a prova legítima de fechar.
    prova
        .registrar(&tg(" t-1 ", " 1001\n", Fase::Processada))
        .unwrap();
    assert!(!prova.aprovada(), "processada nao e resposta");
    prova
        .registrar(&tg("t-1", "1001", Fase::Respondida))
        .unwrap();
    assert!(prova.aprovada());
}

#[test]
fn evento_de_outra_conversa_nao_entra_na_prova() {
    let mut prova = Prova::abrir(TELEGRAM, "t-1", "1001").unwrap();
    assert_eq!(
        prova.registrar(&evento(WHATSAPP, "t-1", "1001", Fase::Recebida)),
        Err(Recusa::OutroCanal)
    );
    assert_eq!(
        prova.registrar(&tg("t-2", "1001", Fase::Recebida)),
        Err(Recusa::OutraCorrelacao)
    );
    assert_eq!(
        prova.registrar(&tg("t-1", "2002", Fase::Recebida)),
        Err(Recusa::OutroChat)
    );
    prova.registrar(&tg("t-1", "1001", Fase::Recebida)).unwrap();
    prova
        .registrar(&tg("t-1", "1001", Fase::Processada))
        .unwrap();
    // A resposta foi para outro chat: a conversa de teste não fechou.
    assert_eq!(
        prova.registrar(&tg("t-1", "2002", Fase::Respondida)),
        Err(Recusa::OutroChat)
    );
    assert!(!prova.aprovada());
}

#[test]
fn resposta_sem_recebimento_e_fora_de_ordem() {
    let mut prova = Prova::abrir(TELEGRAM, "t-1", "1001").unwrap();
    assert_eq!(
        prova.registrar(&tg("t-1", "1001", Fase::Respondida)),
        Err(Recusa::ForaDeOrdem)
    );
    prova.registrar(&tg("t-1", "1001", Fase::Recebida)).unwrap();
    assert_eq!(
        prova.registrar(&tg("t-1", "1001", Fase::Respondida)),
        Err(Recusa::ForaDeOrdem)
    );
    assert_eq!(
        prova.registrar(&tg("t-1", "1001", Fase::Recebida)),
        Err(Recusa::Duplicado)
    );
    assert!(!prova.aprovada());
}

#[test]
fn evento_depois_da_prova_fechada_e_duplicado() {
    let mut prova = prova_fechada(TELEGRAM, "1001");
    assert_eq!(
        prova.registrar(&tg("t-1", "1001", Fase::Respondida)),
        Err(Recusa::Duplicado)
    );
    assert!(prova.aprovada());
}

// ---------------------------------------------------------------------------
// Estado e resumo
// ---------------------------------------------------------------------------

#[test]
fn conectado_nao_e_conversa_aprovada() {
    let mut canal = Situacao::escolhido(WHATSAPP);
    assert_eq!(canal.estado(), Estado::Pendente);
    assert!(canal.conectar("1001"));
    assert_eq!(canal.estado(), Estado::Conectado);

    let mut incompleta = Prova::abrir(WHATSAPP, "t-1", "1001").unwrap();
    incompleta
        .registrar(&evento(WHATSAPP, "t-1", "1001", Fase::Recebida))
        .unwrap();
    assert!(!canal.aprovar(&incompleta));
    assert_eq!(canal.estado(), Estado::Conectado);

    assert!(canal.aprovar(&prova_fechada(WHATSAPP, "1001")));
    assert_eq!(canal.estado(), Estado::ConversaAprovada);
}

#[test]
fn prova_de_outro_canal_ou_chat_nao_aprova() {
    // A conversa que fechou no Telegram não prova nada sobre o WhatsApp.
    let mut whatsapp = Situacao::escolhido(WHATSAPP);
    assert!(whatsapp.conectar("1001"));
    assert!(!whatsapp.aprovar(&prova_fechada(TELEGRAM, "1001")));
    assert_eq!(whatsapp.estado(), Estado::Conectado);

    // Nem a conversa de outro chat do mesmo canal.
    assert!(!whatsapp.aprovar(&prova_fechada(WHATSAPP, "2002")));
    assert_eq!(whatsapp.estado(), Estado::Conectado);
}

#[test]
fn prova_nao_aprova_canal_sem_vinculo() {
    let mut pendente = Situacao::escolhido(WHATSAPP);
    assert!(!pendente.aprovar(&prova_fechada(WHATSAPP, "1001")));
    assert_eq!(pendente.estado(), Estado::Pendente);
    // A prova apresentada antes do vínculo não fica guardada para depois.
    assert!(pendente.conectar("1001"));
    assert_eq!(pendente.estado(), Estado::Conectado);

    let mut pulado = Situacao::pulado(WHATSAPP);
    assert!(!pulado.conectar("1001"), "canal pulado nao conecta");
    assert!(!pulado.aprovar(&prova_fechada(WHATSAPP, "1001")));
    assert_eq!(pulado.estado(), Estado::NaoConfigurado);

    let mut sem_chat = Situacao::escolhido(WHATSAPP);
    assert!(!sem_chat.conectar("  "), "vinculo sem chat nao existe");
    assert_eq!(sem_chat.estado(), Estado::Pendente);
}

#[test]
fn telegram_so_conecta_com_dono_associado() {
    let mut associacao = associacao();
    let mut telegram = Situacao::escolhido(TELEGRAM);
    assert!(!telegram.conectar_dono(&associacao), "bot nao iniciado");
    assert_eq!(telegram.estado(), Estado::Pendente);

    associacao
        .registrar_start(&inicio(CODIGO, 1001), T0)
        .unwrap();
    assert!(telegram.conectar_dono(&associacao));
    assert_eq!(telegram.estado(), Estado::Conectado);
    // O vínculo é o chat do dono: só a conversa dele aprova.
    assert!(!telegram.aprovar(&prova_fechada(TELEGRAM, "2002")));
    assert!(telegram.aprovar(&prova_fechada(TELEGRAM, "1001")));
}

#[test]
fn telegram_nao_conecta_sem_passar_pela_associacao() {
    // Um chat qualquer não vira vínculo do Telegram, e o dono do Telegram não
    // vira vínculo de outro canal.
    let mut telegram = Situacao::escolhido(TELEGRAM);
    assert!(!telegram.conectar("1001"));
    assert_eq!(telegram.estado(), Estado::Pendente);

    let mut associacao = associacao();
    associacao
        .registrar_start(&inicio(CODIGO, 1001), T0)
        .unwrap();
    let mut whatsapp = Situacao::escolhido(WHATSAPP);
    assert!(!whatsapp.conectar_dono(&associacao));
    assert_eq!(whatsapp.estado(), Estado::Pendente);
}

#[test]
fn refazer_o_teste_preserva_o_vinculo_e_desconectar_derruba_tudo() {
    let mut canal = Situacao::escolhido(WHATSAPP);
    assert!(canal.conectar("1001"));
    assert!(canal.aprovar(&prova_fechada(WHATSAPP, "1001")));

    canal.refazer_teste();
    assert_eq!(canal.estado(), Estado::Conectado);

    assert!(canal.aprovar(&prova_fechada(WHATSAPP, "1001")));
    canal.desconectar();
    assert_eq!(canal.estado(), Estado::Pendente);
    // Reconectar não ressuscita a prova antiga.
    assert!(canal.conectar("1001"));
    assert_eq!(canal.estado(), Estado::Conectado);
}

#[test]
fn trocar_o_chat_vinculado_derruba_a_prova() {
    let mut canal = Situacao::escolhido(WHATSAPP);
    assert!(canal.conectar("1001"));
    assert!(canal.aprovar(&prova_fechada(WHATSAPP, "1001")));
    // Repetir o mesmo vínculo não invalida nada.
    assert!(canal.conectar("1001"));
    assert_eq!(canal.estado(), Estado::ConversaAprovada);
    // Outro chat, outra conversa a provar.
    assert!(canal.conectar("2002"));
    assert_eq!(canal.estado(), Estado::Conectado);
}

#[test]
fn resumo_distingue_pulado_pendente_e_aprovado() {
    let so_local = Resumo::de(&[Situacao::pulado(TELEGRAM), Situacao::pulado(WHATSAPP)]);
    assert!(so_local.so_chat_local());
    assert!(!so_local.tem_pendencia(), "pulado nao e pendencia");

    let mut whatsapp = Situacao::escolhido(WHATSAPP);
    assert!(whatsapp.conectar("1001"));
    let resumo = Resumo::de(&[Situacao::pulado(TELEGRAM), whatsapp.clone()]);
    assert_eq!(resumo.estado(WHATSAPP), Estado::Conectado);
    assert_eq!(resumo.estado(TELEGRAM), Estado::NaoConfigurado);
    assert!(!resumo.so_chat_local());
    assert!(resumo.tem_pendencia(), "conectado sem conversa e pendencia");

    assert!(whatsapp.aprovar(&prova_fechada(WHATSAPP, "1001")));
    let resumo = Resumo::de(&[Situacao::escolhido(TELEGRAM), whatsapp.clone()]);
    assert!(
        resumo.tem_pendencia(),
        "o Telegram escolhido segue pendente"
    );
    let resumo = Resumo::de(&[Situacao::pulado(TELEGRAM), whatsapp]);
    assert!(!resumo.tem_pendencia());
}

#[test]
fn resumo_conta_o_canal_extra_do_picker() {
    // Só o canal extra foi escolhido: não é "só chat local", e ele pendente
    // segura a conclusão.
    let resumo = Resumo::de(&[
        Situacao::pulado(WHATSAPP),
        Situacao::pulado(WHATSAPP),
        Situacao::escolhido("discord"),
    ]);
    assert_eq!(resumo.estado("discord"), Estado::Pendente);
    assert!(!resumo.so_chat_local());
    assert!(resumo.tem_pendencia());
    assert_eq!(resumo.estado("slack"), Estado::NaoConfigurado);
}

// ---------------------------------------------------------------------------
// Executor
// ---------------------------------------------------------------------------

#[test]
fn garra_cloud_nao_sobe_ponte_local() {
    assert!(inicia_ponte_local(Executor::Local));
    assert!(!inicia_ponte_local(Executor::Nuvem));
}
