//! Contrato compartilhado de escolhas do **Garra Setup** (#2084, S01).
//!
//! O [`crate::setup`] diz *em que estado* cada etapa esta; este modulo diz
//! *o que foi escolhido* — destino, idioma, backend, identidade e canal — num
//! unico tipo versionado que a CLI e a casca Tauri podem ler e validar do
//! mesmo jeito. Duas regras sao estruturais:
//!
//! 1. **Sem segredo por construcao.** Nao ha campo para token de bot, chave de
//!    API ou sessao do WhatsApp. O que existe e `credencial_provedor: bool` e
//!    `credencial_canal: bool` — presenca, para detectar troca de credencial,
//!    nunca o valor. O cofre e o fluxo de cada canal continuam donos do valor.
//! 2. **Nenhum write por fallback de diretorio.** [`Destino`] exige caminhos
//!    absolutos, distintos entre si e sem aninhamento em nenhuma direcao: um
//!    campo dentro do outro faria uma limpeza de programa alcançar dados (ou o
//!    contrario), que e exatamente a escrita acidental em outra area que o
//!    aceite do S01 proibe.
//!
//! [`Escolhas::divergencias`] compara duas versoes das escolhas e devolve so
//! as [`Mudanca`]s reais, em ordem fixa; [`Escolhas::aplicar`] entrega isso ao
//! [`crate::setup::Setup`], que reabre a etapa afetada e apenas os seus
//! dependentes. O idioma nao reabre etapa nenhuma (trocar a lingua das telas
//! nao desmente uma instalacao), mas entra na revisao da configuracao
//! ([`crate::setup::selo::revisao_das_escolhas`]): ele vira
//! `agent.persona_lang`, e uma prova de conversa coletada com outra persona
//! deixa de descrever a configuracao atual.

use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::onboarding::{NOME_MAX_CHARS, OnboardingPersistido};

mod identidade;
use crate::instalacao::provedor_online::{self, Metodo as MetodoOficial, Provedor as Servico};
use crate::provedor::Provedor;
use crate::setup::{Etapa, Intencao, Mudanca, Setup};
pub use identidade::{Identidade, PromptEfetivo};

pub use crate::onboarding::Idioma;

/// Versao do formato persistido das escolhas. Sobe quando o formato muda de
/// forma incompativel.
pub const VERSAO_ESCOLHAS: u32 = 1;

/// Nome do arquivo que guarda as escolhas do Setup, ao lado do checkpoint.
pub const ARQUIVO_ESCOLHAS: &str = "setup-escolhas.json";

/// Teto do nome do modelo, em caracteres. Mesmo teto do
/// [`crate::provedor`] — o valor vai para o mesmo `set-routing`.
pub const MODELO_MAX_CHARS: usize = 200;

/// Teto do prompt de sistema opcional, em caracteres.
pub const PROMPT_MAX_CHARS: usize = 2000;

/// Qual dos tres diretorios do destino.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Campo {
    /// Onde o programa fica instalado.
    Programa,
    /// Onde `config.yml`, banco e sessoes vivem.
    Dados,
    /// Onde os modelos locais ficam.
    Modelos,
}

impl std::fmt::Display for Campo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let rotulo = match self {
            Campo::Programa => "programa",
            Campo::Dados => "dados",
            Campo::Modelos => "modelos",
        };
        f.write_str(rotulo)
    }
}

