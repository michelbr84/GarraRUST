//! Estados, dependencias e checkpoint do **Garra Setup** (#2084, S01 do plano
//! 0368 / epico #2083).
//!
//! # O que este modulo resolve
//!
//! O onboarding atual ([`crate::onboarding`]) grava `concluido: true` assim que
//! o modo do WhatsApp e aplicado, antes do restart e de qualquer prova de que
//! uma resposta voltou ao chat. A jornada do Setup completo tem mais etapas
//! (idioma, destino, preparacao, inteligencia, identidade, canal e teste de
//! conversa), e cada uma pode estar em andamento, esperando o usuario, validada,
//! falha, cancelada ou deliberadamente pulada. Este modulo e o contrato desses
//! estados, com tres regras que a casca nao consegue burlar:
//!
//! 1. **Dependencias explicitas.** Uma etapa so comeca quando as etapas de que
//!    ela depende estao validadas (ou, se opcionais, deliberadamente puladas).
//! 2. **Invalidacao seletiva.** Mudar diretorio, provedor, modelo, credencial,
//!    identidade ou canal reabre a etapa afetada e **so** as que dependem dela;
//!    o resto da evidencia continua valendo.
//! 3. **Conclusao so depois do aceite final.** [`Setup::concluir`] recusa
//!    enquanto o [`EstadoGlobal`] nao for [`EstadoGlobal::Pronto`] — e isso
//!    exige a etapa [`Etapa::TesteConversa`] (S09) validada, que por sua vez so
//!    se grava com a evidencia correlacionada da conversa real, por
//!    [`Setup::validar_teste_conversa`] ([`conversa`]). Qualquer mudanca
//!    posterior derruba o `concluido`.
//!
//! # Forma
//!
//! A maquina ([`Setup`]) e pura, no padrao do [`crate::state`] e do
//! [`crate::onboarding`]: sem relogio, sem rede, sem processo. O unico I/O do
//! modulo e o par [`gravar_checkpoint`] / [`ler_checkpoint`], que persiste o
//! [`CheckpointSetup`] com troca atomica (arquivo temporario no mesmo
//! diretorio + `rename`), para uma queda no meio da gravacao nunca deixar um
//! checkpoint pela metade.
//!
//! # Segredos
//!
//! O checkpoint **nao tem onde guardar segredo**: e feito so de enums e de um
//! `bool`, e o formato recusa campo desconhecido (`deny_unknown_fields`).
//! Token de bot, chave de API e sessao do WhatsApp vivem no cofre (S04), nunca
//! aqui.
//!
//! # Retomada
//!
//! Depois de um crash ou de reabrir o app, [`Setup::retomar`] aceita o
//! checkpoint lido mas nao confia nele as cegas: etapa que estava em andamento
//! ou esperando acao volta a nao iniciada (o desfecho e desconhecido), etapa
//! validada cuja dependencia nao esta satisfeita e reaberta, e `concluido` so
//! sobrevive se o estado reconstruido continuar pronto. Antes de retomar, a
//! casca entrega o que realmente encontrou no disco e no processo
//! ([`Observacao`]) a [`Setup::reconciliar`], que reabre so as etapas cuja
//! evidencia nao descreve mais a realidade.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::credenciais::EstadoCredencial;
use crate::instalacao::{PreVoo, Situacao};

mod assistente;
pub use assistente::{Assistente, Resumo, Textos};

pub mod conversa;
pub mod selo;

mod vinculo;
pub use vinculo::{
    ARQUIVO_VINCULO, CHAT_MAX_CHARS, ErroVinculo, ErroVinculoDisco, VERSAO_VINCULO, VinculoGravado,
    arquivo_vinculo, gravar_vinculo, ler_vinculo,
};

pub mod evidencia;
pub use evidencia::{
    ARQUIVO_EVIDENCIA, ErroEvidencia, ErroEvidenciaDisco, EvidenciaGravada, MotivoIgnorado,
    Observado, TEXTO_MAX_CHARS, VERSAO_EVIDENCIA, arquivo_evidencia, chat_do_vinculo,
    gravar_evidencia, id_no_texto, ler_evidencia, observar_resposta_do_canal,
};

mod da_tela;
pub use da_tela::{
    ErroCheckpointDaTela, RecusaDaTela, aceitar_checkpoint_da_tela, gravar_checkpoint_da_tela,
};

mod escolhas;
pub use escolhas::{
    ARQUIVO_ESCOLHAS, Backend, Campo, Canal, ConfigEfetiva, Destino, ErroEscolha,
    ErroEscolhasDisco, Escolhas, Identidade, Idioma, MODELO_MAX_CHARS, PROMPT_MAX_CHARS,
    PromptEfetivo, VERSAO_ESCOLHAS, arquivo_escolhas, gravar_escolhas, ler_escolhas,
};

/// Versao do formato persistido do checkpoint. Sobe quando o formato muda de
/// forma incompativel; [`Setup::retomar`] recusa qualquer outra.
pub const VERSAO_CHECKPOINT: u32 = 2;

/// Nome do arquivo de checkpoint do Setup, dentro do diretorio de
/// configuracao do app (a casca passa o `app_config_dir()`).
pub const ARQUIVO_CHECKPOINT: &str = "setup-checkpoint.json";

/// O que a pessoa veio fazer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Intencao {
    /// Primeira instalacao.
    Instalar,
    /// Ja existe uma instalacao; preservar escolhas e revalidar.
    Atualizar,
    /// Instalacao presente mas quebrada; corrigir sem refazer tudo.
    Reparar,
}

/// As etapas da jornada (plano 0368 §3). A ordem de [`Etapa::TODAS`] e
/// topologica: toda etapa aparece depois das suas dependencias.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Etapa {
    /// Idioma da interface (EN, PT-BR, ES, FR).
    Idioma,
    /// Instalacao nova ou existente e diretorios de programa/dados/modelos.
    Destino,
    /// Requisitos verificados e dependencias preparadas.
    Preparacao,
    /// Local, Online ou Garra Cloud escolhido e validado.
    Inteligencia,
    /// Nome do assistente e prompt de sistema opcional.
    Identidade,
    /// Canal externo (Telegram, WhatsApp, ...) configurado. Opcional: o chat
    /// do app funciona sozinho.
    Canal,
    /// Mensagem entrou, o modelo respondeu e a resposta voltou ao chat certo
    /// (S09). E o aceite final.
    TesteConversa,
}

