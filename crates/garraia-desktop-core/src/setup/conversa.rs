//! Aceite do teste de conversa do Setup (#2092, S09 do plano 0368 / epico
//! #2083).
//!
//! # O que este modulo resolve
//!
//! O onboarding atual considera o Setup concluido quando o modo do WhatsApp e
//! aplicado. Para o Setup completo isso e falso positivo: QR lido, `getMe` ok
//! ou canal "online" nao provam que uma mensagem chegou e que a resposta do
//! modelo voltou ao chat certo. Este modulo e o contrato dessa prova:
//!
//! 1. **Identificador unico por teste.** O id e gerado, viaja na mensagem e
//!    precisa voltar na resposta. Resposta que nao ecoa o id nao correlaciona
//!    nada ([`Desfecho::RespostaSemCorrelacao`]).
//! 2. **Chat certo.** A resposta recebida tem de vir do chat/destino que o
//!    Setup escolheu; outra conversa nao conclui nada
//!    ([`Recusa::ChatDiferente`]).
//! 3. **Evidencia ligada a configuracao.** Versao do programa, identidade da
//!    instalacao, backend/modelo, canal e revisao da configuracao entram na
//!    evidencia; qualquer divergencia a invalida ([`Recusa`]). Trocar modelo,
//!    conta ou canal invalida os testes afetados, nunca reescreve o passado.
//! 4. **Uso unico e validade.** Um identificador vale uma vez
//!    ([`RegistroConvites::consumir`]); resposta duplicada ou tardia e
//!    recusada, e a evidencia vence depois de [`VALIDADE_SEGUNDOS`].
//!
//! # Sem conteudo privado
//!
//! A evidencia **nao guarda o texto** da mensagem nem da resposta, nem token,
//! nem nome de pessoa: so identificadores opacos e metadados (o eco do id e um
//! booleano de resposta vazia). Ela pode ser exportada para diagnostico sem
//! vazar conversa — [`EvidenciaConversa`] recusa campo desconhecido na leitura.
//!
//! # Forma
//!
//! Puro e sem I/O, como [`crate::setup`]: o relogio entra por parametro
//! (`agora`) e a entropia do identificador vem de quem chama
//! ([`RegistroConvites::emitir`] valida o formato, nao inventa o id).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::escolhas::{Backend, Canal};

/// Prefixo obrigatorio do identificador de um teste de conversa.
pub const PREFIXO_ID: &str = "garra-setup-";

/// Minimo de caracteres hexadecimais depois do prefixo (64 bits de entropia).
pub const HEX_MIN: usize = 16;

/// Quanto tempo uma evidencia ou um convite continua valendo, em segundos.
pub const VALIDADE_SEGUNDOS: u64 = 900;

/// O que aconteceu no canal durante o teste.
///
/// A ordem das variantes e a ordem de gravidade das recusas: so
/// [`Desfecho::Entregue`] pode virar aceite.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Desfecho {
    /// Nada voltou (QR lido, `getMe` ok ou status online nao contam).
    SemResposta,
    /// Chegou resposta, mas sem o identificador do teste: nao correlaciona.
    RespostaSemCorrelacao,
    /// A resposta voltou; `eco_do_id` e o identificador que veio nela e
    /// `resposta_vazia` diz se o texto veio vazio (nao guardamos o texto).
    Entregue {
        /// Identificador ecoado pela resposta.
        eco_do_id: Option<String>,
        /// O modelo respondeu com texto vazio?
        resposta_vazia: bool,
    },
}

/// Uma prova coletada da conversa real, pronta para ser conferida.
///
/// Sem campo de texto, de token ou de nome: a exportacao dela e segura.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct EvidenciaConversa {
    /// Identificador unico do teste, emitido por [`RegistroConvites`].
    pub id_teste: String,
    /// Canal em que a mensagem foi enviada.
    pub canal: Canal,
    /// Chat/destino que recebeu a resposta (identificador opaco do canal).
    pub chat: String,
    /// Inteligencia escolhida quando o teste rodou.
    pub backend: Backend,
    /// Versao do programa que executou o teste.
    pub versao_programa: String,
    /// Identidade da instalacao (a mesma que o checkpoint guarda).
    pub instalacao: String,
    /// Revisao da configuracao efetiva no momento do teste.
    pub revisao_config: String,
    /// Quando a evidencia foi coletada (segundos desde a epoch).
    pub coletada_em: u64,
    /// O que o canal observou.
    pub desfecho: Desfecho,
}