/// Escolha recusada. As mensagens sao para a webview e nunca carregam
/// segredo — so caminho, campo e limite.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ErroEscolha {
    /// Caminho relativo ou vazio: o destino tem de ser absoluto.
    #[error("o diretorio de {campo} precisa ser um caminho absoluto")]
    CaminhoRelativo {
        /// Campo recusado.
        campo: Campo,
    },
    /// Dois campos apontam para o mesmo diretorio.
    #[error("os diretorios de {a} e {b} sao o mesmo caminho")]
    CaminhosIguais {
        /// Primeiro campo, na ordem do contrato.
        a: Campo,
        /// Segundo campo.
        b: Campo,
    },
    /// Um campo esta dentro do outro.
    #[error("o diretorio de {interno} esta dentro do de {externo}")]
    CaminhoContido {
        /// O campo interno.
        interno: Campo,
        /// O campo externo.
        externo: Campo,
    },
    /// Nome do assistente vazio.
    #[error("o nome do assistente nao pode ficar vazio")]
    NomeVazio,
    /// Nome acima de [`NOME_MAX_CHARS`].
    #[error("o nome do assistente passa de {NOME_MAX_CHARS} caracteres")]
    NomeLongo,
    /// Prompt acima de [`PROMPT_MAX_CHARS`].
    #[error("o prompt de sistema passa de {PROMPT_MAX_CHARS} caracteres")]
    PromptLongo,
    /// Pedido de restaurar o prompt padrao junto com um prompt definido: as
    /// duas acoes se excluem (#2086).
    #[error("restaurar o prompt padrao e definir um prompt sao acoes exclusivas")]
    PromptContraditorio,
    /// Backend local/online sem modelo.
    #[error("escolha um modelo para o backend selecionado")]
    ModeloVazio,
    /// Metodo de autenticacao que o servico nao oferece (#2089): so a matriz
    /// de `instalacao::provedor_online` decide, nunca a tela nem o arquivo.
    #[error("este provedor nao oferece esse metodo de autenticacao")]
    MetodoNaoSuportadoServico,
    /// Modelo acima de [`MODELO_MAX_CHARS`].
    #[error("o nome do modelo passa de {MODELO_MAX_CHARS} caracteres")]
    ModeloLongo,
    /// Formato de outra versao.
    #[error("escolhas do setup na versao {encontrada}, esperada {VERSAO_ESCOLHAS}")]
    VersaoIncompativel {
        /// Versao lida.
        encontrada: u32,
    },
}