impl Etapa {
    /// Todas as etapas, em ordem topologica.
    pub const TODAS: [Etapa; 7] = [
        Etapa::Idioma,
        Etapa::Destino,
        Etapa::Preparacao,
        Etapa::Inteligencia,
        Etapa::Identidade,
        Etapa::Canal,
        Etapa::TesteConversa,
    ];

    /// De quem esta etapa depende diretamente.
    ///
    /// O idioma da interface nao condiciona nenhuma evidencia: trocar a lingua
    /// das telas nao invalida a instalacao nem o teste de conversa.
    pub fn dependencias(self) -> &'static [Etapa] {
        match self {
            Etapa::Idioma | Etapa::Destino => &[],
            Etapa::Preparacao => &[Etapa::Destino],
            // A identidade (nome e prompt) mora no arquivo de escolhas e so
            // precisa da instalacao de destino para existir. Uma atualizacao
            // herda a identidade anterior; se ela dependesse da preparacao
            // desta versao (nao iniciada no momento em que herda), `retomar`
            // reabriria a heranca como checkpoint corrompido.
            Etapa::Identidade => &[Etapa::Destino],
            Etapa::Inteligencia | Etapa::Canal => &[Etapa::Preparacao],
            Etapa::TesteConversa => &[Etapa::Inteligencia, Etapa::Identidade, Etapa::Canal],
        }
    }

    /// Pode ser deliberadamente pulada ([`EstadoEtapa::NaoSelecionado`])?
    /// So o canal externo: o chat do app funciona sem ele.
    pub fn opcional(self) -> bool {
        matches!(self, Etapa::Canal)
    }

    /// Todas as etapas que dependem desta, direta ou transitivamente, em ordem
    /// topologica. Nao inclui a propria etapa.
    pub fn dependentes(self) -> Vec<Etapa> {
        let mut alcancadas = vec![self];
        let mut saida = Vec::new();
        for e in Etapa::TODAS {
            if e.dependencias().iter().any(|d| alcancadas.contains(d)) {
                alcancadas.push(e);
                saida.push(e);
            }
        }
        saida
    }
}

/// Estado de uma etapa.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EstadoEtapa {
    /// Ainda nao comecou (ou foi reaberta por uma mudanca).
    NaoIniciado,
    /// Uma operacao esta rodando.
    EmAndamento,
    /// Esperando o usuario: ler um QR, autorizar no navegador, elevar.
    AguardandoAcao,
    /// Concluida com evidencia.
    Validado,
    /// A operacao falhou; precisa de correcao.
    Falhou,
    /// O usuario cancelou a operacao em curso.
    Cancelado,
    /// Etapa opcional deliberadamente pulada.
    NaoSelecionado,
}

impl EstadoEtapa {
    /// A etapa satisfaz quem depende dela?
    pub fn satisfaz(self) -> bool {
        matches!(self, EstadoEtapa::Validado | EstadoEtapa::NaoSelecionado)
    }

    /// Ha uma operacao em curso nesta etapa?
    pub fn em_curso(self) -> bool {
        matches!(self, EstadoEtapa::EmAndamento | EstadoEtapa::AguardandoAcao)
    }
}

/// Uma mudanca de configuracao que derruba evidencia ja coletada.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mudanca {
    /// Diretorio de programa, dados ou modelos.
    Diretorio,
    /// Provedor de inteligencia (local, online, Cloud, ou outro dentro deles).
    Provedor,
    /// Modelo escolhido.
    Modelo,
    /// Credencial do provedor de inteligencia.
    CredencialDoProvedor,
    /// Nome do assistente ou prompt de sistema.
    Identidade,
    /// Canal escolhido ou sua configuracao.
    Canal,
    /// Credencial do canal (token do bot, sessao do WhatsApp).
    CredencialDoCanal,
}

impl Mudanca {
    /// A etapa cuja evidencia esta mudanca derruba diretamente.
    pub fn etapa(self) -> Etapa {
        match self {
            Mudanca::Diretorio => Etapa::Destino,
            Mudanca::Provedor | Mudanca::Modelo | Mudanca::CredencialDoProvedor => {
                Etapa::Inteligencia
            }
            Mudanca::Identidade => Etapa::Identidade,
            Mudanca::Canal | Mudanca::CredencialDoCanal => Etapa::Canal,
        }
    }
}

/// O estado da jornada inteira, como a tela de conclusao o exibe (plano 0368
/// §6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EstadoGlobal {
    /// Todas as etapas necessarias validadas, inclusive o teste de conversa.
    Pronto,
    /// Falta etapa por fazer, em curso ou cancelada; nada falhou.
    Incompleto,
    /// Alguma etapa falhou.
    PrecisaCorrecao,
}

/// Transicao recusada pela maquina.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ErroTransicao {
    /// A etapa nao esta num estado de onde essa transicao parte.
    #[error("etapa {etapa:?} em {estado:?} nao aceita esta transicao")]
    EstadoInvalido {
        /// A etapa.
        etapa: Etapa,
        /// O estado em que ela estava.
        estado: EstadoEtapa,
    },
    /// Alguma dependencia ainda nao esta satisfeita.
    #[error("etapa {etapa:?} depende de {pendentes:?}")]
    DependenciasPendentes {
        /// A etapa.
        etapa: Etapa,
        /// As dependencias que faltam.
        pendentes: Vec<Etapa>,
    },
    /// So etapa opcional pode ser pulada.
    #[error("etapa {0:?} e obrigatoria e nao pode ser pulada")]
    NaoOpcional(Etapa),
    /// O pre-voo da preparacao tem falha obrigatoria: a etapa nao pode ser
    /// validada com o sistema ainda bloqueado.
    #[error("etapa {etapa:?} nao valida: pre-voo bloqueado por {bloqueios:?}")]
    PreVooBloqueado {
        /// A etapa (sempre [`Etapa::Preparacao`]).
        etapa: Etapa,
        /// As verificacoes obrigatorias que falharam, com a mensagem.
        bloqueios: Vec<String>,
    },
    /// Nenhuma verificacao foi coletada: ausencia de pre-voo nao e evidencia
    /// de que o sistema esta preparado.
    #[error("etapa {etapa:?} nao valida: pre-voo sem nenhuma verificacao")]
    PreVooIncompleto {
        /// A etapa (sempre [`Etapa::Preparacao`]).
        etapa: Etapa,
    },
    /// [`Setup::validar`] chamado para a [`Etapa::Preparacao`]: essa etapa so
    /// se valida com o pre-voo coletado, via [`Setup::validar_preparacao`].
    #[error("etapa {etapa:?} exige validar_preparacao: o caminho generico nao prova o pre-voo")]
    PreparacaoExigePreVoo {
        /// A etapa (sempre [`Etapa::Preparacao`]).
        etapa: Etapa,
    },
    /// [`Setup::validar`] chamado para a [`Etapa::TesteConversa`]: essa etapa
    /// so se valida com a evidencia correlacionada da conversa, via
    /// [`Setup::validar_teste_conversa`]. QR lido, `getMe` ok ou canal online
    /// nao chegam aqui; o caminho generico nao grava esse aceite.
    #[error(
        "etapa {etapa:?} exige validar_teste_conversa: o caminho generico nao prova a conversa"
    )]
    ConversaExigeEvidencia {
        /// A etapa (sempre [`Etapa::TesteConversa`]).
        etapa: Etapa,
    },
    /// A evidencia da conversa nao descreve a configuracao atual ou nao prova
    /// entrega correlacionada no chat autorizado.
    #[error("etapa {etapa:?} nao valida: conversa nao provada ({recusa:?})")]
    ConversaNaoProvada {
        /// A etapa (sempre [`Etapa::TesteConversa`]).
        etapa: Etapa,
        /// O motivo da recusa, na ordem fixa de [`conversa::verificar`].
        recusa: conversa::Recusa,
    },
    /// [`Setup::concluir`] antes de tudo estar pronto.
    #[error("setup ainda nao esta pronto ({estado:?}); pendentes: {pendentes:?}")]
    NaoPronto {
        /// O estado global no momento.
        estado: EstadoGlobal,
        /// As etapas que impedem a conclusao.
        pendentes: Vec<Etapa>,
    },
}

