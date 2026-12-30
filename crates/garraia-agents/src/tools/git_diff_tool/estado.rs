//! O texto do `git status`: do porcelain para o que o agente le (#1909).

use super::separar_stderr;

/// O que o par `XY` do `git status --porcelain` diz: `X` e o indice, `Y` a
/// arvore de trabalho.
///
/// So o lado da arvore era traduzido, entao tudo que ja estava no indice
/// (`git add`), e todo conflito de merge, saia como "Desconhecido".
fn descrever_estado(xy: &str) -> String {
    match xy {
        "??" => return "Não rastreado".to_string(),
        "!!" => return "Ignorado".to_string(),
        "DD" | "AU" | "UD" | "UA" | "DU" | "AA" | "UU" => {
            return format!("Conflito de merge ({xy})");
        }
        _ => {}
    }
    let nome = |letra: char| match letra {
        'M' => Some("Modificado"),
        'T' => Some("Tipo alterado"),
        'A' => Some("Adicionado"),
        'D' => Some("Deletado"),
        'R' => Some("Renomeado"),
        'C' => Some("Copiado"),
        _ => None,
    };
    let mut letras = xy.chars();
    let (x, y) = (letras.next().unwrap_or(' '), letras.next().unwrap_or(' '));
    match (nome(x), nome(y)) {
        (None, Some(arvore)) if x == ' ' => arvore.to_string(),
        (Some(indice), None) if y == ' ' => format!("{indice} (no índice)"),
        (Some(indice), Some(arvore)) => {
            format!("{indice} (no índice) e {arvore} (fora do índice)")
        }
        _ => "Desconhecido".to_string(),
    }
}

/// A linha da revisão exata, com o motivo explícito quando não há uma.
fn linha_da_revisao(revisao: Option<&str>) -> String {
    match revisao {
        Some(sha) => format!("Revisão: {sha}"),
        None => "Revisão: (indisponível — repositório sem commit legível)".to_string(),
    }
}

/// Insere a linha da revisão logo depois de `Branch:`, que é onde o operador
/// procura a identidade do checkout. Sem linha de branch (git recusado, dir
/// que não é repositório) a revisão vai no topo, e o texto do git que já
/// estava na resposta fica intacto embaixo.
pub(super) fn anexar_revisao(status: &str, revisao: Option<&str>) -> String {
    let mut linhas: Vec<String> = status.lines().map(str::to_string).collect();
    let posicao = linhas
        .iter()
        .position(|l| l.starts_with("Branch: "))
        .map_or(0, |i| i + 1);
    linhas.insert(posicao, linha_da_revisao(revisao));
    let mut saida = linhas.join("\n");
    saida.push('\n');
    saida
}

/// Formata a saida de `git status --porcelain -b` (mais o bloco `STDERR:`
/// que `run_git_command` anexa). Nunca entra em panico: linha curta, vazia
/// ou com caractere multibyte no corte sai crua em vez de ser fatiada — o
/// separador em branco antes do `STDERR:` e o aviso de pull do docker no
/// sandbox tornavam o `&line[..2]` antigo um panic de rotina (review da
/// #1225, SANDBOX-7). O que vem depois de `STDERR:` e anexado sem parse.
pub(super) fn format_status(output: &str) -> String {
    let (stdout, stderr) = separar_stderr(output);
    let mut result = String::new();

    for line in stdout.lines() {
        if line.trim().is_empty() {
            continue;
        }
        if let Some(stripped) = line.strip_prefix("## ") {
            let ramo = crate::git_endurecido::sem_controle_nem_bidi(stripped); // #1909
            result.push_str(&format!("Branch: {ramo}\n"));
            continue;
        }

        let (Some(status), Some(file)) = (line.get(..2), line.get(3..)) else {
            result.push_str(line);
            result.push('\n');
            continue;
        };

        result.push_str(&format!("{}: {file}\n", descrever_estado(status)));
    }

    if result.is_empty() {
        result.push_str("Working tree limpo (nenhuma modificação)");
    }
    if let Some(bloco) = stderr {
        result.push('\n');
        result.push_str(bloco);
    }

    result
}