/// Falha ao gravar ou ler o documento de escolhas no disco.
///
/// Separado de [`ErroEscolha`] porque carrega erros de sistema (que nao sao
/// comparaveis nem clonaveis como uma escolha recusada); a recusa de conteudo
/// continua chegando embrulhada em [`ErroEscolhasDisco::Invalido`].
#[derive(Debug, thiserror::Error)]
pub enum ErroEscolhasDisco {
    /// Falha de disco na gravacao ou leitura.
    #[error("falha de E/S nas escolhas do setup: {0}")]
    Io(#[from] std::io::Error),
    /// O arquivo nao e JSON valido ou nao e um documento de escolhas.
    #[error("escolhas do setup ilegiveis: {0}")]
    Formato(#[from] serde_json::Error),
    /// O documento existe mas viola o contrato (versao, destino, etc.).
    #[error(transparent)]
    Invalido(#[from] ErroEscolha),
}

/// Onde a instalacao vive: programa, dados/configuracao e modelos separados.
///
/// Os caminhos sao normalizados na construcao (`.`, `..` e separador final
/// somem), para que duas grafias do mesmo diretorio nao passem como destinos
/// diferentes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Destino {
    /// Raiz do programa instalado.
    pub programa: PathBuf,
    /// Diretorio de dados e configuracao.
    pub dados: PathBuf,
    /// Diretorio dos modelos locais.
    pub modelos: PathBuf,
}

impl Destino {
    /// Valida e normaliza os tres diretorios.
    pub fn novo(
        programa: impl AsRef<Path>,
        dados: impl AsRef<Path>,
        modelos: impl AsRef<Path>,
    ) -> Result<Self, ErroEscolha> {
        let programa = normalizar(programa.as_ref());
        let dados = normalizar(dados.as_ref());
        let modelos = normalizar(modelos.as_ref());
        let d = Self {
            programa,
            dados,
            modelos,
        };
        d.validar()?;
        Ok(d)
    }

    /// Confere de novo (usado ao desserializar escolhas de disco).
    pub fn validar(&self) -> Result<(), ErroEscolha> {
        let campos = [
            (Campo::Programa, &self.programa),
            (Campo::Dados, &self.dados),
            (Campo::Modelos, &self.modelos),
        ];
        for (campo, caminho) in campos {
            if !caminho.is_absolute() || caminho.as_os_str().is_empty() {
                return Err(ErroEscolha::CaminhoRelativo { campo });
            }
        }
        for (i, (a, pa)) in campos.iter().enumerate() {
            for (b, pb) in &campos[i + 1..] {
                if iguais(pa, pb) {
                    return Err(ErroEscolha::CaminhosIguais { a: *a, b: *b });
                }
                // Aninhamento so e perigoso quando envolve o PROGRAMA: uma
                // desinstalacao/limpeza da raiz do programa alcancaria dados
                // (ou o contrario). Dados e modelos podem estar um dentro do
                // outro — o layout padrao guarda modelos sob dados, e ambos
                // sao apagados juntos de proposito.
                if !(matches!(a, Campo::Programa) || matches!(b, Campo::Programa)) {
                    continue;
                }
                if contem(pa, pb) {
                    return Err(ErroEscolha::CaminhoContido {
                        interno: *a,
                        externo: *b,
                    });
                }
                if contem(pb, pa) {
                    return Err(ErroEscolha::CaminhoContido {
                        interno: *b,
                        externo: *a,
                    });
                }
            }
        }
        Ok(())
    }
}

/// Chave de comparacao: componentes normalizados, sem `.`/`..`, em minúsculas
/// no Windows (o volume nao distingue caixa).
fn chave(p: &Path) -> Vec<String> {
    normalizar(p)
        .components()
        .map(|c| {
            let s = c.as_os_str().to_string_lossy();
            if cfg!(windows) {
                s.to_lowercase()
            } else {
                s.into_owned()
            }
        })
        .collect()
}

fn iguais(a: &Path, b: &Path) -> bool {
    chave(a) == chave(b)
}

/// `a` esta estritamente dentro de `b`.
fn contem(a: &Path, b: &Path) -> bool {
    let (ca, cb) = (chave(a), chave(b));
    ca.len() > cb.len() && ca.starts_with(&cb)
}

/// Normaliza sem tocar no disco: resolve `.`, aplica `..` sobre componente
/// normal (nunca acima da raiz) e remove separador final.
pub fn normalizar(p: &Path) -> PathBuf {
    let mut saida = PathBuf::new();
    for c in p.components() {
        match c {
            Component::Prefix(prefix) => saida.push(prefix.as_os_str()),
            Component::RootDir => saida.push(std::path::MAIN_SEPARATOR_STR),
            Component::CurDir => {}
            Component::ParentDir => {
                let pode_subir =
                    matches!(saida.components().next_back(), Some(Component::Normal(_)));
                if pode_subir {
                    saida.pop();
                } else if p.is_relative() {
                    saida.push("..");
                }
            }
            Component::Normal(n) => saida.push(n),
        }
    }
    if saida.as_os_str().is_empty() {
        saida.push(".");
    }
    saida
}

/// Qual inteligencia o Setup vai usar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "tipo")]
pub enum Backend {
    /// Garra Cloud (obrigatorio para o Setup completo). O login e o fluxo
    /// dele; nao ha chave a gravar pelo `set-routing`.
    GarraCloud,
    /// Provedor online com metodo de autenticacao explicito (#2089).
    ///
    /// `provedor` e `autenticacao` sao **opcionais na leitura**: documentos
    /// gravados antes da #2089 so tinham `modelo`, e o contrato deles era o
    /// OpenRouter por chave — o mesmo `llm.openrouter` que o `set-routing`
    /// grava. Sem o default, um arquivo valido de ontem viraria erro hoje.
    Online {
        /// Servico consultado ([`Servico`]).
        #[serde(default = "openrouter_padrao")]
        provedor: Servico,
        /// Como a conta e autenticada ([`MetodoOficial`]).
        #[serde(default)]
        autenticacao: MetodoOficial,
        /// Modelo escolhido.
        modelo: String,
    },
    /// Modelo local via Ollama (`llm.ollama`, `127.0.0.1:11434`).
    Local {
        /// Modelo escolhido.
        modelo: String,
    },
}

/// Default do campo `provedor` para documentos anteriores a #2089.
fn openrouter_padrao() -> Servico {
    Servico::OpenRouter
}

impl Backend {
    /// Provedor online por chave, ja validado: o formato pre-#2089
    /// (OpenRouter por chave).
    pub fn online(modelo: &str) -> Result<Self, ErroEscolha> {
        Self::online_api(Servico::OpenRouter, MetodoOficial::ChaveApi, modelo)
    }

    /// Provedor online com servico e metodo explicitos, ja validados contra a
    /// matriz de [`provedor_online::metodos`].
    pub fn online_api(
        provedor: Servico,
        autenticacao: MetodoOficial,
        modelo: &str,
    ) -> Result<Self, ErroEscolha> {
        let modelo = validar_modelo(modelo)?;
        Self::garantir_metodo(provedor, autenticacao)?;
        Ok(Self::Online {
            provedor,
            autenticacao,
            modelo,
        })
    }

    /// Modelo local, ja validado.
    pub fn local(modelo: &str) -> Result<Self, ErroEscolha> {
        Ok(Self::Local {
            modelo: validar_modelo(modelo)?,
        })
    }

    /// Recusa metodo que o servico nao oferece, antes de a tela abrir o
    /// navegador ou o campo de chave (#2089).
    fn garantir_metodo(provedor: Servico, autenticacao: MetodoOficial) -> Result<(), ErroEscolha> {
        provedor_online::garantir_metodo(provedor, autenticacao)
            .map_err(|_| ErroEscolha::MetodoNaoSuportadoServico)
    }

    /// O provedor que o `garraia config set-routing` entende, quando ha um.
    ///
    /// `None` e "a rota e do login": Garra Cloud, e ChatGPT quando o metodo e
    /// o navegador oficial — nos dois casos nao ha chave a gravar, e inventar
    /// `openrouter` sobrescreveria a rota real.
    pub fn provedor(&self) -> Option<Provedor> {
        match self {
            Backend::GarraCloud => None,
            Backend::Online { provedor, .. } => match provedor {
                Servico::ChatGpt => None,
                Servico::OpenAi => Some(Provedor::Openai),
                Servico::Claude => Some(Provedor::Anthropic),
                Servico::OpenRouter => Some(Provedor::Openrouter),
            },
            Backend::Local { .. } => Some(Provedor::Ollama),
        }
    }

    /// Identidade do backend sem o modelo: o que uma troca reabre como
    /// [`Mudanca::Provedor`]. Cloud e ChatGPT sao servicos diferentes mesmo
    /// quando nenhum dos dois tem rotulo no `set-routing`.
    fn eixo(&self) -> EixoBackend {
        match self {
            Backend::GarraCloud => EixoBackend::Cloud,
            Backend::Online {
                provedor,
                autenticacao,
                ..
            } => EixoBackend::Servico(*provedor, *autenticacao),
            Backend::Local { .. } => EixoBackend::Local,
        }
    }

    /// O modelo escolhido, quando o backend tem um.
    pub fn modelo(&self) -> Option<&str> {
        match self {
            Backend::GarraCloud => None,
            Backend::Online { modelo, .. } | Backend::Local { modelo } => Some(modelo),
        }
    }

    /// Confere de novo o que veio do disco.
    pub fn validar(&self) -> Result<(), ErroEscolha> {
        match self {
            Backend::GarraCloud => Ok(()),
            Backend::Online {
                provedor,
                autenticacao,
                modelo,
            } => {
                validar_modelo(modelo)?;
                Self::garantir_metodo(*provedor, *autenticacao)
            }
            Backend::Local { modelo } => validar_modelo(modelo).map(|_| ()),
        }
    }
}

/// Identidade comparavel de um [`Backend`], ignorando o modelo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EixoBackend {
    Cloud,
    Servico(Servico, MetodoOficial),
    Local,
}

fn validar_modelo(modelo: &str) -> Result<String, ErroEscolha> {
    let modelo = modelo.trim();
    if modelo.is_empty() {
        return Err(ErroEscolha::ModeloVazio);
    }
    if modelo.chars().count() > MODELO_MAX_CHARS {
        return Err(ErroEscolha::ModeloLongo);
    }
    Ok(modelo.to_string())
}

/// Canais que o assistente sabe configurar sem terminal. A mesma escolha do
/// wizard da CLI (`CHANNEL_SETUP_CHOICES`), incluindo a combinacao.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Canal {
    /// Nenhum canal externo; o chat do app funciona sozinho.
    Nenhum,
    /// Bot do Telegram criado no @BotFather.
    Telegram,
    /// WhatsApp por QR (aparelho conectado, cliente **nao oficial**).
    Whatsapp,
    /// Telegram agora e WhatsApp no fim.
    Ambos,
}

