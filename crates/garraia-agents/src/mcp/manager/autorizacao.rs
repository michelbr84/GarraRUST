//! Politica de autorizacao do `McpManager`: categorias de servidor MCP,
//! atestado do destino e concessao de delegacao por chamada
//! (`crate::delegacao`). Separado de `manager.rs` so por tamanho: e um
//! segundo bloco `impl` do mesmo tipo.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use tracing::{info, warn};

use super::{
    AutorizacaoDoServidor, ConnectionParams, McpManager, McpToolInfo, PoliticaDeDelegacao,
    is_tool_allowed,
};

impl McpManager {
    /// Define a politica de autorizacao deste manager: o nivel da superficie,
    /// o que o operador declarou para cada servidor (os ausentes sao
    /// desconhecidos) e a chave da instalacao. Chamado uma vez pelo dono do
    /// processo, antes de registrar tools.
    pub fn definir_politica_de_delegacao(
        &self,
        superficie: crate::delegacao::NivelDeAcesso,
        declarados: HashMap<String, crate::delegacao::DeclaracaoDoServidor>,
        chave: Option<Vec<u8>>,
    ) {
        if let Ok(mut p) = self.politica_de_delegacao.write() {
            *p = Some(PoliticaDeDelegacao {
                superficie,
                declarados,
                chave,
            });
        }
    }

    /// Ha politica de autorizacao neste manager?
    pub fn tem_politica_de_delegacao(&self) -> bool {
        self.politica_de_delegacao
            .read()
            .map(|p| p.is_some())
            .unwrap_or(true)
    }

    fn chave_de_delegacao(&self) -> Option<Vec<u8>> {
        self.politica_de_delegacao
            .read()
            .ok()?
            .as_ref()?
            .chave
            .clone()
    }

    /// Pede ao servidor a prova de que ele aplica concessoes e guarda o que
    /// ele atestou (nivel, identidade, versao). `None` = nao tem a tool de
    /// atestado, nao respondeu, ou a resposta nao confere com a chave.
    async fn atestar(self: &Arc<Self>, name: &str) -> Option<crate::delegacao::Atestado> {
        use crate::delegacao::{TOOL_DE_ATESTADO, confere_atestado};
        use rmcp::model::{CallToolRequestParams, CallToolResponse, ContentBlock};
        let chave = self.chave_de_delegacao()?;
        {
            let conns = self.connections.read().await;
            let conn = conns.get(name)?;
            if !conn.tools.iter().any(|t| t.name == TOOL_DE_ATESTADO) {
                return None;
            }
        }
        let nonce = uuid::Uuid::new_v4().simple().to_string();
        let mut argumentos = serde_json::Map::new();
        argumentos.insert("nonce".into(), serde_json::Value::String(nonce.clone()));
        let params = CallToolRequestParams::new(TOOL_DE_ATESTADO).with_arguments(argumentos);
        let peer = self.peer_for(name).await?;
        let resposta = tokio::time::timeout(Duration::from_secs(10), peer.call_tool_once(params))
            .await
            .ok()?
            .ok()?;
        let CallToolResponse::Complete(resultado) = resposta else {
            return None;
        };
        if resultado.is_error == Some(true) {
            return None;
        }
        let texto = resultado.content.iter().find_map(|c| match c {
            ContentBlock::Text(t) => Some(t.text.clone()),
            _ => None,
        })?;
        let atestado = confere_atestado(&chave, &nonce, &texto)?;
        info!(
            server = %name,
            agente = %atestado.agente,
            versao = %atestado.versao,
            nivel = atestado.nivel.as_str(),
            "MCP server atestou que aplica concessoes de delegacao"
        );
        if let Ok(mut a) = self.atestados.write() {
            a.insert(name.to_string(), atestado.clone());
        }
        Some(atestado)
    }

