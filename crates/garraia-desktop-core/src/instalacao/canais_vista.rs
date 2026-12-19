//! Vista serializavel da etapa de canais para a casca/UI (#2091, S08).
//!
//! O contrato em [`super::canais`] e de tipos Rust; a webview consome JSON. Este
//! modulo e a unica traducao entre os dois: codigos estaveis (snake_case) e o
//! minimo de campos que a tela precisa para decidir o que mostrar. Nenhuma
//! regra de negocio mora aqui — `estado` e `inicial` vem prontos do contrato,
//! e a vista nao promove "conectado" a "aprovado".

use serde::Serialize;

use super::canais::{
    Associacao, ErroAssociacao, Estado, FalhaTelegram, Opcao, ResultadoDaPulsacao, Resumo, Situacao,
};

/// Uma linha do picker, como a tela recebe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LinhaDoPicker {
    pub id: String,
    pub inicial: bool,
}

impl From<&Opcao> for LinhaDoPicker {
    fn from(o: &Opcao) -> Self {
        Self {
            id: o.id.clone(),
            inicial: o.inicial,
        }
    }
}

/// Uma linha do resumo da etapa, com o estado como codigo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LinhaDoResumo {
    pub canal: String,
    pub estado: &'static str,
}

/// Codigo estavel do estado. A tela nunca compara texto traduzido.
pub fn codigo_de_estado(estado: Estado) -> &'static str {
    match estado {
        Estado::NaoConfigurado => "nao_configurado",
        Estado::Pendente => "pendente",
        Estado::Conectado => "conectado",
        Estado::ConversaAprovada => "conversa_aprovada",
    }
}

/// Codigo estavel da falha do `getMe`, para a tela escolher a mensagem no
/// idioma do assistente. Nao carrega o corpo do Telegram.
pub fn codigo_de_falha_telegram(falha: FalhaTelegram) -> &'static str {
    match falha {
        FalhaTelegram::TokenInvalido => "token_invalido",
        FalhaTelegram::NaoEBot => "nao_e_bot",
        FalhaTelegram::OutroBot => "outro_bot",
        FalhaTelegram::RespostaInvalida => "resposta_invalida",
        FalhaTelegram::Servidor => "servidor",
    }
}

/// Payload do picker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Picker {
    pub opcoes: Vec<LinhaDoPicker>,
}

impl Picker {
    pub fn de(opcoes: &[Opcao]) -> Self {
        Self {
            opcoes: opcoes.iter().map(LinhaDoPicker::from).collect(),
        }
    }
}

/// Payload do resumo, mais os dois sinais que a tela usa para seguir ou
/// concluir.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ResumoDaEtapa {
    pub linhas: Vec<LinhaDoResumo>,
    pub so_chat_local: bool,
    pub tem_pendencia: bool,
}

impl From<&Resumo> for ResumoDaEtapa {
    fn from(r: &Resumo) -> Self {
        Self {
            linhas: r
                .linhas
                .iter()
                .map(|(canal, estado)| LinhaDoResumo {
                    canal: canal.clone(),
                    estado: codigo_de_estado(*estado),
                })
                .collect(),
            so_chat_local: r.so_chat_local(),
            tem_pendencia: r.tem_pendencia(),
        }
    }
}

/// Resumo da etapa a partir dos canais que a pessoa marcou na tela (#2091).
///
/// Os canais oferecidos sao os mesmos do picker; o chat do app nao entra no
/// resumo porque ele sempre existe. Id desconhecido devolve `None`: a tela
/// recusa a selecao em vez de mostrar estado para um canal que nao existe.
pub fn resumo_da_selecao(escolhidos: &[String]) -> Option<ResumoDaEtapa> {
    let oferecidos = super::canais::oferecer(&[]);
    for id in escolhidos {
        if !oferecidos.iter().any(|o| &o.id == id) {
            return None;
        }
    }
    let situacoes: Vec<Situacao> = oferecidos
        .iter()
        .filter(|o| o.id != super::canais::CHAT_LOCAL)
        .map(|o| {
            if escolhidos.iter().any(|e| e == &o.id) {
                Situacao::escolhido(&o.id)
            } else {
                Situacao::pulado(&o.id)
            }
        })
        .collect();
    Some(ResumoDaEtapa::from(&Resumo::de(&situacoes)))
}

/// Uma linha do bot validado, como a tela recebe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LinhaDoBot {
    pub id: i64,
    pub usuario: String,
}

/// Resultado do `getMe` para a tela de canais (#2091, S08).
///
/// `ok` é o único sinal de sucesso; `bot` só existe quando `ok`, e `falha`
/// carrega o código estável de [`codigo_de_falha_telegram`] — nunca o corpo do
/// Telegram, que pode trazer o token ou a descrição do servidor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ValidacaoTelegram {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bot: Option<LinhaDoBot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub falha: Option<&'static str>,
}