impl Canal {
    /// O canal tem alguma conexao externa?
    pub fn externo(self) -> bool {
        !matches!(self, Canal::Nenhum)
    }

    /// Inclui Telegram?
    pub fn telegram(self) -> bool {
        matches!(self, Canal::Telegram | Canal::Ambos)
    }

    /// Inclui WhatsApp?
    pub fn whatsapp(self) -> bool {
        matches!(self, Canal::Whatsapp | Canal::Ambos)
    }
}

/// Tudo o que o Setup decidiu, num unico documento versionado.
///
/// Ordem dos campos = ordem de comparacao de [`Escolhas::divergencias`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Escolhas {
    /// Versao do formato ([`VERSAO_ESCOLHAS`]).
    pub versao: u32,
    /// Instalar, atualizar ou reparar.
    pub intencao: Intencao,
    /// Idioma da interface e da persona (`agent.persona_lang`). Nao reabre
    /// etapa do Setup ([`Escolhas::divergencias`]), mas muda a revisao da
    /// configuracao ([`crate::setup::selo::revisao_das_escolhas`]): a prova de
    /// conversa coletada com outra persona deixa de valer.
    pub idioma: Idioma,
    /// Diretorios do programa, dados e modelos.
    pub destino: Destino,
    /// Inteligencia escolhida.
    pub backend: Backend,
    /// Nome e prompt opcional.
    pub identidade: Identidade,
    /// Canal externo.
    pub canal: Canal,
    /// Existe credencial do provedor gravada (o valor nunca entra aqui).
    pub credencial_provedor: bool,
    /// Existe credencial do canal gravada (o valor nunca entra aqui).
    pub credencial_canal: bool,
}