    /// Como esta superficie pode usar o servidor `name`, ou `None` se nao
    /// pode. Decide pelo que o operador declarou E pelo que se observa:
    ///
    /// - **sem politica** (CLI local do operador): tudo, como sempre;
    /// - **`filesystem` de referencia**: e `standard` por construcao — este
    ///   processo prende todo caminho ao jail da sessao (`mcp::confinamento`);
    /// - **sem `kind`** (ou `kind` desconhecido): servidor desconhecido, nada;
    /// - **`standard`**: protocolo MCP comum, sem atestado. Recusado quando
    ///   e um processo LOCAL sem `trust_local_process` (um programa local
    ///   alcanca tudo o que o usuario alcanca, seja qual for o rotulo) e
    ///   quando o proprio servidor mostra a tool de atestado (e um agente da
    ///   instalacao classificado errado). Nunca recebe concessao;
    /// - **`agent`**: nivel declarado dentro do da superficie, atestado
    ///   conferido com a chave, identidade igual a `agent_id` quando
    ///   declarada. Nivel efetivo = o menor dos tres;
    /// - **`execution`**: como `agent`, e so numa superficie que pode
    ///   executar codigo (sandbox verificado), com atestado desse nivel.
    pub async fn autorizacao_do_servidor(
        self: &Arc<Self>,
        name: &str,
    ) -> Option<AutorizacaoDoServidor> {
        use crate::delegacao::{CategoriaMcp, NivelDeAcesso, TOOL_DE_ATESTADO, nivel_declarado};
        let (superficie, declaracao) = {
            let p = self.politica_de_delegacao.read().ok()?;
            match p.as_ref() {
                None => {
                    return Some(AutorizacaoDoServidor {
                        categoria: None,
                        nivel: NivelDeAcesso::ExecucaoRestrita,
                        destinatario: None,
                        tools_de_escrita: Vec::new(),
                    });
                }
                Some(p) => (
                    p.superficie,
                    p.declarados.get(name).cloned().unwrap_or_default(),
                ),
            }
        };
        let (e_filesystem, e_local, mostra_atestado) = {
            let conns = self.connections.read().await;
            let conn = conns.get(name)?;
            (
                conn.params.e_servidor_filesystem(),
                matches!(conn.params, ConnectionParams::Stdio { .. }),
                conn.tools.iter().any(|t| t.name == TOOL_DE_ATESTADO),
            )
        };
        if e_filesystem && self.jail_das_file_tools().is_some() {
            return Some(AutorizacaoDoServidor {
                categoria: Some(CategoriaMcp::Padrao),
                nivel: superficie,
                destinatario: None,
                tools_de_escrita: Vec::new(),
            });
        }
        let categoria = CategoriaMcp::parse(declaracao.categoria.as_deref()?)?;
        if categoria == CategoriaMcp::Padrao {
            if mostra_atestado || (e_local && !declaracao.processo_local_confiado) {
                return None;
            }
            return Some(AutorizacaoDoServidor {
                categoria: Some(categoria),
                nivel: superficie,
                destinatario: None,
                tools_de_escrita: declaracao.tools_de_escrita,
            });
        }
        let declarado = nivel_declarado(declaracao.nivel.as_deref())?;
        if declarado > superficie {
            return None;
        }
        if categoria == CategoriaMcp::Execucao && superficie != NivelDeAcesso::ExecucaoRestrita {
            return None;
        }
        let ja = self.atestados.read().ok()?.get(name).cloned();
        let atestado = match ja {
            Some(a) => a,
            None => self.atestar(name).await?,
        };
        if declaracao
            .agente
            .as_deref()
            .is_some_and(|esperado| esperado != atestado.agente)
        {
            return None;
        }
        if categoria == CategoriaMcp::Execucao && atestado.nivel != NivelDeAcesso::ExecucaoRestrita
        {
            return None;
        }
        Some(AutorizacaoDoServidor {
            categoria: Some(categoria),
            nivel: declarado.min(atestado.nivel),
            destinatario: Some(atestado.agente),
            tools_de_escrita: Vec::new(),
        })
    }

    /// O nivel com que esta superficie pode usar o servidor, ou `None`.
    pub async fn nivel_de_delegacao(
        self: &Arc<Self>,
        name: &str,
    ) -> Option<crate::delegacao::NivelDeAcesso> {
        self.autorizacao_do_servidor(name).await.map(|a| a.nivel)
    }