/// Traduz a resposta do `getMe` (status + corpo, já lidos pelo transporte) para
/// o payload da tela. `id_do_token` amarra a resposta ao token digitado.
pub fn validacao_de_telegram(id_do_token: i64, status: u16, corpo: &str) -> ValidacaoTelegram {
    match super::canais::verificar_get_me(id_do_token, status, corpo) {
        Ok(bot) => ValidacaoTelegram {
            ok: true,
            bot: Some(LinhaDoBot {
                id: bot.id,
                usuario: bot.usuario,
            }),
            falha: None,
        },
        Err(falha) => ValidacaoTelegram {
            ok: false,
            bot: None,
            falha: Some(codigo_de_falha_telegram(falha)),
        },
    }
}

/// O que a etapa do Telegram mostra ao abrir, a partir do que está no disco.
///
/// A casca **não** decide se o documento vale: `estado_da_associacao` só
/// devolve `associado` depois de [`super::canais_persistencia::ler_associacao`]
/// aceitar o esquema fechado; qualquer dúvida é `recomecar`, com motivo, e a
/// tela refaz o pareamento. Documento ilegível nunca herda acesso.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "estado", rename_all = "snake_case")]
pub enum EstadoDaAssociacao {
    /// Não há documento: primeiro pareamento.
    PrimeiroPareamento,
    /// Documento válido: já existe dono autorizado.
    Associado {
        bot_usuario: String,
        dono_usuario_id: i64,
    },
    /// O documento existe mas não é confiável: refazer o pareamento.
    Recomecar { motivo: &'static str },
}

/// Lê a associação persistida e traduz para a tela.
///
/// `Ok(None)` da persistência é primeiro pareamento, não erro. Os motivos de
/// recusa são códigos estáveis (`documento_invalido`, `versao_desconhecida`,
/// `de_outro_bot`, `falha_de_disco`); a tela hoje mostra a mesma frase para
/// todos e não compara texto.
pub fn estado_da_associacao(config_dir: &std::path::Path) -> EstadoDaAssociacao {
    use super::canais_persistencia::{ErroAssociacaoDisco, ler_associacao};

    match ler_associacao(config_dir) {
        Ok(None) => EstadoDaAssociacao::PrimeiroPareamento,
        Ok(Some(associacao)) => match associacao.dono() {
            // Sem dono a persistência não gravaria; se um documento assim
            // chegasse aqui, o estado não pode ser "associado".
            None => EstadoDaAssociacao::Recomecar {
                motivo: "documento_invalido",
            },
            Some(dono) => EstadoDaAssociacao::Associado {
                bot_usuario: associacao.bot().usuario.clone(),
                dono_usuario_id: dono.usuario_id,
            },
        },
        Err(ErroAssociacaoDisco::VersaoDesconhecida) => EstadoDaAssociacao::Recomecar {
            motivo: "versao_desconhecida",
        },
        Err(ErroAssociacaoDisco::DocumentoInvalido) => EstadoDaAssociacao::Recomecar {
            motivo: "documento_invalido",
        },
        Err(ErroAssociacaoDisco::SemDono) => EstadoDaAssociacao::Recomecar {
            motivo: "documento_invalido",
        },
        // `ler_associacao` nao confere o bot (quem confere e
        // `associacao_do_bot`, #2247); se um dia conferir, dono de outro bot
        // e pareamento novo, nunca "associado".
        Err(ErroAssociacaoDisco::DeOutroBot) => EstadoDaAssociacao::Recomecar {
            motivo: "de_outro_bot",
        },
        Err(ErroAssociacaoDisco::Io(_)) => EstadoDaAssociacao::Recomecar {
            motivo: "falha_de_disco",
        },
    }
}

/// Codigo estavel do erro de associacao do Telegram (#2091, S08).
///
/// A tela escolhe a mensagem no idioma do assistente a partir daqui; o texto
/// do contrato e diagnostico, nunca payload.
pub fn codigo_de_erro_associacao(erro: ErroAssociacao) -> &'static str {
    match erro {
        ErroAssociacao::CodigoFraco => "codigo_fraco",
        ErroAssociacao::CodigoDivergente => "codigo_divergente",
        ErroAssociacao::ChatNaoPrivado => "chat_nao_privado",
        ErroAssociacao::RemetenteBot => "remetente_bot",
        ErroAssociacao::JaAssociado => "ja_associado",
        ErroAssociacao::Expirado => "expirado",
        ErroAssociacao::Esgotado => "esgotado",
        ErroAssociacao::Cancelado => "cancelado",
    }
}