/// Erro ao ler, gravar ou retomar um checkpoint.
#[derive(Debug, thiserror::Error)]
pub enum ErroCheckpoint {
    /// Falha de disco.
    #[error("falha de E/S no checkpoint do setup: {0}")]
    Io(#[from] std::io::Error),
    /// O arquivo nao e um checkpoint valido.
    #[error("checkpoint do setup ilegivel: {0}")]
    Formato(#[from] serde_json::Error),
    /// Formato de outra versao.
    #[error("checkpoint do setup na versao {encontrada}, esperada {VERSAO_CHECKPOINT}")]
    VersaoIncompativel {
        /// A versao encontrada no arquivo.
        encontrada: u32,
    },
}

/// O que persiste entre execucoes. Sem segredo por construcao: so enums e um
/// `bool`, uma versao opcional e campo desconhecido e recusado na leitura.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CheckpointSetup {
    /// Versao do formato ([`VERSAO_CHECKPOINT`]).
    pub versao: u32,
    /// Instalar, atualizar ou reparar.
    pub intencao: Intencao,
    /// Estado de cada etapa.
    pub etapas: BTreeMap<Etapa, EstadoEtapa>,
    /// O aceite final foi gravado?
    pub concluido: bool,
    /// Versao do programa com que as evidencias de [`Etapa::Preparacao`] foram
    /// coletadas. `None` enquanto nada foi registrado.
    pub versao_programa: Option<String>,
}

/// O que a casca realmente encontrou no disco e no processo, para reconciliar
/// com o checkpoint antes de retomar (#2084, item 3).
///
/// Sao fatos — nao caminhos nem segredos — para o core continuar puro e
/// testavel sem Tauri.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Observacao {
    /// Versao do programa encontrada no destino; `None` se o programa nao esta
    /// la (removido, nunca instalado ou ilegivel).
    pub versao_programa: Option<String>,
    /// A raiz da instalacao existe no disco.
    pub destino_presente: bool,
    /// A configuracao efetiva ([`crate::config_alheia`]) existe no destino.
    pub config_presente: bool,
    /// Ha um gateway desta instalacao rodando.
    pub gateway_rodando: bool,
    /// Estado da credencial do provedor escolhido, como o cofre o apresenta
    /// nesta execucao — sem o valor (#2087).
    ///
    /// `None` quando a casca nao a observou (provedor Cloud, cuja sessao tem
    /// restauracao propria, ou cofre ainda nao consultado): ausencia de
    /// observacao nao e evidencia de perda.
    pub credencial_provedor: Option<crate::credenciais::EstadoCredencial>,
    /// O cofre recusou a leitura nesta execucao (indisponivel, sem permissao,
    /// backend fora do alcance deste processo/sessao) (#2087, S04-p).
    ///
    /// Nao e prova de perda: o valor pode continuar la, ilegivel para esta
    /// execucao. Existe porque [`Self::credencial_provedor`] `None` sozinho
    /// significa "nao observado" — tratar a recusa como ausencia de observacao
    /// faria o checkpoint dizer "pronto" com a conversa impossivel.
    pub cofre_ilegivel: bool,
}

/// Diferenca entre o que o checkpoint afirma e o que existe agora.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum Divergencia {
    /// As evidencias de preparacao foram coletadas com outra versao do
    /// programa (ou o programa nao foi encontrado).
    VersaoDiferente {
        /// Versao gravada no checkpoint.
        registrada: Option<String>,
        /// Versao encontrada agora.
        encontrada: Option<String>,
    },
    /// O checkpoint tem evidencia de instalacao, mas a raiz sumiu do disco.
    DestinoAusente,
    /// A raiz existe, mas a configuracao efetiva sumiu.
    ConfigAusente,
    /// Ja existe um gateway desta instalacao rodando: a casca nao pode subir
    /// um segundo supervisor. Nao reabre etapa alguma.
    ProcessoEmExecucao,
    /// O checkpoint afirma a Inteligencia validada, mas o cofre observado nao
    /// tem credencial utilizavel para o provedor escolhido (ausente, nao
    /// configurada ou expirada). Reabre a Inteligencia e o que depende dela:
    /// sem isso a tela diria "pronto" e a conversa falharia na hora.
    CredencialPerdida {
        /// Estado observado no cofre, sem o valor.
        estado: crate::credenciais::EstadoCredencial,
    },
    /// O cofre observado esta trancado. Nao prova perda — o valor continua
    /// la —, entao a evidencia continua valendo; a divergencia existe para a
    /// tela oferecer o desbloqueio guiado em vez de recadastrar a chave.
    CredencialBloqueada,
    /// O cofre recusou a leitura (indisponivel ou sem permissao) e por isso o
    /// estado da credencial nao pode ser conferido (#2087, S04-p). Nao reabre
    /// a evidencia: recusa nao prova perda, e recadastrar a chave destruiria
    /// um valor que talvez esteja intacto. A tela encaminha para o fluxo de
    /// permissao/desbloqueio e o checkpoint deixa de ser lido como "pronto".
    CofreIlegivel,
}