/// A configuracao que a evidencia precisa descrever agora, para valer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Contexto {
    /// Canal escolhido no Setup.
    pub canal: Canal,
    /// Chat autorizado desse canal.
    pub chat: String,
    /// Inteligencia escolhida no Setup.
    pub backend: Backend,
    /// Versao do programa em execucao.
    pub versao_programa: String,
    /// Identidade da instalacao atual.
    pub instalacao: String,
    /// Revisao da configuracao efetiva atual.
    pub revisao_config: String,
    /// Agora, em segundos desde a epoch.
    pub agora: u64,
}

/// Por que uma evidencia nao conclui o teste de conversa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Recusa {
    /// O Setup nao escolheu canal externo nenhum.
    SemCanal,
    /// O canal escolhido ainda nao tem chat vinculado (pareamento pendente).
    ///
    /// Sem vinculo nao existe chat autorizado: o teste de conversa nao pode
    /// receber esse valor do chamador (#2092, revisao da #2199).
    SemVinculo,
    /// O vinculo guardado e de outro canal, nao do escolhido.
    VinculoDeOutroCanal {
        /// Canal escolhido no Setup.
        esperado: Canal,
        /// Canal do vinculo guardado.
        recebido: String,
    },
    /// A evidencia veio de outro canal.
    CanalDiferente {
        /// Canal escolhido.
        esperado: Canal,
        /// Canal da evidencia.
        recebido: Canal,
    },
    /// A resposta chegou em outro chat.
    ChatDiferente {
        /// Chat autorizado.
        esperado: String,
        /// Chat da evidencia.
        recebido: String,
    },
    /// Backend ou modelo diferente do escolhido.
    InteligenciaDiferente {
        /// Backend escolhido.
        esperado: Backend,
        /// Backend da evidencia.
        recebido: Backend,
    },
    /// Outra versao do programa coletou a evidencia.
    VersaoDiferente {
        /// Versao atual.
        esperado: String,
        /// Versao da evidencia.
        recebido: String,
    },
    /// Outra instalacao coletou a evidencia.
    InstalacaoDiferente {
        /// Instalacao atual.
        esperado: String,
        /// Instalacao da evidencia.
        recebido: String,
    },
    /// A configuracao efetiva mudou depois do teste.
    ConfiguracaoMovida {
        /// Revisao atual.
        esperado: String,
        /// Revisao da evidencia.
        recebido: String,
    },
    /// A evidencia e antiga demais para concluir.
    Expirada {
        /// Idade da evidencia, em segundos.
        idade: u64,
    },
    /// O desfecho nao prova entrega correlacionada no chat certo.
    NaoEntregue(Desfecho),
    /// O identificador nao tem o formato de um teste do Setup.
    IdInvalido,
    /// O identificador nao foi emitido por este registro.
    Desconhecido,
    /// O convite venceu antes de ser consumido.
    ConviteVencido,
    /// O identificador ja foi consumido (resposta duplicada ou tardia).
    JaUsado,
}

