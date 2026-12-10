//! Adaptador Ollama: instalar/iniciar, baixar modelo e provar resposta real
//! (#2088, S05).
//!
//! O processo, o servidor HTTP e o download são da casca. Este módulo decide
//! **o que fazer** a partir do estado já observado e interpreta o que o
//! runtime devolve — o mesmo padrão puro dos irmãos [`super::download`] e
//! [`super::hardware`].
//!
//! Regras que os testes travam:
//!
//! * modelo íntegro já presente **não** é baixado outra vez (upgrade preserva);
//! * servidor com esquema divergente é recusado antes de qualquer escrita;
//! * pull só está concluído com `success`; stream interrompido é retomável;
//! * resposta só é aceita vinda do modelo pedido, com conteúdo não vazio —
//!   `200` com HTML (host estático) não é sucesso;
//! * falha de memória/suporte sugere alternativas explícitas e **não** troca a
//!   modalidade sozinha.

use std::collections::BTreeMap;

use serde::Deserialize;
use thiserror::Error;

/// Sistema operacional observado pela casca.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sistema {
    Linux,
    MacOs,
    Windows,
}

/// Como o runtime oficial é instalado em cada sistema.
///
/// Os comandos concretos ficam na casca; aqui vai só o método documentado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MetodoInstalacao {
    /// Script oficial do site (Linux).
    ScriptOficial,
    /// Pacote `winget` oficial (Windows).
    Winget,
    /// Aplicativo oficial baixado pelo usuário (macOS); sem instalação silenciosa.
    AplicativoOficial,
}

/// Um passo do plano; a casca executa na ordem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Passo {
    Instalar {
        metodo: MetodoInstalacao,
        requer_admin: bool,
    },
    Iniciar,
    Baixar {
        modelo: String,
    },
    Verificar {
        modelo: String,
    },
}

/// Estado do servidor Ollama observado pela sonda da casca.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EstadoServidor {
    /// Binário não encontrado.
    Ausente,
    /// Binário presente, sem processo/porta respondendo.
    InstaladoParado,
    /// Servidor respondendo em `/api/tags`.
    Rodando {
        versao: Option<String>,
        modelos: Vec<String>,
    },
    /// Algo responde na porta, mas não é compatível com o fluxo suportado.
    Incompativel { detalhe: String },
}

/// Falhas do adaptador.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ErroOllama {
    /// Nome de modelo vazio.
    #[error("modelo invalido")]
    ModeloInvalido,
    /// Servidor presente mas fora do esquema suportado.
    #[error("servidor incompativel: {detalhe}")]
    ServidorIncompativel { detalhe: String },
    /// O pull terminou com erro do servidor.
    #[error("pull falhou: {motivo}")]
    PullFalhou { motivo: String },
    /// Linha NDJSON que não é JSON.
    #[error("linha NDJSON invalida")]
    LinhaInvalida,
}

/// Decide o caminho até a **resposta real**, a partir do estado observado.
///
/// O último passo é sempre [`Passo::Verificar`]: instalar, iniciar ou baixar
/// nunca contam como entrega.
pub fn planejar(
    sistema: Sistema,
    estado: &EstadoServidor,
    modelo: &str,
) -> Result<Vec<Passo>, ErroOllama> {
    let modelo = modelo.trim();
    if modelo.is_empty() {
        return Err(ErroOllama::ModeloInvalido);
    }
    let modelo = modelo.to_owned();
    let verificar = Passo::Verificar {
        modelo: modelo.clone(),
    };
    let baixar = Passo::Baixar {
        modelo: modelo.clone(),
    };

    let passos = match estado {
        EstadoServidor::Incompativel { detalhe } => {
            return Err(ErroOllama::ServidorIncompativel {
                detalhe: detalhe.clone(),
            });
        }
        EstadoServidor::Rodando { modelos, .. } => {
            if modelos.iter().any(|m| mesmo_modelo(m, &modelo)) {
                // Upgrade: modelo íntegro já baixado não é baixado de novo.
                return Ok(vec![verificar]);
            }
            vec![baixar, verificar]
        }
        EstadoServidor::InstaladoParado => vec![Passo::Iniciar, baixar, verificar],
        EstadoServidor::Ausente => {
            let (metodo, requer_admin) = match sistema {
                Sistema::Linux => (MetodoInstalacao::ScriptOficial, true),
                Sistema::Windows => (MetodoInstalacao::Winget, false),
                Sistema::MacOs => (MetodoInstalacao::AplicativoOficial, false),
            };
            vec![
                Passo::Instalar {
                    metodo,
                    requer_admin,
                },
                Passo::Iniciar,
                baixar,
                verificar,
            ]
        }
    };
    // `verificar` é o último passo de todos os braços acima, por construção.
    Ok(passos)
}