/// Por que a heranca da instalacao anterior foi recusada (#2085, S02).
///
/// Atualizar nao repete o onboarding: o que o arquivo de escolhas e o disco
/// provam e herdado. Nada e herdado quando a jornada nao e uma atualizacao de
/// instalacao existente — rebaixar uma instalacao nova a "validada" seria
/// declarar sucesso pelo que se pretendia.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ErroHeranca {
    /// A jornada e uma instalacao nova: nao ha o que herdar.
    #[error("a jornada e '{intencao:?}', nao uma atualizacao de instalacao existente")]
    NaoEhAtualizacao {
        /// Intencao do Setup.
        intencao: Intencao,
    },
    /// O destino ou a configuracao efetiva nao existem no disco.
    #[error("a instalacao anterior nao foi encontrada no destino")]
    SemInstalacao,
    /// O arquivo de escolhas foi gravado para outra intencao.
    #[error("as escolhas sao de '{escolhas:?}' e o Setup e '{setup:?}'")]
    EscolhasDeOutraIntencao {
        /// Intencao gravada nas escolhas.
        escolhas: Intencao,
        /// Intencao do Setup.
        setup: Intencao,
    },
    /// As escolhas persistidas nao passam na validacao do contrato.
    #[error("as escolhas persistidas nao passam na validacao: {0}")]
    EscolhasInvalidas(#[from] ErroEscolha),
}

/// Alvo do cofre que guarda a credencial do provedor escolhido (#2087).
///
/// So o provedor online autenticado por chave tem credencial propria no alvo
/// `provedor_api`, identificado pelo mesmo nome que o `config.yml` usa
/// (`llm.openrouter`, `llm.openai`, `llm.claude`, `llm.chatgpt`). A sessao
/// Garra Cloud tem restauracao propria no boot (S04-i), o modelo local nao
/// guarda chave e o provedor por navegador oficial nao mora nesse alvo: para
/// esses `None` — alvo ausente e observacao ausente, nunca evidencia de perda.
pub fn alvo_da_credencial_do_provedor(backend: &Backend) -> Option<crate::credenciais::Alvo> {
    use crate::credenciais::{Alvo, CampoCredencial};
    use crate::instalacao::provedor_online::{Metodo, Provedor};
    let Backend::Online {
        provedor,
        autenticacao,
        ..
    } = backend
    else {
        return None;
    };
    if *autenticacao != Metodo::ChaveApi {
        return None;
    }
    let nome = match provedor {
        Provedor::ChatGpt => "chatgpt",
        Provedor::OpenAi => "openai",
        Provedor::Claude => "claude",
        Provedor::OpenRouter => "openrouter",
    };
    Some(Alvo::new(nome, CampoCredencial::ProvedorApi))
}

/// A maquina de estados do Setup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Setup {
    intencao: Intencao,
    etapas: BTreeMap<Etapa, EstadoEtapa>,
    concluido: bool,
    versao_programa: Option<String>,
}

impl Setup {
    /// Jornada nova: todas as etapas nao iniciadas.
    pub fn novo(intencao: Intencao) -> Self {
        Self {
            intencao,
            etapas: Etapa::TODAS
                .iter()
                .map(|e| (*e, EstadoEtapa::NaoIniciado))
                .collect(),
            concluido: false,
            versao_programa: None,
        }
    }

    /// Instalar, atualizar ou reparar.
    pub fn intencao(&self) -> Intencao {
        self.intencao
    }

    /// Estado de uma etapa.
    pub fn estado(&self, etapa: Etapa) -> EstadoEtapa {
        self.etapas
            .get(&etapa)
            .copied()
            .unwrap_or(EstadoEtapa::NaoIniciado)
    }

    /// O aceite final ja foi gravado (e nada mudou depois)?
    pub fn concluido(&self) -> bool {
        self.concluido
    }

    /// Versao do programa com que as evidencias atuais foram coletadas.
    pub fn versao_programa(&self) -> Option<&str> {
        self.versao_programa.as_deref()
    }

    /// Registra a versao encontrada nesta execucao. Uma versao nova reabre a
    /// preparacao (e o que depende dela): o que foi validado com a anterior
    /// nao descreve esta. Repetir a mesma versao nao reabre nada. Devolve as
    /// etapas que perderam estado.
    pub fn registrar_versao(&mut self, versao: &str) -> Vec<Etapa> {
        if self.versao_programa.as_deref() == Some(versao) {
            return Vec::new();
        }
        let primeira = self.versao_programa.is_none();
        self.versao_programa = Some(versao.to_string());
        if primeira {
            Vec::new()
        } else {
            self.reabrir(Etapa::Preparacao)
        }
    }

    /// Confere o checkpoint contra o que existe agora e reabre so as etapas
    /// cuja evidencia nao vale mais. Devolve as divergencias encontradas, em
    /// ordem fixa (versao, destino, configuracao, processo, credencial).
    ///
    /// Divergencia so e relatada quando ha evidencia a perder: instalacao
    /// nova (tudo nao iniciado) com destino ausente e o esperado.
    pub fn reconciliar(&mut self, obs: &Observacao) -> Vec<Divergencia> {
        let mut divergencias = Vec::new();
        match &self.versao_programa {
            Some(registrada) if obs.versao_programa.as_deref() != Some(registrada.as_str()) => {
                divergencias.push(Divergencia::VersaoDiferente {
                    registrada: Some(registrada.clone()),
                    encontrada: obs.versao_programa.clone(),
                });
                self.reabrir(Etapa::Preparacao);
            }
            _ => {}
        }
        if self.estado(Etapa::Destino) != EstadoEtapa::NaoIniciado {
            if !obs.destino_presente {
                divergencias.push(Divergencia::DestinoAusente);
                self.reabrir(Etapa::Destino);
            } else if !obs.config_presente {
                divergencias.push(Divergencia::ConfigAusente);
                self.reabrir(Etapa::Destino);
            }
        }
        if obs.gateway_rodando {
            divergencias.push(Divergencia::ProcessoEmExecucao);
        }
        // A credencial do provedor so e conferida quando ha evidencia a perder.
        // Cofre trancado nao prova perda: o valor continua la e o desbloqueio
        // guiado resolve, entao a evidencia fica e so a divergencia e relatada.
        if self.estado(Etapa::Inteligencia) != EstadoEtapa::NaoIniciado {
            match (obs.credencial_provedor, obs.cofre_ilegivel) {
                (Some(EstadoCredencial::Bloqueado), _) => {
                    divergencias.push(Divergencia::CredencialBloqueada);
                }
                (
                    Some(
                        estado @ (EstadoCredencial::Ausente
                        | EstadoCredencial::NaoConfigurado
                        | EstadoCredencial::Expirado),
                    ),
                    _,
                ) => {
                    divergencias.push(Divergencia::CredencialPerdida { estado });
                    self.reabrir(Etapa::Inteligencia);
                }
                // Recusa de leitura nao e ausencia de observacao: sem este
                // braco o preparo ficaria em silencio e a tela diria "pronto".
                (None, true) => divergencias.push(Divergencia::CofreIlegivel),
                (Some(EstadoCredencial::Configurado), _) | (None, false) => {}
            }
        }
        divergencias
    }

