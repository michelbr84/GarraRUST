//! Onde cada canal executa no contrato do Garra Cloud (#2090, S07).
//!
//! O contrato público cliente/Cloud declara, por canal, se ele executa no
//! serviço (`cloud`) ou na instalação (`local`). Este módulo lê essa declaração
//! e monta o plano do que precisa existir localmente — sem adivinhar destino
//! nem instalar componente que a inferência remota torna dispensável.
//!
//! # Regras
//!
//! * Canal habilitado sem destino declarado é [`ErroCanais::SemDestino`]:
//!   presumir `local` instalaria componentes dispensáveis; presumir `cloud`
//!   mandaria mensagem para um lugar que o serviço não confirmou.
//! * Em modo Cloud a inferência é do serviço: [`ComponenteLocal::ModeloLocal`]
//!   nunca entra no plano, mesmo quando um canal executa localmente (aí o que
//!   falta é o adaptador/gateway local do canal, não um modelo).
//! * O formato do contrato é fechado: campo extra, `onde` desconhecido ou
//!   versão diferente são recusa nomeada, nunca leitura parcial.

use serde::{Deserialize, Serialize};

use super::nuvem::CONTRATO;

/// Onde um canal executa quando o Setup está conectado ao Garra Cloud.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OndeExecuta {
    /// Na instalação local (adaptador/gateway do canal nesta máquina).
    Local,
    /// No serviço Garra Cloud.
    Cloud,
}

/// Uma linha do contrato: canal e onde ele executa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DestinoDoCanal {
    pub canal: String,
    pub onde: OndeExecuta,
}

/// Componente que a instalação local precisaria ter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ComponenteLocal {
    /// Runtime/adaptador local para os canais que executam na máquina.
    GatewayLocal,
    /// Modelo de inferência local. Em modo Cloud nunca é necessário.
    ModeloLocal,
}

/// Falhas ao ler ou aplicar a declaração de canais do contrato.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ErroCanais {
    #[error("contrato de canais com formato invalido")]
    FormatoInvalido,
    #[error("contrato de canais incompativel: servico respondeu {servico}")]
    ContratoIncompativel { servico: u32 },
    #[error("canal com identificador invalido")]
    CanalInvalido,
    #[error("canal declarado mais de uma vez no contrato")]
    CanalDuplicado,
    #[error("canal habilitado sem destino declarado no contrato")]
    SemDestino,
}

/// Plano derivado para os canais que o usuário habilitou.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanoDeCanais {
    execucao: Vec<(String, OndeExecuta)>,
    componentes: Vec<ComponenteLocal>,
}

impl PlanoDeCanais {
    /// Destino de cada canal habilitado, na ordem em que foram pedidos.
    pub fn execucao(&self) -> &[(String, OndeExecuta)] {
        &self.execucao
    }

    /// Onde um canal habilitado executa; `None` se ele não está no plano.
    pub fn onde(&self, canal: &str) -> Option<OndeExecuta> {
        let id = canal.trim();
        self.execucao
            .iter()
            .find(|(c, _)| c == id)
            .map(|(_, onde)| *onde)
    }

    /// Componentes locais que precisam existir para este plano.
    pub fn componentes_locais(&self) -> &[ComponenteLocal] {
        &self.componentes
    }

    pub fn precisa(&self, componente: ComponenteLocal) -> bool {
        self.componentes.contains(&componente)
    }
}

/// Identificador de canal: não vazio, ASCII, sem espaço/controle nem
/// metacaracteres. É chave de contrato, não texto livre.
fn id_valido(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    contrato: u32,
    canais: Vec<Entrada>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entrada {
    canal: String,
    onde: OndeExecuta,
}

/// Lê o contrato de canais do serviço.
///
/// Formato fechado: `{"contrato": N, "canais": [{"canal": "...", "onde":
/// "local"|"cloud"}]}`. Versão diferente da que este cliente fala é recusa
/// nomeada ([`ErroCanais::ContratoIncompativel`]).
pub fn ler_contrato(texto: &str) -> Result<Vec<DestinoDoCanal>, ErroCanais> {
    let envelope: Envelope =
        serde_json::from_str(texto).map_err(|_| ErroCanais::FormatoInvalido)?;
    if envelope.contrato != CONTRATO {
        return Err(ErroCanais::ContratoIncompativel {
            servico: envelope.contrato,
        });
    }
    Ok(envelope
        .canais
        .into_iter()
        .map(|e| DestinoDoCanal {
            canal: e.canal,
            onde: e.onde,
        })
        .collect())
}

/// Monta o plano dos canais habilitados a partir da declaração do contrato.
///
/// Canais declarados que o usuário não habilitou não entram no plano. Todo
/// canal habilitado precisa de destino declarado.
pub fn planejar(
    habilitados: &[String],
    declarado: &[DestinoDoCanal],
) -> Result<PlanoDeCanais, ErroCanais> {
    let mut destinos: Vec<(String, OndeExecuta)> = Vec::with_capacity(declarado.len());
    for destino in declarado {
        let id = destino.canal.trim();
        if !id_valido(id) {
            return Err(ErroCanais::CanalInvalido);
        }
        if destinos.iter().any(|(c, _)| c == id) {
            return Err(ErroCanais::CanalDuplicado);
        }
        destinos.push((id.to_string(), destino.onde));
    }

    let mut execucao: Vec<(String, OndeExecuta)> = Vec::with_capacity(habilitados.len());
    for pedido in habilitados {
        let id = pedido.trim();
        if !id_valido(id) {
            return Err(ErroCanais::CanalInvalido);
        }
        if execucao.iter().any(|(c, _)| c == id) {
            continue;
        }
        let onde = destinos
            .iter()
            .find(|(c, _)| c == id)
            .map(|(_, onde)| *onde)
            .ok_or(ErroCanais::SemDestino)?;
        execucao.push((id.to_string(), onde));
    }

    let mut componentes = Vec::new();
    if execucao.iter().any(|(_, onde)| *onde == OndeExecuta::Local) {
        componentes.push(ComponenteLocal::GatewayLocal);
    }
    // Inferência é do serviço em modo Cloud: ModeloLocal nunca entra.

    Ok(PlanoDeCanais {
        execucao,
        componentes,
    })
}
