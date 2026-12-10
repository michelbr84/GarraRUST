//! Catálogo de modelos do provedor consultado (#2089, S06).
//!
//! O HTTP é da casca; aqui só mora o que pode ser oferecido. Regras travadas
//! por teste:
//!
//! * o catálogo carrega o **provedor consultado**, nunca um rótulo inferido do
//!   id (OpenRouter agrega modelos de outros provedores);
//! * capacidade que o envelope não anuncia não é inventada (sem Visão por
//!   suposição);
//! * preço ausente/inválido fica `None` — nunca `0`, que na interface viraria
//!   "grátis";
//! * resposta recusada não vira catálogo vazio silencioso;
//! * busca não esconde o que está indisponível nem devolve tudo quando o termo
//!   não casa;
//! * a escolha exige id exato deste catálogo e modelo disponível.

use serde::Deserialize;

use super::provedor_online::Provedor;

/// Capacidade anunciada pelo provedor para o modelo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Capacidade {
    Texto,
    Visao,
    Ferramentas,
}

/// Preço por milhão de tokens, na moeda que o provedor publica (USD).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Preco {
    pub entrada_por_milhao: f64,
    pub saida_por_milhao: f64,
}

/// Uma entrada do catálogo como o provedor a publicou.
#[derive(Debug, Clone, PartialEq)]
pub struct ModeloCatalogo {
    pub id: String,
    pub provedor: Provedor,
    pub capacidades: Vec<Capacidade>,
    pub preco: Option<Preco>,
    pub disponivel: bool,
}

/// Por que o catálogo não pôde ser oferecido ou usado.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ErroCatalogo {
    /// O provedor respondeu recusando (401/403/429/5xx): não há catálogo.
    #[error("o provedor recusou o catalogo (HTTP {0})")]
    Resposta(u16),
    /// Corpo que não é o envelope esperado.
    #[error("envelope de catalogo invalido")]
    EnvelopeInvalido,
    /// O id escolhido não existe neste catálogo.
    #[error("modelo fora do catalogo do provedor: {0}")]
    ForaDoCatalogo(String),
    /// O id existe, mas o provedor o marca como não disponível.
    #[error("modelo indisponivel neste provedor: {0}")]
    Indisponivel(String),
}

#[derive(Deserialize)]
struct Envelope {
    data: Vec<Item>,
}

#[derive(Deserialize)]
struct Item {
    id: String,
    #[serde(default)]
    pricing: Option<PrecoBruto>,
    #[serde(default)]
    architecture: Option<Arquitetura>,
}

#[derive(Deserialize)]
struct PrecoBruto {
    #[serde(default)]
    prompt: Option<String>,
    #[serde(default)]
    completion: Option<String>,
}

#[derive(Deserialize)]
struct Arquitetura {
    #[serde(default)]
    input_modalities: Option<Vec<String>>,
}

/// Interpreta o envelope do provedor consultado.
///
/// OpenAI/Anthropic publicam `data[].id`; OpenRouter acrescenta `pricing` (por
/// token, em string) e `architecture.input_modalities`.
pub fn interpretar(
    provedor: Provedor,
    status: u16,
    corpo: &str,
) -> Result<Vec<ModeloCatalogo>, ErroCatalogo> {
    if !(200..300).contains(&status) {
        return Err(ErroCatalogo::Resposta(status));
    }
    let envelope: Envelope =
        serde_json::from_str(corpo).map_err(|_| ErroCatalogo::EnvelopeInvalido)?;

    let modelos = envelope
        .data
        .into_iter()
        .filter_map(|item| {
            let id = item.id.trim().to_owned();
            if id.is_empty() {
                return None;
            }
            let mut capacidades = vec![Capacidade::Texto];
            if item
                .architecture
                .as_ref()
                .and_then(|a| a.input_modalities.as_ref())
                .is_some_and(|m| m.iter().any(|x| x.eq_ignore_ascii_case("image")))
            {
                capacidades.push(Capacidade::Visao);
            }
            Some(ModeloCatalogo {
                id,
                provedor,
                capacidades,
                preco: item.pricing.as_ref().and_then(preco_por_milhao),
                disponivel: true,
            })
        })
        .collect();

    Ok(modelos)
}

/// Converte o preço por token publicado pelo provedor em preço por milhão.
///
/// Qualquer valor ausente, inválido, não finito ou negativo é `None`: preço que
/// não veio do provedor não pode aparecer como zero na interface.
fn preco_por_milhao(bruto: &PrecoBruto) -> Option<Preco> {
    let entrada = bruto.prompt.as_deref().and_then(taxa_valida)?;
    let saida = bruto.completion.as_deref().and_then(taxa_valida)?;
    Some(Preco {
        entrada_por_milhao: entrada * 1_000_000.0,
        saida_por_milhao: saida * 1_000_000.0,
    })
}

fn taxa_valida(texto: &str) -> Option<f64> {
    let v: f64 = texto.trim().parse().ok()?;
    (v.is_finite() && v >= 0.0).then_some(v)
}

/// Modelos que a interface pode oferecer para um termo de busca.
///
/// Termo vazio oferece tudo o que está disponível; termo sem correspondência
/// devolve vazio (nunca o catálogo inteiro). Comparação sem caixa.
pub fn buscar<'a>(modelos: &'a [ModeloCatalogo], termo: &str) -> Vec<&'a ModeloCatalogo> {
    let termo = termo.trim().to_lowercase();
    modelos
        .iter()
        .filter(|m| m.disponivel)
        .filter(|m| termo.is_empty() || m.id.to_lowercase().contains(&termo))
        .collect()
}

/// O modelo efetivamente escolhido, exigindo id exato deste catálogo.
///
/// Id de outro provedor, id desconhecido ou modelo que o provedor marcou como
/// indisponível não podem virar "escolha válida" por aproximação.
pub fn escolher<'a>(
    modelos: &'a [ModeloCatalogo],
    id: &str,
) -> Result<&'a ModeloCatalogo, ErroCatalogo> {
    let id = id.trim();
    let achado = modelos
        .iter()
        .find(|m| m.id == id)
        .ok_or_else(|| ErroCatalogo::ForaDoCatalogo(id.to_owned()))?;
    if !achado.disponivel {
        return Err(ErroCatalogo::Indisponivel(id.to_owned()));
    }
    Ok(achado)
}