/// O identificador tem o formato emitido por [`RegistroConvites::emitir`]?
pub fn id_valido(id: &str) -> bool {
    let Some(resto) = id.strip_prefix(PREFIXO_ID) else {
        return false;
    };
    resto.len() >= HEX_MIN && resto.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Confere a evidencia contra a configuracao atual.
///
/// A ordem das recusas e fixa (canal, chat, inteligencia, versao, instalacao,
/// configuracao, validade, desfecho) para a tela poder mostrar o primeiro
/// motivo real em vez de uma lista instavel.
pub fn verificar(ev: &EvidenciaConversa, ctx: &Contexto) -> Result<(), Recusa> {
    if ctx.canal == Canal::Nenhum {
        return Err(Recusa::SemCanal);
    }
    if ev.canal != ctx.canal {
        return Err(Recusa::CanalDiferente {
            esperado: ctx.canal,
            recebido: ev.canal,
        });
    }
    if ev.chat != ctx.chat {
        return Err(Recusa::ChatDiferente {
            esperado: ctx.chat.clone(),
            recebido: ev.chat.clone(),
        });
    }
    if ev.backend != ctx.backend {
        return Err(Recusa::InteligenciaDiferente {
            esperado: ctx.backend.clone(),
            recebido: ev.backend.clone(),
        });
    }
    if ev.versao_programa != ctx.versao_programa {
        return Err(Recusa::VersaoDiferente {
            esperado: ctx.versao_programa.clone(),
            recebido: ev.versao_programa.clone(),
        });
    }
    if ev.instalacao != ctx.instalacao {
        return Err(Recusa::InstalacaoDiferente {
            esperado: ctx.instalacao.clone(),
            recebido: ev.instalacao.clone(),
        });
    }
    if ev.revisao_config != ctx.revisao_config {
        return Err(Recusa::ConfiguracaoMovida {
            esperado: ctx.revisao_config.clone(),
            recebido: ev.revisao_config.clone(),
        });
    }
    let idade = ctx.agora.saturating_sub(ev.coletada_em);
    if idade > VALIDADE_SEGUNDOS {
        return Err(Recusa::Expirada { idade });
    }
    match &ev.desfecho {
        Desfecho::Entregue {
            eco_do_id,
            resposta_vazia,
        } if !resposta_vazia && eco_do_id.as_deref() == Some(ev.id_teste.as_str()) => Ok(()),
        outro => Err(Recusa::NaoEntregue(outro.clone())),
    }
}

/// Traduz a prova de transporte do canal ([`crate::instalacao::canais::Prova`],
/// com a ordem recebida → processada → respondida) mais o eco do identificador
/// na resposta para o desfecho que o Setup avalia.
///
/// A prova responde "a mensagem voltou pelo canal certo, na ordem certa"; o eco
/// responde "o modelo recebeu esta mensagem e nao outra". Nenhum dos dois
/// sozinho conclui o teste.
pub fn desfecho_de_prova(
    prova: &crate::instalacao::canais::Prova,
    eco_do_id: Option<&str>,
    resposta_vazia: bool,
) -> Desfecho {
    if !prova.aprovada() {
        return Desfecho::SemResposta;
    }
    match eco_do_id {
        Some(_) => Desfecho::Entregue {
            eco_do_id: eco_do_id.map(str::to_string),
            resposta_vazia,
        },
        None => Desfecho::RespostaSemCorrelacao,
    }
}

/// Monta o [`Contexto`] que a evidencia precisa descrever, a partir das
/// escolhas efetivas, da identidade da instalacao ([`super::selo`]) e da
/// versao do programa em execucao.
///
/// O `chat` autorizado vem de quem fez o pareamento do canal — o Setup o
/// conhece antes do teste; usar o chat da propria evidencia seria circular e
/// aceitaria resposta de qualquer conversa. O caminho ligado usa
/// [`contexto_para_teste_do_vinculo`].
pub fn contexto_para_teste(
    escolhas: &super::escolhas::Escolhas,
    instalacao: &str,
    versao_programa: &str,
    chat: &str,
    agora: u64,
) -> Contexto {
    Contexto {
        canal: escolhas.canal,
        chat: chat.to_string(),
        backend: escolhas.backend.clone(),
        versao_programa: versao_programa.to_string(),
        instalacao: instalacao.to_string(),
        revisao_config: super::selo::revisao_das_escolhas(escolhas),
        agora,
    }
}

/// Monta o [`Contexto`] derivando o chat autorizado do vinculo real do canal.
///
/// Fecha a circularidade apontada na revisao da #2199 (item 1): o chat nao vem
/// de quem manda a evidencia, vem da `Situacao` que so ganha vinculo no
/// pareamento (`instalacao::canais`). Recusa antes de montar o contexto:
///
/// - sem canal externo escolhido → [`Recusa::SemCanal`];
/// - vinculo guardado de outro canal → [`Recusa::VinculoDeOutroCanal`];
/// - canal escolhido sem vinculo → [`Recusa::SemVinculo`].
///
/// O canal do contexto e o do vinculo; `Canal::Ambos` conclui pelo canal que
/// efetivamente pareou. Com o chat derivado daqui, uma resposta em outro chat
/// cai em [`Recusa::ChatDiferente`], que antes era inalcancavel no caminho
/// ligado.
pub fn contexto_para_teste_do_vinculo(
    escolhas: &super::escolhas::Escolhas,
    situacao: &crate::instalacao::canais::Situacao,
    instalacao: &str,
    versao_programa: &str,
    agora: u64,
) -> Result<Contexto, Recusa> {
    use crate::instalacao::canais::{TELEGRAM, WHATSAPP};

    if escolhas.canal == Canal::Nenhum {
        return Err(Recusa::SemCanal);
    }
    let canal_do_vinculo = match situacao.canal() {
        TELEGRAM => Canal::Telegram,
        WHATSAPP => Canal::Whatsapp,
        outro => {
            return Err(Recusa::VinculoDeOutroCanal {
                esperado: escolhas.canal,
                recebido: outro.to_owned(),
            });
        }
    };
    let escolhido = match escolhas.canal {
        Canal::Telegram => Canal::Telegram,
        Canal::Whatsapp => Canal::Whatsapp,
        Canal::Ambos => canal_do_vinculo,
        Canal::Nenhum => return Err(Recusa::SemCanal),
    };
    if escolhido != canal_do_vinculo {
        return Err(Recusa::VinculoDeOutroCanal {
            esperado: escolhas.canal,
            recebido: situacao.canal().to_owned(),
        });
    }
    let chat = situacao.chat_vinculado().ok_or(Recusa::SemVinculo)?;
    let mut ctx = contexto_para_teste(escolhas, instalacao, versao_programa, chat, agora);
    ctx.canal = canal_do_vinculo;
    Ok(ctx)
}

/// Contexto do teste de conversa a partir do vinculo **persistido** do Setup.
///
/// O chat autorizado vem do arquivo que a casca gravou depois do pareamento
/// (WhatsApp) ou do `/start` do dono (Telegram), nunca de um parametro da
/// tela (#2092, item 1 da revisao da #2199). Sem arquivo, com canal sem
/// vinculo proprio ou com chat invalido nao ha contexto: o teste de conversa
/// recusa em vez de aceitar um chat informado de fora.
pub fn contexto_para_teste_do_vinculo_gravado(
    escolhas: &super::escolhas::Escolhas,
    vinculo: &super::VinculoGravado,
    instalacao: &str,
    versao_programa: &str,
    agora: u64,
) -> Result<Contexto, Recusa> {
    use crate::instalacao::canais::{Situacao, TELEGRAM, WHATSAPP};

    let canal = match vinculo.canal {
        Canal::Telegram => TELEGRAM,
        Canal::Whatsapp => WHATSAPP,
        Canal::Nenhum | Canal::Ambos => return Err(Recusa::SemVinculo),
    };
    let situacao = Situacao::de_vinculo(canal, &vinculo.chat).ok_or(Recusa::SemVinculo)?;
    contexto_para_teste_do_vinculo(escolhas, &situacao, instalacao, versao_programa, agora)
}

/// Um identificador de teste emitido e ainda nao consumido.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Convite {
    /// O identificador que viaja na mensagem.
    pub id: String,
    /// Quando foi emitido.
    pub emitido_em: u64,
}