/// Estado da associacao como a tela recebe.
///
/// `link` so existe enquanto a espera vale: carrega o codigo em claro (e o
/// ponto — abrir o bot ja com o codigo), entao nunca reaparece com dono ja
/// associado, nem com o prazo vencido, nem com as tentativas esgotadas.
/// `expira_em` e `tentativas_restantes` seguem a mesma regra.
///
/// O `Debug` e escrito a mao pelo mesmo motivo de `Associacao` e `Inicio`: o
/// codigo e credencial e nao sai em log. O `Serialize` leva o link inteiro —
/// e o payload da tela, e esse e o ponto.
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct GuiaDaAssociacao {
    pub estado: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expira_em: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tentativas_restantes: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub motivo: Option<&'static str>,
}

impl std::fmt::Debug for GuiaDaAssociacao {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GuiaDaAssociacao")
            .field("estado", &self.estado)
            .field("link", &self.link.as_ref().map(|_| "<redigido>"))
            .field("expira_em", &self.expira_em)
            .field("tentativas_restantes", &self.tentativas_restantes)
            .field("motivo", &self.motivo)
            .finish()
    }
}

impl GuiaDaAssociacao {
    fn associado() -> Self {
        Self {
            estado: "associado",
            link: None,
            expira_em: None,
            tentativas_restantes: None,
            motivo: None,
        }
    }

    pub(crate) fn encerrada(motivo: ErroAssociacao) -> Self {
        Self {
            estado: "encerrada",
            link: None,
            expira_em: None,
            tentativas_restantes: None,
            motivo: Some(codigo_de_erro_associacao(motivo)),
        }
    }
}

