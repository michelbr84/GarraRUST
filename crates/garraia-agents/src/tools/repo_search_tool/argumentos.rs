//! Argumentos de `rg`, `grep` e `findstr` para o `repo_search`.

/// Argumentos do `rg`, com a `query` **sempre** depois do terminador `--`.
///
/// #1266 (P0): a `query` vem crua da tool call do modelo, e sem terminador ela
/// cai em posicao de flag — `rg --pre=/bin/sh` faz o proprio ripgrep executar
/// cada arquivo varrido como script, o que atravessa o jail de diretorio e o
/// allowlist do `bash_tool` sem passar por nenhum dos dois. O `--` fecha a
/// classe inteira: tudo depois dele e padrao de busca, nunca opcao.
///
/// O `file_pattern` vai na forma `--glob=<valor>` em vez de dois argumentos
/// separados: assim o valor fica preso ao nome da opcao pelo `=` e nao depende
/// de como esta ou aquela versao do ripgrep resolve um valor que comeca com
/// `-`. Isto e funcao pura de proposito — o teste consegue afirmar a ordem dos
/// argumentos sem subir processo nenhum.
pub(super) fn rg_args(
    query: &str,
    file_pattern: Option<&str>,
    context_lines: u32,
    max_results: usize,
) -> Vec<String> {
    let mut args = vec![
        "--line-number".to_string(),
        "--no-heading".to_string(),
        "--color".to_string(),
        "never".to_string(),
        "-C".to_string(),
        context_lines.to_string(),
        "--max-count".to_string(),
        max_results.to_string(),
    ];
    if let Some(pattern) = file_pattern {
        args.push(format!("--glob={pattern}"));
    }
    args.push("--".to_string());
    args.push(query.to_string());
    args.push(".".to_string());
    args
}

/// Argumentos do `grep` (fallback Unix), mesma regra do `--` (#1266).
///
/// Sem ele, uma `query` como `-f/etc/passwd` faz o grep ler os padroes de um
/// arquivo escolhido pelo modelo em vez de procurar o texto pedido.
///
/// O `nome` vem de [`nome_simples`] e fica colado no `--include=`.
pub(super) fn grep_args(
    query: &str,
    nome: Option<&str>,
    context_lines: u32,
    max_results: usize,
) -> Vec<String> {
    let mut args = vec![
        "-rn".to_string(),
        "--color=never".to_string(),
        "-C".to_string(),
        context_lines.to_string(),
        "-m".to_string(),
        max_results.to_string(),
    ];
    if let Some(nome) = nome {
        args.push(format!("--include={nome}"));
    }
    args.push("--".to_string());
    args.push(query.to_string());
    args.push(".".to_string());
    args
}

/// Argumentos do `findstr` (fallback Windows) — #1266.
///
/// O `findstr` **nao tem** terminador `--`: as opcoes dele sao `/s`, `/n`, etc.,
/// e qualquer argumento que comece com `/` e lido como opcao mesmo entre aspas.
/// O equivalente documentado pela Microsoft e `/C:<string>`, que declara o texto
/// como string de busca literal. Como o texto viaja grudado no proprio nome da
/// opcao, nao sobra posicao em que ele possa virar flag — nem comecando com `/`
/// nem com `-` (que o findstr, alias, nunca trata como opcao).
///
/// Efeito colateral aceito: `/C:` torna a busca **literal** nesse fallback, em
/// vez da lista de termos separados por espaco que o findstr usa por padrao.
/// Perder regex num caminho de fallback vale menos que a classe de injecao.
///
/// O `nome` e um argumento solto, entao so pode vir de [`nome_simples`], que
/// recusa `/` e `-`. Contexto e limite por arquivo nao tem equivalente aqui.
pub(super) fn findstr_args(query: &str, nome: Option<&str>) -> Vec<String> {
    vec![
        "/s".to_string(),
        "/n".to_string(),
        format!("/C:{query}"),
        nome.unwrap_or("*.*").to_string(),
    ]
}

/// O `file_pattern` como nome de arquivo com `*` e `?`, a parte do glob do `rg`
/// que o `grep --include` le igual. `**/*.rs` e `*.rs` dao no
/// mesmo: sem barra, os dois casam o nome em qualquer nivel.
///
/// `None` para o resto (caminho, `!`, `{a,b}`, classe). O `grep` aceita
/// `--include=src/*.rs` e nunca casa nada com ele: seria uma busca que nao
/// olhou arquivo nenhum lida como "nao existe".
pub(super) fn nome_simples(file_pattern: &str) -> Option<&str> {
    let nome = file_pattern.strip_prefix("**/").unwrap_or(file_pattern);
    let simples = !nome.starts_with('-')
        && nome.chars().any(|c| c != '.')
        && nome
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '*' | '?' | '.' | '_' | '-'));
    simples.then_some(nome)
}

/// Programa e argumentos do fallback, ou a recusa quando ele nao sabe aplicar
/// o filtro pedido (#1909). O filtro era ignorado em silencio, e a resposta
/// trazia arquivos que o modelo tinha excluido.
pub(super) fn comando_do_fallback(
    windows: bool,
    query: &str,
    file_pattern: Option<&str>,
    context_lines: u32,
    max_results: usize,
) -> std::result::Result<(&'static str, Vec<String>), &'static str> {
    // `--glob=` vazio nao filtra nada no `rg`.
    let nome = match file_pattern.filter(|p| !p.is_empty()) {
        Some(pattern) => Some(nome_simples(pattern).ok_or(FILTRO_SO_COM_RG)?),
        None => None,
    };
    // No Windows `?` tambem casa zero caracteres e `*.` casa nome sem extensao.
    if windows && nome.is_some_and(|n| n.contains('?') || n.ends_with('.')) {
        return Err(FILTRO_SO_COM_RG);
    }
    Ok(if windows {
        ("findstr", findstr_args(query, nome))
    } else {
        ("grep", grep_args(query, nome, context_lines, max_results))
    })
}

/// A recusa de [`comando_do_fallback`]. Nao ecoa o padrao, que e texto do
/// modelo.
pub(super) const FILTRO_SO_COM_RG: &str = "Nothing was searched: this file_pattern needs ripgrep (rg), which \
                                could not be run here. Without it only a file name pattern such as \
                                '*.rs' works. Search again with one, or without file_pattern.";