impl Escolhas {
    /// Escolhas novas e validas: idioma padrao, Garra Cloud, nome Garra, sem
    /// canal e sem credencial.
    pub fn nova(intencao: Intencao, destino: Destino) -> Self {
        Self {
            versao: VERSAO_ESCOLHAS,
            intencao,
            idioma: Idioma::default(),
            destino,
            backend: Backend::GarraCloud,
            identidade: Identidade::padrao(),
            canal: Canal::Nenhum,
            credencial_provedor: false,
            credencial_canal: false,
        }
    }

    /// Confere o documento inteiro (versao e campos aninhados).
    pub fn validar(&self) -> Result<(), ErroEscolha> {
        if self.versao != VERSAO_ESCOLHAS {
            return Err(ErroEscolha::VersaoIncompativel {
                encontrada: self.versao,
            });
        }
        self.destino.validar()?;
        self.backend.validar()?;
        self.identidade.validar()
    }

    /// As mudancas reais em relacao a `anterior`, em ordem fixa: diretorio,
    /// provedor, modelo, credencial do provedor, identidade, canal, credencial
    /// do canal. Idioma, versao e intencao nunca aparecem.
    pub fn divergencias(&self, anterior: &Self) -> Vec<Mudanca> {
        let mut mudancas = Vec::new();
        if self.destino != anterior.destino {
            mudancas.push(Mudanca::Diretorio);
        }
        if self.backend.eixo() != anterior.backend.eixo() {
            mudancas.push(Mudanca::Provedor);
        }
        if self.backend.modelo() != anterior.backend.modelo() {
            mudancas.push(Mudanca::Modelo);
        }
        if self.credencial_provedor != anterior.credencial_provedor {
            mudancas.push(Mudanca::CredencialDoProvedor);
        }
        // Consumir o pedido de restaurar ([`Escolhas::consumir_restauracao_do_prompt`])
        // nao e escolha nova do usuario: so ligar o pedido conta.
        if self.identidade.nome != anterior.identidade.nome
            || self.identidade.prompt != anterior.identidade.prompt
            || (self.identidade.prompt_padrao && !anterior.identidade.prompt_padrao)
        {
            mudancas.push(Mudanca::Identidade);
        }
        if self.canal != anterior.canal {
            mudancas.push(Mudanca::Canal);
        }
        if self.credencial_canal != anterior.credencial_canal {
            mudancas.push(Mudanca::CredencialDoCanal);
        }
        mudancas
    }

    /// Aplica as divergencias ao [`Setup`], reabrindo cada etapa afetada (e os
    /// dependentes) uma unica vez. Devolve as etapas que perderam estado, na
    /// ordem em que foram reabertas.
    pub fn aplicar(&self, anterior: &Self, setup: &mut Setup) -> Vec<Etapa> {
        let mut reabertas = Vec::new();
        for mudanca in self.divergencias(anterior) {
            for etapa in setup.invalidar(mudanca) {
                if !reabertas.contains(&etapa) {
                    reabertas.push(etapa);
                }
            }
        }
        reabertas
    }