    /// Semeia o Setup de uma atualizacao com o que a instalacao anterior ja
    /// prova, para nao repetir o onboarding inteiro (#2085, S02).
    ///
    /// So herda as etapas cuja evidencia e **declaracao persistida** mais
    /// presenca no disco: idioma (trocar a lingua nunca invalida nada),
    /// destino (os tres diretorios existem) e identidade (nome e prompt
    /// validos no arquivo de escolhas). Preparacao, Inteligencia, Canal e
    /// TesteConversa continuam nao iniciadas: o binario novo exige pre-voo
    /// proprio, o modelo exige requisicao de prova e a conversa e o aceite —
    /// nada disso se herda de uma versao anterior. O checkpoint continua
    /// sendo a fonte das etapas que ja tinham evidencia de execucao
    /// ([`Setup::retomar`]).
    ///
    /// Idempotente: etapa que ja nao esta [`EstadoEtapa::NaoIniciado`] fica
    /// como esta e nao aparece no retorno. Em caso de recusa, nada muda.
    pub fn herdar_atualizacao(
        &mut self,
        escolhas: &Escolhas,
        obs: &Observacao,
    ) -> Result<Vec<Etapa>, ErroHeranca> {
        if !matches!(self.intencao, Intencao::Atualizar | Intencao::Reparar) {
            return Err(ErroHeranca::NaoEhAtualizacao {
                intencao: self.intencao,
            });
        }
        if escolhas.intencao != self.intencao {
            return Err(ErroHeranca::EscolhasDeOutraIntencao {
                escolhas: escolhas.intencao,
                setup: self.intencao,
            });
        }
        escolhas.validar()?;
        if !obs.destino_presente || !obs.config_presente {
            return Err(ErroHeranca::SemInstalacao);
        }
        let mut herdadas = Vec::new();
        for etapa in [Etapa::Idioma, Etapa::Destino, Etapa::Identidade] {
            if self.estado(etapa) == EstadoEtapa::NaoIniciado {
                self.definir(etapa, EstadoEtapa::Validado);
                herdadas.push(etapa);
            }
        }
        Ok(herdadas)
    }

    /// Dependencias de `etapa` ainda nao satisfeitas.
    pub fn dependencias_pendentes(&self, etapa: Etapa) -> Vec<Etapa> {
        etapa
            .dependencias()
            .iter()
            .copied()
            .filter(|d| !self.estado(*d).satisfaz())
            .collect()
    }

    /// Comeca (ou recomeca) uma etapa. Parte de nao iniciada, falha,
    /// cancelada ou — numa opcional — pulada. Etapa validada nao recomeca por
    /// aqui: use [`Setup::reabrir`], que tambem derruba os dependentes.
    pub fn iniciar(&mut self, etapa: Etapa) -> Result<(), ErroTransicao> {
        let estado = self.estado(etapa);
        if !matches!(
            estado,
            EstadoEtapa::NaoIniciado
                | EstadoEtapa::Falhou
                | EstadoEtapa::Cancelado
                | EstadoEtapa::NaoSelecionado
        ) {
            return Err(ErroTransicao::EstadoInvalido { etapa, estado });
        }
        let pendentes = self.dependencias_pendentes(etapa);
        if !pendentes.is_empty() {
            return Err(ErroTransicao::DependenciasPendentes { etapa, pendentes });
        }
        if estado == EstadoEtapa::NaoSelecionado {
            // Quem dependia do "pulado" passa a depender de uma escolha nova.
            self.reabrir_dependentes(etapa);
        }
        self.definir(etapa, EstadoEtapa::EmAndamento);
        Ok(())
    }

    /// A operacao em curso parou para esperar o usuario.
    pub fn aguardar_acao(&mut self, etapa: Etapa) -> Result<(), ErroTransicao> {
        self.exigir(etapa, &[EstadoEtapa::EmAndamento])?;
        self.definir(etapa, EstadoEtapa::AguardandoAcao);
        Ok(())
    }

    /// O usuario agiu; a operacao continua.
    pub fn acao_recebida(&mut self, etapa: Etapa) -> Result<(), ErroTransicao> {
        self.exigir(etapa, &[EstadoEtapa::AguardandoAcao])?;
        self.definir(etapa, EstadoEtapa::EmAndamento);
        Ok(())
    }

    /// A etapa terminou com evidencia.
    ///
    /// A [`Etapa::Preparacao`] e recusada aqui: ela so se valida com o pre-voo
    /// coletado, por [`Setup::validar_preparacao`]; a [`Etapa::TesteConversa`]
    /// tambem, por [`Setup::validar_teste_conversa`] — QR lido, `getMe` ok ou
    /// canal online nao provam que a resposta voltou ao chat certo. As demais
    /// etapas seguem validadas por este caminho.
    pub fn validar(&mut self, etapa: Etapa) -> Result<(), ErroTransicao> {
        if etapa == Etapa::Preparacao {
            return Err(ErroTransicao::PreparacaoExigePreVoo { etapa });
        }
        if etapa == Etapa::TesteConversa {
            return Err(ErroTransicao::ConversaExigeEvidencia { etapa });
        }
        self.exigir(
            etapa,
            &[EstadoEtapa::EmAndamento, EstadoEtapa::AguardandoAcao],
        )?;
        self.definir(etapa, EstadoEtapa::Validado);
        Ok(())
    }