/// Traduz o resultado da pulsacao para o payload da tela.
///
/// `agora` e o relogio desta consulta: um resultado antigo nao pode reabrir um
/// codigo que ja expirou ou que ja gastou as tentativas, e uma associacao que
/// ja tem dono nao volta a "aguardando" nem oferece o link de novo. Os tres
/// estados mortos sao lidos da associacao viva, nao do resultado. Nada aqui
/// promove a conversa a aprovada — isso e o S09, com resposta real.
pub fn guia_da_associacao(
    associacao: &Associacao,
    resultado: ResultadoDaPulsacao,
    agora: u64,
) -> GuiaDaAssociacao {
    if associacao.dono().is_some() {
        return GuiaDaAssociacao::associado();
    }
    match resultado {
        ResultadoDaPulsacao::Associado(_) => GuiaDaAssociacao::associado(),
        ResultadoDaPulsacao::Encerrada(erro) => GuiaDaAssociacao::encerrada(erro),
        ResultadoDaPulsacao::Aguardando => {
            if agora >= associacao.expira_em() {
                return GuiaDaAssociacao::encerrada(ErroAssociacao::Expirado);
            }
            // Com o teto gasto, `registrar_start` recusa sem comparar o
            // codigo: o link levaria a pessoa a um `/start` que nunca associa.
            if associacao.tentativas_restantes() == 0 {
                return GuiaDaAssociacao::encerrada(ErroAssociacao::Esgotado);
            }
            GuiaDaAssociacao {
                estado: "aguardando",
                link: Some(associacao.link_de_inicio()),
                expira_em: Some(associacao.expira_em()),
                tentativas_restantes: Some(associacao.tentativas_restantes()),
                motivo: None,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instalacao::canais::{CHAT_LOCAL, Situacao, TELEGRAM, WHATSAPP};

    #[test]
    fn picker_serializa_ids_estaveis_e_inicial() {
        let opcoes = crate::instalacao::canais::oferecer(&[]);
        let json = serde_json::to_value(Picker::de(&opcoes)).unwrap();
        let ids: Vec<&str> = json["opcoes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|o| o["id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, vec![CHAT_LOCAL, TELEGRAM, WHATSAPP]);
        assert_eq!(json["opcoes"][0]["inicial"], true);
    }

    #[test]
    fn estado_serializa_como_codigo_nao_como_texto_traduzido() {
        assert_eq!(codigo_de_estado(Estado::NaoConfigurado), "nao_configurado");
        assert_eq!(codigo_de_estado(Estado::Conectado), "conectado");
        assert_eq!(
            codigo_de_estado(Estado::ConversaAprovada),
            "conversa_aprovada"
        );
    }

    #[test]
    fn resumo_nao_promove_conectado_a_aprovado() {
        let mut tg = Situacao::escolhido(TELEGRAM);
        let mut assoc = crate::instalacao::canais::Associacao::aguardar(
            crate::instalacao::canais::Bot {
                id: 42,
                usuario: "garra_bot".into(),
            },
            "codigo-de-associacao-1234",
            0,
        )
        .unwrap();
        assoc
            .registrar_start(
                &crate::instalacao::canais::Inicio {
                    update_id: 1,
                    codigo: "codigo-de-associacao-1234".into(),
                    usuario_id: 7,
                    chat_id: 7,
                    chat_privado: true,
                    remetente_e_bot: false,
                },
                1,
            )
            .unwrap();
        assert!(tg.conectar_dono(&assoc));
        let resumo = Resumo::de(&[tg, Situacao::pulado(WHATSAPP)]);
        let vista = ResumoDaEtapa::from(&resumo);
        let linha_tg = vista.linhas.iter().find(|l| l.canal == TELEGRAM).unwrap();
        assert_eq!(linha_tg.estado, "conectado");
        assert!(vista.tem_pendencia);
        assert!(!vista.so_chat_local);
    }

    #[test]
    fn todos_os_canais_pulados_deixam_so_o_chat_local_sem_pendencia() {
        let resumo = Resumo::de(&[Situacao::pulado(TELEGRAM), Situacao::pulado(WHATSAPP)]);
        let vista = ResumoDaEtapa::from(&resumo);
        assert!(vista.so_chat_local);
        assert!(!vista.tem_pendencia);
        let json = serde_json::to_string(&vista).unwrap();
        assert!(json.contains("\"estado\":\"nao_configurado\""));
    }

    #[test]
    fn selecao_vira_resumo_sem_transformar_escolha_em_conversa_aprovada() {
        let vista = resumo_da_selecao(&[TELEGRAM.to_string()]).unwrap();
        let tg = vista.linhas.iter().find(|l| l.canal == TELEGRAM).unwrap();
        assert_eq!(tg.estado, "pendente");
        assert!(vista.tem_pendencia);
        assert!(!vista.so_chat_local);
        assert!(
            vista.linhas.iter().all(|l| l.canal != CHAT_LOCAL),
            "o chat do app nao tem linha no resumo"
        );
    }

    #[test]
    fn selecao_vazia_fica_so_no_chat_local_sem_pendencia() {
        let vista = resumo_da_selecao(&[]).unwrap();
        assert!(vista.so_chat_local);
        assert!(!vista.tem_pendencia);
        assert!(vista.linhas.iter().all(|l| l.estado == "nao_configurado"));
    }

    #[test]
    fn selecao_com_id_desconhecido_e_recusada_em_vez_de_ignorada() {
        assert!(resumo_da_selecao(&["canal-que-nao-existe".to_string()]).is_none());
    }

    #[test]
    fn falha_do_getme_vira_codigo_sem_ecoado_corpo() {
        assert_eq!(
            codigo_de_falha_telegram(FalhaTelegram::TokenInvalido),
            "token_invalido"
        );
        assert_eq!(
            codigo_de_falha_telegram(FalhaTelegram::OutroBot),
            "outro_bot"
        );
    }

    #[test]
    fn getme_valido_vira_bot_sem_arroba_e_sem_falha() {
        let corpo = r#"{"ok":true,"result":{"id":42,"is_bot":true,"username":"garra_bot"}}"#;
        let vista = validacao_de_telegram(42, 200, corpo);
        assert!(vista.ok);
        assert_eq!(vista.falha, None);
        let bot = vista.bot.as_ref().expect("bot validado tem linha");
        assert_eq!(bot.id, 42);
        assert_eq!(bot.usuario, "garra_bot");
        let json = serde_json::to_value(&vista).unwrap();
        assert_eq!(json["ok"], true);
        assert_eq!(json["bot"]["usuario"], "garra_bot");
        assert!(
            json.get("falha").is_none(),
            "sucesso nao carrega codigo de falha"
        );
    }

    #[test]
    fn getme_recusado_vira_codigo_sem_bot_e_sem_corpo_cru() {
        let corpo = r#"{"ok":false,"error_code":401,"description":"Unauthorized"}"#;
        let vista = validacao_de_telegram(42, 401, corpo);
        assert!(!vista.ok);
        assert!(vista.bot.is_none());
        assert_eq!(vista.falha, Some("token_invalido"));
        let json = serde_json::to_string(&vista).unwrap();
        assert!(
            !json.contains("Unauthorized"),
            "a tela recebe codigo, nao o texto do Telegram"
        );
        assert!(json.contains("\"falha\":\"token_invalido\""));
    }

    #[test]
    fn resposta_de_outro_bot_nao_vira_sucesso() {
        let corpo = r#"{"ok":true,"result":{"id":99,"is_bot":true,"username":"outro_bot"}}"#;
        let vista = validacao_de_telegram(42, 200, corpo);
        assert!(!vista.ok);
        assert_eq!(vista.falha, Some("outro_bot"));
        assert!(vista.bot.is_none());
    }

    #[test]
    fn pagina_html_com_200_nao_vira_sucesso() {
        let vista = validacao_de_telegram(42, 200, "<html>captive portal</html>");
        assert!(!vista.ok);
        assert_eq!(vista.falha, Some("resposta_invalida"));
    }
}