    /// O que estas escolhas determinam no `config.yml` efetivo, num tipo que a
    /// CLI e a casca Tauri podem gravar sem reinterpretar o contrato.
    ///
    /// E so a **decisao**: o provedor no rotulo que o `garraia config
    /// set-routing` grava (`llm.<rotulo>` / `agent.default_provider`), o
    /// modelo, o codigo BCP-47 da persona e o prompt opcional. Segredos e
    /// canais continuam fora: `credencial_*` e presenca, e o fluxo de cada
    /// canal e o dono da sessao/token.
    ///
    /// `GarraCloud` devolve `provedor: None` — o login dele e que instala a
    /// rota. Inventar `openrouter` aqui faria o Setup sobrescrever a config
    /// real da nuvem sem credencial nenhuma.
    pub fn config_efetiva(&self) -> ConfigEfetiva {
        ConfigEfetiva {
            provedor: self.backend.provedor().map(Provedor::como_cli),
            modelo: self.backend.modelo().map(str::to_string),
            idioma: self.idioma.codigo(),
            prompt: self.identidade.prompt_efetivo(),
        }
    }

    /// Marca o pedido de restaurar o prompt padrao como atendido. Devolve
    /// `true` quando havia pedido.
    ///
    /// Restaurar e acao de uma vez so (#2086): depois que quem grava o
    /// `config.yml` apagou o prompt, o pedido sai do documento, senao toda
    /// escrita seguinte apagaria de novo um prompt definido depois — o
    /// upgrade sobrescrevendo o prompt existente, que o S03 proibe.
    pub fn consumir_restauracao_do_prompt(&mut self) -> bool {
        std::mem::replace(&mut self.identidade.prompt_padrao, false)
    }

    /// Escolhas iniciais derivadas do `onboarding.json` legado.
    ///
    /// O onboarding antigo so guarda `concluido` e o `Modo` do WhatsApp: nao ha
    /// idioma, destino, backend, nome nem prompt nele. A migracao preserva
    /// exatamente o que o arquivo prova — o canal WhatsApp, quando o pareamento
    /// concluiu, e a presenca da sessao que o proprio onboarding salvou — e
    /// deixa o resto nos defaults de [`Escolhas::nova`]. Nada e apagado: o
    /// chamador usa isto somente quando ainda nao existe `setup-escolhas.json`,
    /// e o `onboarding.json` continua no disco.
    ///
    /// O sentido de leitura e de mao unica: `onboarding.json` nunca e
    /// reescrito por esta funcao.
    pub fn do_onboarding(
        persistido: &OnboardingPersistido,
        intencao: Intencao,
        destino: Destino,
    ) -> Self {
        let mut escolhas = Self::nova(intencao, destino);
        // Modo escolhido sem pareamento concluido nao autoriza dizer que o
        // canal esta configurado: o QR nao foi lido, nao ha sessao.
        if persistido.concluido && persistido.modo.is_some() {
            escolhas.canal = Canal::Whatsapp;
            escolhas.credencial_canal = true;
        }
        escolhas
    }
}

/// O que as escolhas determinam no `config.yml` efetivo.
///
/// Tipo de dado puro, sem dependencia do schema de config: quem grava (CLI ou
/// casca Tauri) traduz estes campos para `agent.default_provider`,
/// `llm.<provedor>.model`, `agent.persona_lang` e `agent.system_prompt` sem
/// redecidir nada. `provedor == None` significa "a rota e do login/do fluxo",
/// nao "apague a rota"; o prompt so e apagado com
/// [`PromptEfetivo::RestaurarPadrao`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigEfetiva {
    /// Rotulo do provedor no `llm:` (`openrouter`/`ollama`/`openai`/
    /// `anthropic`), quando a escolha tem um — o mesmo que
    /// `garraia config set-routing` entende.
    pub provedor: Option<&'static str>,
    /// Modelo escolhido, quando a escolha tem um.
    pub modelo: Option<String>,
    /// Codigo BCP-47 da persona (`pt-BR`, `en`, `es`, `fr`).
    pub idioma: &'static str,
    /// O que fazer com o prompt de sistema.
    pub prompt: PromptEfetivo,
}

/// O caminho do documento de escolhas dentro de `config_dir`.
pub fn arquivo_escolhas(config_dir: &Path) -> PathBuf {
    config_dir.join(ARQUIVO_ESCOLHAS)
}

/// Grava as escolhas em `config_dir` com a mesma troca atomica do checkpoint.
///
/// Valida antes de escrever: um documento invalido nunca chega ao disco, e o
/// arquivo anterior fica intacto.
pub fn gravar_escolhas(config_dir: &Path, escolhas: &Escolhas) -> Result<(), ErroEscolhasDisco> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    gravar_escolhas_com(config_dir, escolhas, nanos)
}

