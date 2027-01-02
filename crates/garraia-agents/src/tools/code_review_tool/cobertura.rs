//! #1909/#1915: o que a revisao NAO cobriu, dito a quem le a resposta.
//!
//! O corte do diff so era contado ao LLM de dentro: quem pediu a revisao lia
//! "sem problemas" sobre um diff do qual so o comeco tinha sido enviado.

use super::MAX_DIFF_LINES;

/// O diff que vai para o LLM, ja dentro do teto.
#[derive(Debug)]
pub(super) struct DiffParaRevisao {
    pub(super) texto: String,
    /// Total de linhas do diff, quando passou do teto e foi cortado.
    pub(super) cortado_de: Option<usize>,
}

impl DiffParaRevisao {
    pub(super) fn novo(diff: String) -> Self {
        let total = diff.lines().count();
        if total <= MAX_DIFF_LINES {
            return Self {
                texto: diff,
                cortado_de: None,
            };
        }
        let visivel: Vec<&str> = diff.lines().take(MAX_DIFF_LINES).collect();
        Self {
            texto: format!(
                "{}\n\n... (diff truncated, {total} lines total)",
                visivel.join("\n")
            ),
            cortado_de: Some(total),
        }
    }

    /// O aviso do cabecalho, ou `None` quando o diff inteiro foi enviado.
    pub(super) fn aviso(&self) -> Option<String> {
        self.cortado_de.map(|total| {
            format!(
                "**Revisão parcial:** só as primeiras {MAX_DIFF_LINES} de {total} linhas do diff \
                 foram revisadas. Para cobrir o resto, revise por file_path ou com um \
                 commit_range menor."
            )
        })
    }
}

/// O aviso de uma revisao que o LLM nao terminou de escrever: `max_tokens` e o
/// motivo da Anthropic, `length` e `content_filter` os da OpenAI. O provider do
/// Ollama nao repassa o motivo, entao ali o corte continua sem aviso.
pub(super) fn aviso_de_resposta_cortada(stop_reason: Option<&str>) -> Option<&'static str> {
    match stop_reason {
        Some("max_tokens" | "length") => Some(
            "**Revisão incompleta:** a resposta do modelo parou no limite de tamanho; pode haver \
             problemas que ela não chegou a listar.",
        ),
        Some("content_filter") => Some(
            "**Revisão incompleta:** o filtro de conteúdo do provider interrompeu a resposta do \
             modelo; pode haver problemas que ela não chegou a listar.",
        ),
        _ => None,
    }
}

/// A resposta de um diff vazio. Com `file_path`, o git sai com sucesso e sem
/// saida tanto para um arquivo igual quanto para um caminho que nao existe ou
/// nao e rastreado, e "no changes found" sozinho afirmava so o primeiro.
pub(super) fn diff_vazio(file_path: Option<&str>) -> &'static str {
    match file_path {
        None => "No diff output (no changes found)",
        Some(_) => {
            "No diff output for this file_path, nothing was reviewed: either it has no changes, \
             or it does not exist here or is not tracked by git. Check the path before concluding \
             that nothing changed."
        }
    }
}