/// Nome de modelo na forma que o Ollama compara: sem caixa e com a tag
/// implícita `:latest` (`/api/tags` devolve sempre o nome com tag).
fn nome_canonico(modelo: &str) -> String {
    let m = modelo.trim().to_ascii_lowercase();
    let ultimo = m.rsplit('/').next().unwrap_or(&m);
    if ultimo.contains(':') {
        m
    } else {
        format!("{m}:latest")
    }
}

fn mesmo_modelo(a: &str, b: &str) -> bool {
    nome_canonico(a) == nome_canonico(b)
}

/// Estado do pull segundo as linhas NDJSON do `ollama pull`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EstadoPull {
    Baixando,
    Completo,
    Falhou,
    Interrompido,
}

#[derive(Debug, Deserialize)]
struct LinhaPull {
    status: Option<String>,
    digest: Option<String>,
    total: Option<u64>,
    completed: Option<u64>,
    error: Option<String>,
}

/// Progresso de um pull, com camadas somadas e interrupção retomável.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pull {
    estado: EstadoPull,
    /// digest → (completado, total)
    camadas: BTreeMap<String, (u64, u64)>,
    erro: Option<String>,
}

impl Pull {
    /// Pull recém-aberto.
    pub fn novo() -> Self {
        Self {
            estado: EstadoPull::Baixando,
            camadas: BTreeMap::new(),
            erro: None,
        }
    }

    /// Consome uma linha NDJSON do stream do pull.
    ///
    /// Linha em branco é ignorada: quem divide o corpo por `\n` sempre
    /// recebe um último pedaço vazio. Depois de `success` o pull está
    /// concluído e nenhuma linha tardia muda isso.
    pub fn alimentar(&mut self, linha: &str) -> Result<(), ErroOllama> {
        if linha.trim().is_empty() || self.estado == EstadoPull::Completo {
            return Ok(());
        }
        let l: LinhaPull = serde_json::from_str(linha).map_err(|_| ErroOllama::LinhaInvalida)?;

        if let Some(motivo) = l.error {
            self.estado = EstadoPull::Falhou;
            self.erro = Some(motivo.clone());
            return Err(ErroOllama::PullFalhou { motivo });
        }
        if self.estado == EstadoPull::Falhou {
            // Falha é pegajosa: linhas tardias não apagam o motivo.
            return Ok(());
        }
        if l.status.as_deref() == Some("success") {
            self.estado = EstadoPull::Completo;
            return Ok(());
        }
        if let Some(total) = l.total {
            // A camada entra no denominador assim que é anunciada (a primeira
            // linha traz só `total`); linha sem `completed` mantém o que já
            // foi visto em vez de zerar.
            let chave = l.digest.unwrap_or_else(|| "__camada__".to_owned());
            let visto = self.camadas.get(&chave).map_or(0, |(c, _)| *c);
            let completed = l.completed.unwrap_or(visto);
            self.camadas.insert(chave, (completed.min(total), total));
        }
        Ok(())
    }

    /// Fecha o stream: sem `success`, o pull ficou incompleto (retomável).
    pub fn finalizar(&mut self) {
        if self.estado == EstadoPull::Baixando {
            self.estado = EstadoPull::Interrompido;
        }
    }

    /// Percentual agregado; `None` enquanto nenhuma camada informou tamanho.
    pub fn percentual(&self) -> Option<u8> {
        if self.estado == EstadoPull::Completo {
            return Some(100);
        }
        // u128: a soma de totais vindos do servidor não estoura nem trunca.
        let total: u128 = self.camadas.values().map(|(_, t)| u128::from(*t)).sum();
        if total == 0 {
            return None;
        }
        let feito: u128 = self.camadas.values().map(|(c, _)| u128::from(*c)).sum();
        Some((feito.saturating_mul(100) / total).min(100) as u8)
    }

    /// Reabre um pull falho/interrompido mantendo as camadas já medidas.
    pub fn retomar(&mut self) {
        if self.estado == EstadoPull::Falhou || self.estado == EstadoPull::Interrompido {
            self.estado = EstadoPull::Baixando;
            self.erro = None;
        }
    }

