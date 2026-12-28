//! # Repo Search Tool (Phase 5.3)
//!
//! Searches code semantically using grep + file pattern matching.
//! Returns matching file paths, line numbers, and context.

use super::repo_dir::RepoDir;
use super::tool_context::recusa_sessao_sem_diretorio;
use super::{Tool, ToolContext, ToolOutput};
use crate::sandbox::SandboxPolicy;
use crate::sandbox_spawn::{Desfecho, Pedido};
use async_trait::async_trait;
use garraia_common::{Error, Result};
use std::path::Path;
use std::time::Duration;

/// Maximum output size in bytes
const MAX_OUTPUT_BYTES: usize = 32 * 1024;

/// Default timeout for search operations
const DEFAULT_TIMEOUT_SECS: u64 = 15;

/// Default maximum results returned
const DEFAULT_MAX_RESULTS: usize = 50;

/// Default context lines around matches
const DEFAULT_CONTEXT_LINES: u32 = 2;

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
fn rg_args(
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
fn grep_args(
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
fn findstr_args(query: &str, nome: Option<&str>) -> Vec<String> {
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
fn nome_simples(file_pattern: &str) -> Option<&str> {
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
fn comando_do_fallback(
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
const FILTRO_SO_COM_RG: &str = "Nothing was searched: this file_pattern needs ripgrep (rg), which \
                                could not be run here. Without it only a file name pattern such as \
                                '*.rs' works. Search again with one, or without file_pattern.";

/// As marcas que provam um repositorio no disco, para a recusa rapida da
/// #1380. Nenhuma delas e lida: so a existencia do caminho importa.
const MARCAS_DE_REPO: &[&str] = &[".git", ".hg", ".svn", ".jj"];

/// O diretorio, ou algum acima dele, e um repositorio?
///
/// So metadado, subindo os ancestrais: quatro `stat` por nivel, alguns
/// microssegundos no total — e o oposto do que a #1380 descreve, que era
/// varrer a arvore inteira ate o timeout.
///
/// `.git` entra como arquivo tambem, e nao so como diretorio: num worktree do
/// git (`git worktree add`) e num submodulo ele e um arquivo apontando para o
/// `.git` real, e recusar ali seria recusar um repositorio de verdade.
///
/// `try_exists` em vez de `exists`, e o `Err` conta como marca PRESENTE: o
/// `exists` devolve `false` tanto para "nao ha `.git`" quanto para "nao deu
/// para olhar" (EACCES num diretorio sem permissao de leitura), e confundir
/// os dois faria a recusa pegar um repositorio de verdade. Na duvida a tool
/// nao recusa e busca, que e exatamente o comportamento de antes da #1380.
/// O diretorio do PROCESSO e (ou esta dentro de) um repositorio? E a mesma
/// pergunta que [`recusa_sem_repositorio`] faz antes de varrer — exposta para
/// o registro de capacidades (#1416) dizer, ANTES de o modelo tentar, se o
/// `repo_search` de uma sessao sem `working_dir` teria onde buscar. So
/// `stat`s; nunca falha (CWD ilegivel = "nao").
pub fn processo_em_repositorio() -> bool {
    std::env::current_dir()
        .ok()
        .is_some_and(|cwd| dentro_de_repositorio(&cwd))
}

fn dentro_de_repositorio(dir: &Path) -> bool {
    dir.ancestors().any(|d| {
        MARCAS_DE_REPO
            .iter()
            .any(|marca| matches!(d.join(marca).try_exists(), Ok(true) | Err(_)))
    })
}

/// O caminho inspecionado pode ir na mensagem de recusa?
///
/// Revisao da onda B: `repo_search` vive no modo `search`, que e a superficie
/// read-only dos canais remotos — o mesmo turno em que o `garra_status`
/// DELIBERADAMENTE retem `session.working_dir` (#1347). Sem este portao, o
/// usuario a quem o `garra_status` negou o diretorio da sessao receberia o
/// caminho absoluto do host (`/home/<alguem>/...`, `/root`) pela mensagem de
/// erro do `repo_search` — a mesma informacao, pela porta dos fundos.
///
/// Fail-closed: fora de um turno (teste direto, chamada sem escopo) o bit e
/// `None` e o caminho NAO sai. Quem ve o caminho e o operador local, para
/// quem ele e acionavel.
///
/// B1 (revisao da onda C): esta funcao ja nasceu correta na direcao segura,
/// mas o `turno_restrito()` respondia `None` para SEMPRE aqui — o escopo era
/// aberto so em volta de `garra_status`, e o ramo do operador local era
/// inalcancavel em producao. Quem garante que a frase acima e verdade e o
/// `com_restricao_do_turno` no despacho do runtime, provado pelo teste
/// `bit_do_turno_chega_a_toda_tool_e_nao_so_a_garra_status` — de nivel de
/// DESPACHO, porque o teste de nivel de funcao nao viu o defeito.
///
/// #1909: a pergunta e respondida num lugar so
/// ([`super::tool_context::pode_revelar_caminho_do_host`]) — `repo_search`,
/// `list_dir`, `file_read` e `file_write` consultam o mesmo portao, em vez de
/// uma copia local por tool. Desde a fatia de 17/11 o mesmo portao cobre
/// tambem `RepoDir::descricao` (usada por `git_diff`/`code_review`) e o texto
/// do pedido de confirmacao do `run_tests`.
fn pode_revelar_caminho() -> bool {
    super::tool_context::pode_revelar_caminho_do_host()
}

/// O inicio da recusa sem repositorio (#1380), como constante: o circuit
/// breaker (#1417, `tools::breaker`) reconhece esta frase para classificar a
/// falha como deterministica — repetir a busca no mesmo turno nao muda nada.
pub const SEM_REPOSITORIO: &str = "No active repository to search.";

/// A recusa rapida da #1380, ou `None` quando ha onde buscar.
///
/// ## O defeito
///
/// Sem `working_dir` a busca herda o CWD do processo (ver [`RepoDir`]). Isso
/// tem dois significados MUITO diferentes, e o codigo tratava os dois igual:
///
/// (a) **`garra chat` local**, em que o CWD do processo E o repositorio do
///     usuario. Buscar ali e exatamente o que ele pediu — este caso nao pode
///     falhar, e por isso a funcao devolve `None` nele.
/// (b) **Sessao sem projeto selecionado** (o celular, um canal remoto, o
///     gateway subido por systemd de `/`): o CWD e `/`, `$HOME` ou o diretorio
///     de dados, e a varredura recursiva ia ate estourar o timeout de 15s
///     para no fim nao responder nada util. Quinze segundos de I/O por uma
///     resposta que ja era conhecida no primeiro `stat`.
///
/// O que separa (a) de (b) e a unica pergunta barata que existe: ha um
/// repositorio no CWD ou acima dele? A sessao COM `working_dir` nao passa por
/// aqui — quem escolheu o diretorio decide o que ha nele, e recusar mudaria o
/// contrato de quem ja usa a tool assim.
///
/// `revelar_caminho` vem de [`pode_revelar_caminho`] e decide so quanto a
/// mensagem conta, nunca SE recusa: o turno restrito recebe a mesma recusa,
/// sem o caminho absoluto do host.
fn recusa_sem_repositorio(
    repo: &RepoDir,
    timeout: Duration,
    revelar_caminho: bool,
) -> Option<String> {
    let RepoDir::ProcessoCwd(cwd) = repo else {
        return None;
    };
    match cwd {
        // Caso (a): o CWD do processo e (ou esta dentro de) um repositorio.
        Some(dir) if dentro_de_repositorio(dir) => None,
        Some(dir) => {
            // O operador local ve ONDE a tool olhou, porque ali isso e
            // acionavel; o turno restrito ve a mesma recusa sem o caminho.
            let onde = if revelar_caminho {
                format!("the process directory ({})", dir.display())
            } else {
                "the process directory".to_string()
            };
            Some(format!(
                "{SEM_REPOSITORIO} This session has no working directory, and {onde} \
                 is not inside a repository (no {} found in it or above it). Select a project for \
                 this session (set its working directory) and search again. Refused immediately \
                 instead of scanning unrelated directories for {}s and timing out — the answer \
                 would not have been about your repository.",
                MARCAS_DE_REPO.join(", "),
                timeout.as_secs()
            ))
        }
        None => Some(format!(
            "{SEM_REPOSITORIO} This session has no working directory and the \
             process directory cannot be read, so there is nowhere to search. Select a project \
             for this session (set its working directory) and search again."
        )),
    }
}

/// Onde esta busca olhou, em palavras que cabem na resposta (#1909).
///
/// O caminho da sessao NUNCA entra (mesmo principio do
/// [`RepoDir::descricao`], #1626: ele pode ser a subarvore por-orquestrador
/// do host). O CWD do processo so entra quando [`pode_revelar_caminho`]
/// deixa, igual a recusa da #1380.
fn escopo_da_busca(repo: &RepoDir, revelar_caminho: bool) -> String {
    match repo {
        RepoDir::Sessao(_) => "the session's working directory".to_string(),
        RepoDir::ProcessoCwd(Some(dir)) if revelar_caminho => format!(
            "the gateway process directory ({}; this session has no working directory)",
            dir.display()
        ),
        // Catch-all: o turno restrito. `ProcessoCwd(None)` nao chega aqui —
        // `recusa_sem_repositorio` ja o recusou antes.
        RepoDir::ProcessoCwd(_) => {
            "the gateway process directory (this session has no working directory)".to_string()
        }
    }
}

/// O resultado vazio, dizendo ONDE nao achou (#1909).
///
/// No dogfood do Telegram o modelo ofereceu revisar um worktree, a busca
/// rodou no workspace da sessao e voltou "No matches found." — sem nada que
/// separasse "nao existe" de "olhei em outro lugar". O resultado vazio agora
/// nomeia o escopo e diz que so ele foi olhado. Comeca com a mesma frase de
/// antes, de proposito: quem ja reconhece "No matches found" segue
/// reconhecendo.
///
/// Com `filtrada`, diz tambem que so os arquivos do `file_pattern` contam: um
/// padrao que nao casa com arquivo nenhum sai igual a texto que nao existe. O
/// padrao em si nao e ecoado, porque e texto do modelo.
fn sem_correspondencias(repo: &RepoDir, revelar_caminho: bool, filtrada: bool) -> String {
    let filtro = if filtrada {
        " A file_pattern filter was applied: files it leaves out were not searched, and it may \
         leave out all of them."
    } else {
        ""
    };
    format!(
        "No matches found in {}. Only that directory was searched: a path outside it (another \
         project or worktree) is not covered by this result.{filtro}",
        escopo_da_busca(repo, revelar_caminho)
    )
}

/// O que o ripgrep NAO le por padrao, dito no resultado vazio dele (#1909).
///
/// O `rg` respeita `.gitignore`/`.ignore` e pula arquivos e diretorios
/// ocultos; os fallbacks (`grep -r`, `findstr /s`) leem tudo. Sem a ressalva,
/// "No matches found" lia como "nao existe em lugar nenhum deste diretorio"
/// quando o texto podia estar num `.env.example`, num `target/` ou em
/// qualquer coisa ignorada — a mesma confusao entre "nao existe" e "nao
/// olhei ali" que a frase do escopo ja desfaz para fora do diretorio.
/// Constante, para o teste afirmar a frase e os fallbacks provarem que NAO a
/// carregam (ali ela seria falsa).
const RESSALVA_DO_RG: &str = "Files ignored by .gitignore/.ignore and hidden files may have been \
                              skipped, so a match inside one of them might not appear here.";

/// O resultado vazio do ramo do `rg`: o escopo ([`sem_correspondencias`])
/// mais a [`RESSALVA_DO_RG`]. Continua comecando por "No matches found".
fn vazio_do_rg(vazio: &str) -> String {
    format!("{vazio} {RESSALVA_DO_RG}")
}

/// A recusa quando o `working_dir` da sessao nao e um diretorio alcancavel
/// (#1909), ou `None` quando ha onde buscar.
///
/// Sem isto o spawn falhava com `current_dir` inexistente, o fallback para o
/// `grep` falhava igual, e a resposta era "Search failed (rg: No such file or
/// directory, grep: ...)" — que le como "falta o ripgrep", nao como "o alvo
/// nao existe". Alvo inacessivel e busca vazia sao respostas diferentes.
///
/// So recusa no que e certo: nao existe, ou existe e nao e diretorio. Erro
/// de outra natureza ao olhar (EACCES num ancestral) nao recusa — na duvida a
/// tool busca, e o erro real aparece no spawn. O caminho nao entra na
/// mensagem, pelo mesmo motivo de [`escopo_da_busca`].
fn recusa_working_dir_inacessivel(repo: &RepoDir) -> Option<String> {
    let RepoDir::Sessao(dir) = repo else {
        return None;
    };
    // #1909: a frase é compartilhada com `list_dir` e `file_read`
    // (`tool_context::recusa_sessao_sem_diretorio`) — o modelo reconhece a
    // mesma causa nas três tools. Esta função só escolhe o vocabulário do
    // `repo_search` dentro dela.
    recusa_sessao_sem_diretorio(Some(dir.as_path()), "nothing was searched", "search again")
}

/// O que o fallback (`grep`/`findstr`) devolve: `Ok` com os resultados ou com
/// o resultado vazio, `Err` quando a busca nao terminou (#1909).
///
/// O fallback olhava so o stdout: um `grep` que saia com erro (diretorio sem
/// permissao de leitura) e sem nenhuma linha virava "No matches found" — uma
/// busca que falhou lida como "nao existe". `grep` e `findstr` saem com 1
/// quando nao acham nada; stdout vazio com qualquer outro codigo de falha e
/// erro, e o stderr vai junto, como o ramo do `rg` ja faz. Com resultados no
/// stdout eles seguem valendo, mesmo que algum arquivo nao tenha sido lido.
fn saida_do_fallback(
    stdout: &str,
    codigo: Option<i32>,
    stderr: &str,
    vazio: String,
) -> std::result::Result<String, String> {
    if !stdout.is_empty() {
        return Ok(stdout.to_string());
    }
    match codigo {
        Some(0 | 1) => Ok(vazio),
        outro => {
            let mut falha = nao_terminou(outro);
            anexar_stderr(&mut falha, stderr);
            Err(falha)
        }
    }
}

/// Primeira linha do erro de uma busca que nao terminou.
fn nao_terminou(codigo: Option<i32>) -> String {
    format!(
        "Search did not complete ({}), so this is not an empty result.",
        codigo.map_or_else(
            || "terminated by a signal".to_string(),
            |c| format!("exit code {c}")
        ),
    )
}

/// A resposta do ramo do `rg`. Codigo 1 sem linhas e o "nao achou" dele; com
/// falha, o stderr vai junto pelo bloco recuado de [`anexar_stderr`]. Falha
/// sem stdout e sem stderr que se leia e erro, nao "No matches found": o
/// bloco nao abre mais para stderr so de espacos (#1909), e sem esta regra
/// esse caso viraria busca vazia.
fn saida_do_rg(
    stdout: &str,
    codigo: Option<i32>,
    stderr: &str,
    vazio: &str,
) -> std::result::Result<String, String> {
    if stdout.is_empty() && codigo == Some(1) {
        return Ok(vazio_do_rg(vazio));
    }
    let mut combinada = stdout.to_string();
    if codigo != Some(0) {
        anexar_stderr(&mut combinada, stderr);
        if combinada.is_empty() {
            return Err(nao_terminou(codigo));
        }
    }
    if combinada.is_empty() {
        combinada = vazio_do_rg(vazio);
    }
    Ok(combinada)
}

/// Anexa o bloco `STDERR:` a `saida`, com cada linha recuada pelo mesmo
/// [`stderr_recuado`](crate::git_endurecido::stderr_recuado) do `git_diff`
/// (#1909). O `rg` e o `grep` ecoam a `query` do modelo no erro de regex,
/// quebra de linha inclusive: cru, um `(\nRepositório: forjado` punha uma
/// linha que parece da tool na coluna zero da resposta. Stderr so com espaco
/// nao abre o bloco.
fn anexar_stderr(saida: &mut String, stderr: &str) {
    if stderr.trim().is_empty() {
        return;
    }
    if !saida.is_empty() && !saida.ends_with('\n') {
        saida.push('\n');
    }
    saida.push_str("STDERR:\n");
    saida.push_str(&crate::git_endurecido::stderr_recuado(stderr));
}

/// Searches code in a repository using grep and file pattern matching.
/// Returns matching file paths with line numbers and surrounding context.
pub struct RepoSearchTool {
    timeout: Duration,
    max_results: usize,
    /// #1225 S2: `agent.sandbox`. Default `off` = host, como sempre.
    sandbox: SandboxPolicy,
}

impl RepoSearchTool {
    /// Create a new RepoSearchTool
    pub fn new(timeout_secs: Option<u64>, max_results: Option<usize>) -> Self {
        Self {
            timeout: Duration::from_secs(timeout_secs.unwrap_or(DEFAULT_TIMEOUT_SECS)),
            max_results: max_results.unwrap_or(DEFAULT_MAX_RESULTS),
            sandbox: SandboxPolicy::default(),
        }
    }

    /// #1225 S2: a policy de `agent.sandbox` que o spawn consulta.
    pub fn set_sandbox_policy(&mut self, policy: SandboxPolicy) {
        self.sandbox = policy;
    }

    /// #1225 S2: [`Self::set_sandbox_policy`] em forma de builder, para o
    /// ponto de registro.
    #[must_use = "devolve a tool com a policy; o receptor e consumido"]
    pub fn com_sandbox(mut self, policy: SandboxPolicy) -> Self {
        self.sandbox = policy;
        self
    }

    /// Truncate output if too large
    fn truncate_output(&self, output: &str) -> String {
        if output.len() > MAX_OUTPUT_BYTES {
            let mut end = MAX_OUTPUT_BYTES;
            while end > 0 && !output.is_char_boundary(end) {
                end -= 1;
            }
            let mut truncated = output[..end].to_string();
            truncated.push_str("\n\n... (output truncated)");
            truncated
        } else {
            output.to_string()
        }
    }
}

#[async_trait]
impl Tool for RepoSearchTool {
    fn name(&self) -> &str {
        "repo_search"
    }

    fn description(&self) -> &str {
        "Searches code in the repository using pattern matching.\n\
         Finds files containing the query string, returns file paths, line numbers, and context.\n\
         Supports file pattern filtering (e.g., '*.rs', '*.py')."
    }

    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "query": {
                    "type": "string",
                    "description": "Search query string (regex supported)"
                },
                "file_pattern": {
                    "type": "string",
                    "description": "Glob pattern to filter files (e.g., '*.rs', '**/*.ts')"
                },
                "max_results": {
                    "type": "integer",
                    "description": "Maximum number of matching lines per file (default: 50)"
                },
                "context_lines": {
                    "type": "integer",
                    "description": "Number of context lines around each match (default: 2)"
                }
            },
            "required": ["query"]
        })
    }

    async fn execute(&self, context: &ToolContext, input: serde_json::Value) -> Result<ToolOutput> {
        let query = input
            .get("query")
            .and_then(|v| v.as_str())
            .ok_or_else(|| Error::Agent("parameter 'query' is required".into()))?;

        if query.is_empty() {
            return Ok(ToolOutput::error("query cannot be empty"));
        }

        let file_pattern = input.get("file_pattern").and_then(|v| v.as_str());
        // Com zero, `rg` e `grep` saem com 1 sem procurar: "nao achou" falso.
        let max_results = input
            .get("max_results")
            .and_then(|v| v.as_u64())
            .unwrap_or(self.max_results as u64)
            .max(1) as usize;
        let context_lines = input
            .get("context_lines")
            .and_then(|v| v.as_u64())
            .unwrap_or(DEFAULT_CONTEXT_LINES as u64) as u32;

        // Build and execute the search command. `.` abaixo e o CWD do
        // processo — o diretorio da sessao, quando ha um, e o que o usuario
        // quer dizer com "o repositorio" (auditoria do #1039: sem isto, um
        // gateway lancado de dentro de um repo buscava nesse repo).
        //
        // #1225 S2: o spawn passa por `sandbox_spawn::executar`, que consulta
        // `agent.sandbox` — no container quando a policy se aplica, nunca no
        // host quando ela foi pedida e nao pode ser aplicada. La tambem moram
        // o `stdin` nulo (#1266: sem ele o ripgrep busca no stdin herdado e
        // fica pendurado) e a allowlist de env (#1075 R3: o
        // RIPGREP_CONFIG_PATH do pai nao alcanca o rg).
        //
        // #1380: `RepoDir::decidir` ja separa "a sessao escolheu um
        // diretorio" de "herda o CWD do processo" (normalizando o
        // `working_dir` em branco, que nao e projeto nenhum). Sem repositorio
        // no CWD herdado nao ha o que buscar, e a recusa sai aqui — antes de
        // qualquer spawn — em vez de depois do timeout.
        let repo = RepoDir::decidir(context.working_dir.as_deref());
        let revelar_caminho = pode_revelar_caminho();
        if let Some(motivo) = recusa_sem_repositorio(&repo, self.timeout, revelar_caminho) {
            return Ok(ToolOutput::error(motivo));
        }
        if let Some(motivo) = recusa_working_dir_inacessivel(&repo) {
            return Ok(ToolOutput::error(motivo));
        }
        let vazio = sem_correspondencias(
            &repo,
            revelar_caminho,
            file_pattern.is_some_and(|p| !p.is_empty()),
        );
        let cwd = repo.cwd_do_git();
        let args_rg = rg_args(query, file_pattern, context_lines, max_results);
        let rg = crate::sandbox_spawn::executar(
            &self.sandbox,
            Pedido {
                tool: self.name(),
                programa: "rg",
                args: &args_rg,
                cwd,
                env: &[],
                timeout: self.timeout,
            },
        )
        .await;

        match rg {
            Desfecho::Saida(output) => {
                let stdout = String::from_utf8_lossy(&output.stdout);
                let stderr = String::from_utf8_lossy(&output.stderr);

                Ok(
                    match saida_do_rg(&stdout, output.status.code(), &stderr, &vazio) {
                        Ok(texto) => ToolOutput::success(self.truncate_output(&texto)),
                        Err(falha) => ToolOutput::error(falha),
                    },
                )
            }
            Desfecho::NaoExecutou(e) => {
                // rg nao existe (no host, ou na imagem do sandbox): grep no
                // MESMO lugar — o fallback nunca troca container por host.
                let (programa, args) = match comando_do_fallback(
                    cfg!(target_os = "windows"),
                    query,
                    file_pattern,
                    context_lines,
                    max_results,
                ) {
                    Ok(comando) => comando,
                    Err(recusa) => return Ok(ToolOutput::error(recusa)),
                };
                let fallback = crate::sandbox_spawn::executar(
                    &self.sandbox,
                    Pedido {
                        tool: self.name(),
                        programa,
                        args: &args,
                        cwd,
                        env: &[],
                        timeout: self.timeout,
                    },
                )
                .await;

                match fallback {
                    Desfecho::Saida(output) => {
                        let stdout = String::from_utf8_lossy(&output.stdout);
                        let stderr = String::from_utf8_lossy(&output.stderr);
                        Ok(
                            match saida_do_fallback(&stdout, output.status.code(), &stderr, vazio) {
                                Ok(texto) => ToolOutput::success(self.truncate_output(&texto)),
                                Err(falha) => ToolOutput::error(self.truncate_output(&falha)),
                            },
                        )
                    }
                    Desfecho::NaoExecutou(e2) => Ok(ToolOutput::error(format!(
                        "Search failed (rg: {}, grep: {})",
                        e, e2
                    ))),
                    Desfecho::Recusado(motivo) => Ok(ToolOutput::error(motivo)),
                    Desfecho::Timeout => Ok(ToolOutput::error(format!(
                        "Search timed out after {}s",
                        self.timeout.as_secs()
                    ))),
                }
            }
            Desfecho::Recusado(motivo) => Ok(ToolOutput::error(motivo)),
            Desfecho::Timeout => Ok(ToolOutput::error(format!(
                "Search timed out after {}s",
                self.timeout.as_secs()
            ))),
        }
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_do_filtro;
#[cfg(test)]
mod tests_do_stderr;