/// Emissores de identificadores de teste, com uso unico e validade.
///
/// O registro **nao inventa entropia**: quem chama gera o identificador (o id
/// do Setup carrega o prefixo e o hex), e [`RegistroConvites::emitir`] recusa
/// formato invalido e identificador repetido.
#[derive(Debug, Clone, Default)]
pub struct RegistroConvites {
    pendentes: BTreeMap<String, u64>,
    usados: BTreeMap<String, u64>,
}

impl RegistroConvites {
    /// Registro vazio.
    pub fn novo() -> Self {
        Self::default()
    }

    /// Autoriza um identificador novo. Recusa formato invalido
    /// ([`Recusa::IdInvalido`]) e identificador ja emitido ou consumido.
    pub fn emitir(&mut self, id: &str, agora: u64) -> Result<Convite, Recusa> {
        if !id_valido(id) {
            return Err(Recusa::IdInvalido);
        }
        if self.pendentes.contains_key(id) || self.usados.contains_key(id) {
            return Err(Recusa::JaUsado);
        }
        self.pendentes.insert(id.to_string(), agora);
        Ok(Convite {
            id: id.to_string(),
            emitido_em: agora,
        })
    }

    /// Consome um identificador: vale uma vez, dentro da validade. Devolve o
    /// identificador consumido para quem grava a evidencia.
    pub fn consumir(&mut self, id: &str, agora: u64) -> Result<String, Recusa> {
        let Some(emitido_em) = self.pendentes.get(id).copied() else {
            return Err(if self.usados.contains_key(id) {
                Recusa::JaUsado
            } else {
                Recusa::Desconhecido
            });
        };
        if agora.saturating_sub(emitido_em) > VALIDADE_SEGUNDOS {
            self.pendentes.remove(id);
            return Err(Recusa::ConviteVencido);
        }
        self.pendentes.remove(id);
        self.usados.insert(id.to_string(), agora);
        Ok(id.to_string())
    }
}