    /// Valida a [`Etapa::Preparacao`] contra o pre-voo realmente coletado.
    ///
    /// Diferente de [`Setup::validar`], exige o resultado das verificacoes do
    /// sistema: falha obrigatoria recusa a transicao e pre-voo vazio nao conta
    /// como evidencia. Verificacao opcional que so alerta nao bloqueia.
    pub fn validar_preparacao(&mut self, pre_voo: &PreVoo) -> Result<(), ErroTransicao> {
        let etapa = Etapa::Preparacao;
        self.exigir(
            etapa,
            &[EstadoEtapa::EmAndamento, EstadoEtapa::AguardandoAcao],
        )?;
        if pre_voo.verificacoes().is_empty() {
            return Err(ErroTransicao::PreVooIncompleto { etapa });
        }
        let bloqueios: Vec<String> = pre_voo
            .bloqueios()
            .into_iter()
            .map(|v| match &v.situacao {
                Situacao::Falha(motivo) => format!("{}: {motivo}", v.nome),
                // `bloqueia()` exige `Situacao::Falha`; os demais casos nao
                // chegam aqui, mas nao inventamos mensagem vazia.
                outra => format!("{}: {outra:?}", v.nome),
            })
            .collect();
        if !bloqueios.is_empty() {
            return Err(ErroTransicao::PreVooBloqueado { etapa, bloqueios });
        }
        self.definir(etapa, EstadoEtapa::Validado);
        Ok(())
    }

    /// Valida a [`Etapa::TesteConversa`] contra a evidencia da conversa real.
    ///
    /// Diferente de [`Setup::validar`], exige a prova correlacionada (S09):
    /// canal/chat autorizados, backend/modelo, versao, instalacao e revisao de
    /// configuracao atuais, dentro da validade, com o identificador do teste
    /// ecoado na resposta. Sem isso a etapa continua como estava e o aceite
    /// final segue recusado.
    ///
    /// Etapa ja validada aceita **reteste**: a tela reabre o teste para
    /// diagnostico ou depois de trocar a configuracao e coleta evidencia nova.
    /// A prova fresca substitui a anterior; recusa nao derruba a validacao
    /// existente nem conclui com prova antiga.
    pub fn validar_teste_conversa(
        &mut self,
        ev: &conversa::EvidenciaConversa,
        ctx: &conversa::Contexto,
    ) -> Result<(), ErroTransicao> {
        let etapa = Etapa::TesteConversa;
        self.exigir(
            etapa,
            &[
                EstadoEtapa::EmAndamento,
                EstadoEtapa::AguardandoAcao,
                EstadoEtapa::Validado,
            ],
        )?;
        conversa::verificar(ev, ctx)
            .map_err(|recusa| ErroTransicao::ConversaNaoProvada { etapa, recusa })?;
        self.definir(etapa, EstadoEtapa::Validado);
        Ok(())
    }

    /// A operacao em curso falhou.
    pub fn falhar(&mut self, etapa: Etapa) -> Result<(), ErroTransicao> {
        self.exigir(
            etapa,
            &[EstadoEtapa::EmAndamento, EstadoEtapa::AguardandoAcao],
        )?;
        self.definir(etapa, EstadoEtapa::Falhou);
        Ok(())
    }

    /// O usuario cancelou a operacao em curso.
    pub fn cancelar(&mut self, etapa: Etapa) -> Result<(), ErroTransicao> {
        self.exigir(
            etapa,
            &[EstadoEtapa::EmAndamento, EstadoEtapa::AguardandoAcao],
        )?;
        self.definir(etapa, EstadoEtapa::Cancelado);
        Ok(())
    }

    /// Pula deliberadamente uma etapa opcional. Nao vale com operacao em
    /// curso (cancele antes). Se a etapa estava validada, quem dependia dela
    /// perde a evidencia — o teste de conversa feito com um canal externo nao
    /// prova a configuracao sem ele.
    pub fn pular(&mut self, etapa: Etapa) -> Result<(), ErroTransicao> {
        if !etapa.opcional() {
            return Err(ErroTransicao::NaoOpcional(etapa));
        }
        let estado = self.estado(etapa);
        if estado.em_curso() {
            return Err(ErroTransicao::EstadoInvalido { etapa, estado });
        }
        if estado == EstadoEtapa::NaoSelecionado {
            // Reaplicar a mesma escolha nao e mudanca: o aceite continua.
            return Ok(());
        }
        self.reabrir_dependentes(etapa);
        self.definir(etapa, EstadoEtapa::NaoSelecionado);
        Ok(())
    }

    /// Reabre uma etapa e tudo que depende dela, transitivamente. Devolve as
    /// etapas que perderam estado, em ordem topologica.
    ///
    /// A propria etapa volta a nao iniciada sempre (a pessoa quer refaze-la).
    /// Nos dependentes, so quem tinha estado a perder volta a nao iniciado:
    /// uma etapa opcional deliberadamente pulada continua pulada.
    pub fn reabrir(&mut self, etapa: Etapa) -> Vec<Etapa> {
        let mut reabertas = Vec::new();
        if self.estado(etapa) != EstadoEtapa::NaoIniciado {
            reabertas.push(etapa);
        }
        self.definir(etapa, EstadoEtapa::NaoIniciado);
        reabertas.extend(self.reabrir_dependentes(etapa));
        self.concluido = false;
        reabertas
    }

    /// Aplica uma mudanca de configuracao: reabre a etapa afetada e so os seus
    /// dependentes. Devolve as etapas que perderam estado.
    pub fn invalidar(&mut self, mudanca: Mudanca) -> Vec<Etapa> {
        self.reabrir(mudanca.etapa())
    }

    /// O estado da jornada inteira.
    pub fn estado_global(&self) -> EstadoGlobal {
        if self
            .etapas
            .values()
            .any(|e| matches!(e, EstadoEtapa::Falhou))
        {
            return EstadoGlobal::PrecisaCorrecao;
        }
        if self.pendentes_para_concluir().is_empty() {
            EstadoGlobal::Pronto
        } else {
            EstadoGlobal::Incompleto
        }
    }

    /// Etapas que ainda impedem a conclusao, em ordem topologica.
    pub fn pendentes_para_concluir(&self) -> Vec<Etapa> {
        Etapa::TODAS
            .iter()
            .copied()
            .filter(|e| {
                let estado = self.estado(*e);
                let ok = if e.opcional() {
                    estado.satisfaz()
                } else {
                    estado == EstadoEtapa::Validado
                };
                !ok
            })
            .collect()
    }

    /// Grava o aceite final. Recusa enquanto o estado global nao for
    /// [`EstadoGlobal::Pronto`] — o que exige o teste de conversa validado.
    pub fn concluir(&mut self) -> Result<(), ErroTransicao> {
        let estado = self.estado_global();
        if estado != EstadoGlobal::Pronto {
            return Err(ErroTransicao::NaoPronto {
                estado,
                pendentes: self.pendentes_para_concluir(),
            });
        }
        self.concluido = true;
        Ok(())
    }

