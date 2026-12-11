//! Vista serializavel da etapa de canais para a casca/UI (#2091, S08).
//!
//! O contrato em [`super::canais`] e de tipos Rust; a webview consome JSON. Este
//! modulo e a unica traducao entre os dois: codigos estaveis (snake_case) e o
//! minimo de campos que a tela precisa para decidir o que mostrar. Nenhuma
//! regra de negocio mora aqui — `estado` e `inicial` vem prontos do contrato,
//! e a vista nao promove "conectado" a "aprovado".

use serde::Serialize;

use super::canais::{Estado, FalhaTelegram, Opcao, Resumo, Situacao};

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
}