fn gravar_escolhas_com(
    config_dir: &Path,
    escolhas: &Escolhas,
    nanos: u128,
) -> Result<(), ErroEscolhasDisco> {
    escolhas.validar()?;
    let bytes = serde_json::to_vec_pretty(escolhas)?;
    super::gravar_bytes_atomico(config_dir, ARQUIVO_ESCOLHAS, &bytes, nanos)?;
    Ok(())
}

/// Falha ao gravar as escolhas e invalidar a evidencia do checkpoint.
#[derive(Debug, thiserror::Error)]
pub enum ErroEscolhasInvalidacao {
    /// Escolhas recusadas pelo contrato ou nao gravadas.
    #[error(transparent)]
    Escolhas(#[from] ErroEscolhasDisco),
    /// Checkpoint recusado ou nao gravado.
    #[error("checkpoint do setup: {0}")]
    Checkpoint(#[from] super::ErroCheckpoint),
}

/// Grava as escolhas e derruba a evidencia que elas invalidaram (#2084).
///
/// E o caminho da casca quando a pessoa muda uma escolha: `gravar_escolhas`
/// sozinho deixava o checkpoint afirmando `validado` — e o `concluido` — para
/// uma configuracao que nao e mais a escolhida, contra o criterio de que
/// mudanca de configuracao invalida a evidencia afetada. As etapas reabertas
/// sao as de [`Escolhas::aplicar`]: a afetada e quem depende dela.
///
/// Ordem conservadora: o checkpoint e gravado **antes** das escolhas. Se a
/// gravacao das escolhas falhar depois, o pior desfecho e reabrir etapas que
/// continuavam validas (a pessoa refaz); o inverso manteria evidencia valida
/// para escolhas que mudaram.
///
/// Checkpoint ausente, ilegivel ou de outra versao nao afirma nada validado
/// (mesma leitura de `gravar_checkpoint_da_tela`): so grava as escolhas.
/// Escolhas anteriores ilegiveis nao permitem saber o que mudou: todas as
/// mudancas sao aplicadas, em vez de aceitar que nada mudou.
pub fn gravar_escolhas_invalidando(
    config_dir: &Path,
    novas: &Escolhas,
) -> Result<Vec<Etapa>, ErroEscolhasInvalidacao> {
    const MUDANCAS: [Mudanca; 7] = [
        Mudanca::Diretorio,
        Mudanca::Provedor,
        Mudanca::Modelo,
        Mudanca::CredencialDoProvedor,
        Mudanca::Identidade,
        Mudanca::Canal,
        Mudanca::CredencialDoCanal,
    ];
    novas.validar().map_err(ErroEscolhasDisco::Invalido)?;
    let (anterior, anterior_ilegivel) = match ler_escolhas(config_dir) {
        Ok(e) => (e, false),
        Err(_) => (None, true),
    };
    let mut reabertas = Vec::new();
    if let Some(cp) = super::ler_checkpoint(config_dir).ok().flatten()
        && let Ok(mut setup) = Setup::retomar(cp)
    {
        reabertas = if anterior_ilegivel {
            let mut vistas = Vec::new();
            for m in MUDANCAS {
                for e in setup.invalidar(m) {
                    if !vistas.contains(&e) {
                        vistas.push(e);
                    }
                }
            }
            vistas
        } else {
            match &anterior {
                Some(anterior) => novas.aplicar(anterior, &mut setup),
                None => Vec::new(),
            }
        };
        if !reabertas.is_empty() {
            super::gravar_checkpoint(config_dir, &setup.checkpoint())?;
        }
    }
    gravar_escolhas(config_dir, novas)?;
    Ok(reabertas)
}

/// Le as escolhas de `config_dir`. `Ok(None)` quando ainda nao existem (a casca
/// entao decide migrar do `onboarding.json` com [`Escolhas::do_onboarding`]).
///
/// Arquivo ilegivel, com campo desconhecido, de outra versao ou com destino
/// invalido e erro: a casca pede correcao em vez de adivinhar.
pub fn ler_escolhas(config_dir: &Path) -> Result<Option<Escolhas>, ErroEscolhasDisco> {
    let bytes = match std::fs::read(arquivo_escolhas(config_dir)) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let escolhas: Escolhas = serde_json::from_slice(&bytes)?;
    escolhas.validar()?;
    Ok(Some(escolhas))
}