    /// O checkpoint a persistir.
    pub fn checkpoint(&self) -> CheckpointSetup {
        CheckpointSetup {
            versao: VERSAO_CHECKPOINT,
            intencao: self.intencao,
            etapas: self.etapas.clone(),
            concluido: self.concluido,
            versao_programa: self.versao_programa.clone(),
        }
    }

    /// Reconstroi a maquina a partir de um checkpoint lido do disco.
    ///
    /// Normaliza em vez de confiar: etapa em curso volta a nao iniciada (a
    /// operacao foi interrompida e o desfecho e desconhecido); etapa
    /// obrigatoria marcada como pulada volta a nao iniciada; etapa
    /// validada/pulada cujas dependencias nao estao satisfeitas e reaberta;
    /// etapa ausente comeca nao iniciada; e `concluido` so sobrevive se o
    /// resultado continuar pronto.
    pub fn retomar(cp: CheckpointSetup) -> Result<Self, ErroCheckpoint> {
        if cp.versao != VERSAO_CHECKPOINT {
            return Err(ErroCheckpoint::VersaoIncompativel {
                encontrada: cp.versao,
            });
        }
        let mut setup = Setup::novo(cp.intencao);
        for etapa in Etapa::TODAS {
            let lido = cp
                .etapas
                .get(&etapa)
                .copied()
                .unwrap_or(EstadoEtapa::NaoIniciado);
            let mut estado = match lido {
                e if e.em_curso() => EstadoEtapa::NaoIniciado,
                EstadoEtapa::NaoSelecionado if !etapa.opcional() => EstadoEtapa::NaoIniciado,
                e => e,
            };
            // TODAS e topologica: as dependencias ja foram normalizadas.
            // Pular continua sendo a escolha (nao e evidencia), e nao
            // iniciada nao tem o que perder. Validada, falha ou cancelada
            // pendurada numa dependencia nao satisfeita so chega aqui por
            // checkpoint editado ou corrompido: reabre.
            if !matches!(
                estado,
                EstadoEtapa::NaoSelecionado | EstadoEtapa::NaoIniciado
            ) && !setup.dependencias_pendentes(etapa).is_empty()
            {
                estado = EstadoEtapa::NaoIniciado;
            }
            setup.etapas.insert(etapa, estado);
        }
        setup.concluido = cp.concluido && setup.estado_global() == EstadoGlobal::Pronto;
        setup.versao_programa = cp.versao_programa;
        Ok(setup)
    }

    fn exigir(&self, etapa: Etapa, aceitos: &[EstadoEtapa]) -> Result<(), ErroTransicao> {
        let estado = self.estado(etapa);
        if aceitos.contains(&estado) {
            Ok(())
        } else {
            Err(ErroTransicao::EstadoInvalido { etapa, estado })
        }
    }

    /// Toda mudanca de estado derruba o aceite final: ele vale para o
    /// conjunto de evidencias de quando foi gravado, nao para o seguinte.
    fn definir(&mut self, etapa: Etapa, estado: EstadoEtapa) {
        self.etapas.insert(etapa, estado);
        self.concluido = false;
    }

    fn reabrir_dependentes(&mut self, etapa: Etapa) -> Vec<Etapa> {
        let mut reabertas = Vec::new();
        for dep in etapa.dependentes() {
            match self.estado(dep) {
                EstadoEtapa::NaoIniciado | EstadoEtapa::NaoSelecionado => {}
                _ => {
                    self.definir(dep, EstadoEtapa::NaoIniciado);
                    reabertas.push(dep);
                }
            }
        }
        self.concluido = false;
        reabertas
    }
}

/// Resultado de preparar a jornada de atualizacao (#2085, S02).
///
/// `setup` ja reflete o que a instalacao anterior prova; a casca persiste
/// [`Setup::checkpoint`] com [`gravar_checkpoint`]. `herdadas` e
/// `divergencias` existem para a interface explicar o que foi aproveitado e o
/// que mudou — nada disso e silencioso.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparoAtualizacao {
    /// Jornada retomada e reconciliada com o disco.
    pub setup: Setup,
    /// Etapas que deixaram de estar nao iniciadas por heranca.
    pub herdadas: Vec<Etapa>,
    /// Diferencas entre o checkpoint anterior e o que existe agora.
    pub divergencias: Vec<Divergencia>,
}