    /// Estado atual.
    pub fn estado(&self) -> EstadoPull {
        self.estado
    }

    /// Só `success` conclui.
    pub fn concluido(&self) -> bool {
        self.estado == EstadoPull::Completo
    }

    /// Falha ou interrupção preservam o parcial para nova tentativa.
    pub fn retomavel(&self) -> bool {
        matches!(self.estado, EstadoPull::Falhou | EstadoPull::Interrompido)
    }

    /// Motivo do erro do servidor, se houve.
    pub fn erro(&self) -> Option<&str> {
        self.erro.as_deref()
    }
}

/// Resposta que provou o modelo e o conteúdo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RespostaVerificada {
    pub modelo: String,
    pub conteudo: String,
}

/// Por que a inferência não validou.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FalhaInferencia {
    /// Memória insuficiente para o modelo escolhido.
    Memoria,
    /// O servidor não tem o modelo.
    ModeloAusente,
    /// O servidor respondeu por outro modelo.
    ModeloTrocado,
    /// `200` com `message.content` vazio.
    RespostaVazia,
    /// Resposta fora do esquema (inclusive HTML com status 200).
    Servidor,
}

/// Alternativa oferecida ao usuário — nunca aplicada sozinha.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Alternativa {
    ModeloMenor,
    Cpu,
    Online,
}

#[derive(Debug, Deserialize)]
struct ChatEnvelope {
    model: Option<String>,
    message: Option<MensagemChat>,
    error: Option<String>,
}

#[derive(Debug, Deserialize)]
struct MensagemChat {
    content: Option<String>,
}

/// Valida `POST /api/chat` contra o modelo pedido.
///
/// A requisição precisa ir com `"stream": false`: o padrão do Ollama é
/// responder em NDJSON de várias linhas, que aqui não é um envelope e sai
/// como [`FalhaInferencia::Servidor`].
///
/// Status diferente de 200 continua sendo lido: o corpo do Ollama traz o
/// motivo (`memory`, `not found`), que vira uma falha classificada.
pub fn verificar_resposta(
    modelo_pedido: &str,
    status: u16,
    corpo: &str,
) -> Result<RespostaVerificada, FalhaInferencia> {
    let envelope: ChatEnvelope =
        serde_json::from_str(corpo).map_err(|_| FalhaInferencia::Servidor)?;

    // O campo `error` é lido mesmo com 200: o motivo vale mais que o status.
    if status != 200 || envelope.error.is_some() {
        let texto = envelope.error.unwrap_or_default().to_ascii_lowercase();
        if texto.contains("memory") {
            return Err(FalhaInferencia::Memoria);
        }
        if texto.contains("not found") || texto.contains("does not exist") {
            return Err(FalhaInferencia::ModeloAusente);
        }
        return Err(FalhaInferencia::Servidor);
    }

    let modelo = envelope
        .model
        .map(|m| m.trim().to_owned())
        .filter(|m| !m.is_empty())
        .ok_or(FalhaInferencia::Servidor)?;
    // Sem `message` não é o esquema do Ollama: é servidor, não resposta vazia.
    let mensagem = envelope.message.ok_or(FalhaInferencia::Servidor)?;
    if !mesmo_modelo(&modelo, modelo_pedido) {
        return Err(FalhaInferencia::ModeloTrocado);
    }
    let conteudo = mensagem
        .content
        .map(|c| c.trim().to_owned())
        .filter(|c| !c.is_empty())
        .ok_or(FalhaInferencia::RespostaVazia)?;
    Ok(RespostaVerificada { modelo, conteudo })
}

/// Alternativas para o usuário escolher depois de uma falha.
pub fn alternativas(falha: FalhaInferencia) -> Vec<Alternativa> {
    match falha {
        FalhaInferencia::Memoria => vec![
            Alternativa::ModeloMenor,
            Alternativa::Cpu,
            Alternativa::Online,
        ],
        FalhaInferencia::ModeloAusente | FalhaInferencia::RespostaVazia => {
            vec![Alternativa::ModeloMenor]
        }
        FalhaInferencia::ModeloTrocado => vec![Alternativa::ModeloMenor, Alternativa::Online],
        FalhaInferencia::Servidor => vec![Alternativa::Online],
    }
}