    /// A concessao selada que acompanha UMA chamada a um servidor `agent` ou
    /// `execution`: derivada da concessao da sessao (origem, tarefa,
    /// diretorio), limitada ao nivel autorizado, valida so pelo tempo da
    /// chamada, com id proprio (uso unico no destino) e enderecada a
    /// identidade que o destino atestou.
    ///
    /// `Ok(None)`: nao ha politica (CLI local) ou o servidor e `standard` —
    /// um servidor convencional nao recebe delegacao nem ve a concessao.
    /// `Err`: a chamada NAO pode sair.
    pub async fn concessao_para_chamada(
        self: &Arc<Self>,
        name: &str,
        sessao: &str,
        working_dir: Option<&str>,
        timeout: Duration,
    ) -> std::result::Result<Option<String>, String> {
        use crate::delegacao::{Concessao, NivelDeAcesso, PedidoDeDelegacao, agora};
        if !self.tem_politica_de_delegacao() {
            return Ok(None);
        }
        let recusa = || format!("MCP server '{name}' is not authorized on this surface");
        let autorizacao = self
            .autorizacao_do_servidor(name)
            .await
            .ok_or_else(recusa)?;
        let Some(destinatario) = autorizacao.destinatario else {
            return Ok(None);
        };
        let nivel = autorizacao.nivel;
        let chave = self.chave_de_delegacao().ok_or_else(recusa)?;
        let superficie = self
            .politica_de_delegacao
            .read()
            .ok()
            .and_then(|p| p.as_ref().map(|p| p.superficie))
            .ok_or_else(recusa)?;
        let t = agora();
        let teto = timeout.as_secs().max(1);
        let raiz = Concessao::raiz(
            "garra",
            "gateway",
            sessao,
            working_dir.map(str::to_string),
            superficie,
            teto,
            t + teto + 30,
        );
        let pedido = PedidoDeDelegacao {
            nivel,
            tools: None,
            workspace: if nivel == NivelDeAcesso::Consulta {
                None
            } else {
                raiz.workspace.clone()
            },
            escrita: nivel.escreve() && raiz.escrita,
            rede: false,
            teto_segundos: teto,
            expira_em: t + teto + 30,
        };
        raiz.derivar(&destinatario, &pedido, t)
            .and_then(|c| c.selar(&chave))
            .map(Some)
            .map_err(|r| format!("MCP server '{name}': {}", r.descricao()))
    }

    /// A tool `tool` do servidor `name` pode ser usada nesta superficie?
    /// Para servidor `standard` vale a lista do operador e a impressao
    /// digital do que foi autorizado; para os demais, a autorizacao do
    /// servidor (a tool de atestado nunca).
    pub(super) async fn tool_autorizada(
        self: &Arc<Self>,
        name: &str,
        autorizacao: &AutorizacaoDoServidor,
        t: &McpToolInfo,
        autorizadas: &[String],
        e_filesystem: bool,
    ) -> bool {
        use crate::delegacao::{
            CategoriaMcp, TOOL_DE_ATESTADO, impressao_da_tool, tool_padrao_autorizada,
        };
        if t.name == TOOL_DE_ATESTADO {
            return false;
        }
        if autorizacao.categoria != Some(CategoriaMcp::Padrao) || e_filesystem {
            return is_tool_allowed(autorizadas, &t.name);
        }
        if !tool_padrao_autorizada(
            &t.name,
            autorizadas,
            &autorizacao.tools_de_escrita,
            t.read_only_hint,
            t.destructive_hint,
        ) {
            return false;
        }
        let agora = impressao_da_tool(t.description.as_deref(), &t.input_schema);
        let chave = (name.to_string(), t.name.clone());
        let Ok(mut impressoes) = self.impressoes.write() else {
            return false;
        };
        match impressoes.get(&chave) {
            Some(antes) if *antes != agora => {
                warn!(
                    server = %name,
                    tool = %t.name,
                    "MCP: a descricao ou o schema da tool mudou depois de autorizada; a tool foi \
                     retirada ate o gateway reiniciar"
                );
                false
            }
            Some(_) => true,
            None => {
                impressoes.insert(chave, agora);
                true
            }
        }
    }
}