/// Por que o preparo da jornada de atualizacao foi recusado (#2085, S02).
#[derive(Debug, thiserror::Error)]
pub enum ErroPreparo {
    /// As escolhas persistidas nao passam na validacao do contrato.
    #[error("as escolhas do Setup nao passam na validacao: {0}")]
    EscolhasInvalidas(#[from] ErroEscolha),
    /// O checkpoint e de outra intencao: retomar misturaria jornadas.
    #[error("o checkpoint e de '{checkpoint:?}' e as escolhas sao de '{escolhas:?}'")]
    CheckpointDeOutraIntencao {
        /// Intencao gravada no checkpoint.
        checkpoint: Intencao,
        /// Intencao das escolhas atuais.
        escolhas: Intencao,
    },
    /// O checkpoint lido nao descreve uma jornada valida.
    #[error("retomar o checkpoint do Setup: {0}")]
    Retomada(#[from] ErroCheckpoint),
    /// A instalacao anterior nao sustenta a heranca pedida.
    #[error("herdar a instalacao anterior: {0}")]
    Heranca(#[from] ErroHeranca),
}

/// Prepara a jornada de atualizacao a partir do que a instalacao anterior
/// prova no disco (#2085, S02).
///
/// Recebe as escolhas, o checkpoint da execucao anterior (se houver) e o que a
/// casca encontrou agora; devolve a [`Setup`] retomada, as etapas herdadas e
/// as divergencias relatadas. O preparo **nao toca no disco**: quem grava o
/// checkpoint devolvido e a casca, com [`gravar_checkpoint`], e uma recusa nao
/// deixa jornada pela metade em lugar nenhum.
///
/// Ordem deliberada: reconciliar **antes** de registrar a versao nova.
/// Registrar primeiro apagaria a divergencia (o registro passaria a coincidir
/// com o observado) e a pessoa perderia o aviso de que o binario mudou.
pub fn preparar_atualizacao(
    escolhas: &Escolhas,
    checkpoint: Option<CheckpointSetup>,
    obs: &Observacao,
) -> Result<PreparoAtualizacao, ErroPreparo> {
    escolhas.validar()?;
    let mut setup = match checkpoint {
        Some(cp) => {
            if cp.intencao != escolhas.intencao {
                return Err(ErroPreparo::CheckpointDeOutraIntencao {
                    checkpoint: cp.intencao,
                    escolhas: escolhas.intencao,
                });
            }
            Setup::retomar(cp)?
        }
        None => Setup::novo(escolhas.intencao),
    };
    let herdadas = match setup.intencao() {
        Intencao::Atualizar | Intencao::Reparar => setup.herdar_atualizacao(escolhas, obs)?,
        // Instalacao nova nao tem o que herdar: o disco pode ate ter restos de
        // uma instalacao removida, e nada ali e evidencia desta jornada.
        Intencao::Instalar => Vec::new(),
    };
    let divergencias = setup.reconciliar(obs);
    if let Some(versao) = obs.versao_programa.as_deref() {
        setup.registrar_versao(versao);
    }
    Ok(PreparoAtualizacao {
        setup,
        herdadas,
        divergencias,
    })
}

/// O caminho do checkpoint dentro de `config_dir`.
pub fn arquivo_checkpoint(config_dir: &Path) -> PathBuf {
    config_dir.join(ARQUIVO_CHECKPOINT)
}

/// Contador para o nome do temporario: duas gravacoes concorrentes no mesmo
/// processo nunca disputam o mesmo arquivo.
static SEQUENCIA_TMP: AtomicU64 = AtomicU64::new(0);

/// Quantos nomes de temporario ocupados [`gravar_checkpoint`] pula antes de
/// desistir.
const TENTATIVAS_TMP: u32 = 16;

/// Grava o checkpoint em `config_dir` com troca atomica: escreve um temporario
/// no mesmo diretorio (criado com `create_new`, para nunca reaproveitar o
/// arquivo de outro escritor), forca para o disco e so entao o renomeia por
/// cima do checkpoint. Uma queda no meio deixa o checkpoint anterior intacto.
pub fn gravar_checkpoint(config_dir: &Path, cp: &CheckpointSetup) -> Result<(), ErroCheckpoint> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    gravar_checkpoint_com(config_dir, cp, nanos)
}

/// O nome do temporario de uma tentativa de gravacao de `arquivo`.
fn nome_tmp(config_dir: &Path, arquivo: &str, nanos: u128, sequencia: u64) -> PathBuf {
    config_dir.join(format!(
        ".{arquivo}.{}.{nanos}.{sequencia}.tmp",
        std::process::id()
    ))
}

/// Grava `bytes` em `config_dir/arquivo` com troca atomica: temporario no
/// mesmo diretorio (criado com `create_new`), `sync_all` e `rename` por cima do
/// destino. Usado pelo checkpoint e pelas escolhas do Setup, para que os dois
/// documentos compartilhem a mesma garantia de troca.
pub(crate) fn gravar_bytes_atomico(
    config_dir: &Path,
    arquivo: &str,
    bytes: &[u8],
    nanos: u128,
) -> std::io::Result<()> {
    let destino = config_dir.join(arquivo);
    // O nome leva pid, sequencia e relogio; mesmo assim um temporario orfao
    // de um processo morto (crash entre o `create_new` e o `rename`) pode
    // ocupar o nome se o pid for reciclado. `create_new` recusado so prova que
    // o caminho existe — tenta o proximo nome em vez de desistir, e nunca
    // apaga o que nao criou.
    let mut tentativa = 0;
    let tmp = loop {
        let tmp = nome_tmp(
            config_dir,
            arquivo,
            nanos,
            SEQUENCIA_TMP.fetch_add(1, Ordering::Relaxed),
        );
        let mut opcoes = std::fs::OpenOptions::new();
        opcoes.write(true).create_new(true);
        // Estes documentos guardam o chat do dono (telefone) e o estado do
        // Setup: so o proprio usuario le. O `rename` preserva o modo do
        // temporario, entao o destino nasce 0600 mesmo em diretorio 0755.
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opcoes.mode(0o600);
        }
        let aberto = opcoes.open(&tmp);
        match aberto {
            Ok(mut f) => {
                // Daqui em diante o temporario e nosso: erro o apaga.
                let escrito = f.write_all(bytes).and_then(|()| f.sync_all());
                drop(f);
                if let Err(e) = escrito {
                    let _ = std::fs::remove_file(&tmp);
                    return Err(e);
                }
                break tmp;
            }
            Err(e)
                if e.kind() == std::io::ErrorKind::AlreadyExists && tentativa < TENTATIVAS_TMP =>
            {
                tentativa += 1;
            }
            Err(e) => return Err(e),
        }
    };
    if let Err(e) = std::fs::rename(&tmp, &destino) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    // Best-effort: torna o rename duravel em queda de energia (Unix). Falhar
    // aqui nao desfaz a troca, que ja aconteceu.
    #[cfg(unix)]
    if let Ok(dir) = std::fs::File::open(config_dir) {
        let _ = dir.sync_all();
    }
    Ok(())
}

/// [`gravar_checkpoint`] com o relogio injetado (teste).
fn gravar_checkpoint_com(
    config_dir: &Path,
    cp: &CheckpointSetup,
    nanos: u128,
) -> Result<(), ErroCheckpoint> {
    let bytes = serde_json::to_vec_pretty(cp)?;
    gravar_bytes_atomico(config_dir, ARQUIVO_CHECKPOINT, &bytes, nanos)?;
    Ok(())
}

/// Le o checkpoint de `config_dir`. `Ok(None)` quando ainda nao existe
/// (primeira execucao). Arquivo ilegivel, com campo desconhecido ou de outra
/// versao e erro — a casca decide recomecar, nunca adivinha o conteudo.
pub fn ler_checkpoint(config_dir: &Path) -> Result<Option<CheckpointSetup>, ErroCheckpoint> {
    let bytes = match std::fs::read(arquivo_checkpoint(config_dir)) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let cp: CheckpointSetup = serde_json::from_slice(&bytes)?;
    if cp.versao != VERSAO_CHECKPOINT {
        return Err(ErroCheckpoint::VersaoIncompativel {
            encontrada: cp.versao,
        });
    }
    Ok(Some(cp))
}

#[cfg(test)]
#[path = "setup/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "setup/da_tela_tests.rs"]
mod da_tela_tests;

#[cfg(test)]
#[path = "setup/escolhas_tests.rs"]
mod escolhas_tests;

#[cfg(test)]
#[path = "setup/assistente_tests.rs"]
mod assistente_tests;

#[cfg(test)]
#[path = "setup/conversa_tests.rs"]
mod conversa_tests;

#[cfg(test)]
#[path = "setup/evidencia_tests.rs"]
mod evidencia_tests;

#[cfg(test)]
#[path = "setup/selo_tests.rs"]
mod selo_tests;

#[cfg(test)]
#[path = "setup/vinculo_tests.rs"]
mod vinculo_tests;
