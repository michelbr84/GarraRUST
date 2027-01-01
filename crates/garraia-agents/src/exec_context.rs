//! O que o chamador sabe sobre a execução e o runtime precisa saber (#982, #980).
//!
//! # Por que um struct, e não mais dois `Option<&str>`
//!
//! O `process_message_with_agent_config` já tinha dez parâmetros e dois
//! `#[allow(clippy::too_many_arguments)]`. Acrescentar modo e diretório faria
//! doze, e a #986 (modos customizados) traria mais um. Um struct com `Default`
//! para o caso vazio para essa progressão: os treze chamadores passam
//! `&ExecContext::default()` quando não têm nada a dizer, e quem tem algo
//! preenche só o campo que conhece.

/// Contexto de execução de um turno.
// Sem `Eq`: o perfil customizado carrega `ModeLlmConfig`, que tem `f64`
// (temperatura, top_p). `PartialEq` basta para os testes compararem contextos.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ExecContext {
    /// O modo que o usuário escolheu para esta sessão, se escolheu.
    ///
    /// **`None` não é "modo Ask"** — é "não escolheu", e a diferença é o que
    /// impede uma regressão grande. O default do [`crate::modes::AgentMode`] é
    /// `Ask`, e o perfil de `ask` nega `file_write`. Se sessão sem modo
    /// resolvesse para `Ask`, ligar a política do #988 quebraria `file_write`
    /// por padrão em **todo** canal — inclusive o CLI, que nunca seta modo.
    ///
    /// O critério de aceite da #988 pede que "o comportamento padrão não seja
    /// regredido", e o comportamento padrão de hoje é: sem política. Então
    /// `None` continua significando sem política.
    /// # Deduzir nao e consentir
    ///
    /// Este campo carrega o modo que o **usuario escolheu** — nunca o que
    /// alguem deduziu por ele. O gateway tem um auto-router (GAR-227) que
    /// classifica a mensagem e grava o modo na sessao; encher este campo com
    /// aquele valor faria a politica de ferramenta valer sem escolha, e quem
    /// nunca digitou `/mode` perderia `file_write` porque a heuristica achou
    /// que a pergunta parecia busca. A auditoria do #988 pegou exatamente
    /// isso.
    ///
    /// Quem preenche daqui do gateway usa
    /// `AppState::chosen_agent_mode_for`, que le a escolha e ignora a
    /// deducao.
    pub agent_mode: Option<String>,

    /// O perfil ja resolvido de um **modo customizado** (#986).
    ///
    /// Modo customizado mora no banco (`custom_modes`), e nem todo chamador do
    /// runtime tem banco — a CLI monta o proprio `AgentRuntime`. Entao quem tem
    /// o banco resolve e passa o perfil pronto; quem nao tem passa `None` e o
    /// nome em [`Self::agent_mode`] resolve pelos modos nativos, como sempre.
    ///
    /// Quando presente, **vence** o nome: um modo customizado ja carrega o
    /// perfil do seu `base_mode` com os overrides aplicados, entao reinterpretar
    /// o nome desfaria justamente o que o usuario customizou.
    pub custom_profile: Option<crate::modes::ModeProfile>,

    /// O objetivo declarado da sessao (#983).
    ///
    /// O criterio de aceite pede que "o runtime receba o objetivo
    /// **explicitamente**, sem depender apenas de texto concatenado no prompt".
    /// Por isso e um campo, e nao uma string que alguem grudou na mensagem: o
    /// runtime decide onde ele entra, e da para testar que entrou.
    pub goal: Option<String>,

    /// Diretório contra o qual caminho relativo de ferramenta é resolvido.
    ///
    /// **Isto não é um sandbox**, e a #980 promete que é. Ver
    /// [`crate::tools::tool_context`]: o `resolve_tool_path` rejeita `..` e
    /// junta relativo com este diretório, mas não canonicaliza nem confina —
    /// caminho absoluto passa igual, antes e depois. E o `bash_tool` ignora
    /// este campo por completo.
    pub working_dir: Option<String>,

    /// Quem pode aprovar, no proximo turno, um pedido de confirmacao que
    /// pausar este (#1343).
    ///
    /// **Opt-in.** `None` e o comportamento de antes: a aprovacao so vem do
    /// historico (`detect_confirmation_approval`), e nos canais que guardam
    /// o historico como texto a pausa e terminal. Com `Some`, o runtime
    /// grava o pedido pausado em memoria e, no turno seguinte, so o mesmo
    /// remetente, na mesma sessao e no mesmo canal, dentro do prazo, aprova
    /// — uma vez. O historico deixa de ser consultado para aprovar, entao
    /// marcador copiado ou forjado nele nao pesa. Ver
    /// [`crate::tools::pending_approval`].
    ///
    /// Quem preenche precisa de um remetente derivado pelo servidor, nunca
    /// um valor que o cliente escolhe.
    pub approval_scope: Option<crate::tools::pending_approval::ApprovalScope>,

    /// Quando a mensagem deste turno chegou ao servidor (#1912).
    ///
    /// Um canal que atende uma mensagem por vez deixa na fila a que chega
    /// durante um turno. Se esse turno pausa num pedido de confirmacao, um
    /// "ok" que ja estava na fila foi escrito antes de o pedido existir, e
    /// nao pode aprova-lo. `None` = o canal nao enfileira: cada mensagem abre
    /// o proprio turno ao chegar, e nao ha o que comparar.
    pub mensagem_recebida_em: Option<std::time::Instant>,

    /// O teto do principal (#1391/#1392): a politica que o modo desta sessao
    /// nao pode exceder — o nivel `chat|read|full` e o `write on|off` de quem
    /// fala, compilados em classes. `None` = sem teto (todo canal que nao
    /// tem principal com politica propria, a CLI inclusive).
    pub teto: Option<crate::modes::TetoDeCapacidades>,

    /// O teto da superficie (#1665 e follow-up de fronteira): a camada que
    /// reflete a prova (ou ausencia) de operador da SESSAO, aplicada em todo
    /// turno e que nenhuma outra camada pode ampliar.
    ///
    /// Quem constrói o contexto DECLARA a base de confianca: o construtor
    /// central do gateway (`AppState::exec_context_for_*`, que consulta
    /// `sessao_do_operador`), o operador local ([`Self::operador_local`]) ou a
    /// credencial de operador validada ([`Self::com_credencial_de_operador`]).
    /// Os wrappers de conveniencia SEM contexto usam
    /// [`Self::sem_prova_de_operador`] (fail-closed) — nenhum caminho sem
    /// contexto prova privilegio em silencio. `Default` mantem `None` porque
    /// contexto explicito e uma decisao do chamador; a guarda de fiacao do
    /// gateway reprova qualquer `ExecContext::default()` novo em producao fora
    /// da lista declarada.
    pub teto_da_superficie: Option<crate::modes::TetoDeCapacidades>,

    /// Camadas VIGENTES (#1985): a politica de HOJE para quem criou uma
    /// tarefa agendada cuja autoridade foi gravada na criacao. So a execucao
    /// de tarefa agendada preenche; compostas por E com as duas camadas
    /// acima em `ToolGate`, entao so tiram. E o que faz rebaixar ou bloquear
    /// um contato valer tambem para as tarefas que ele ja tinha agendado.
    pub tetos_vigentes: Vec<crate::modes::TetoDeCapacidades>,
}

impl ExecContext {
    /// Só o modo — o caso dos canais, que sabem a sessão mas não um diretório.
    pub fn with_mode(agent_mode: Option<String>) -> Self {
        Self {
            agent_mode,
            ..Self::default()
        }
    }

    /// Contexto com um perfil de modo customizado ja resolvido (#986).
    ///
    /// `nome` e guardado junto porque a mensagem de recusa e o `/stats` querem
    /// o nome que o usuario deu, e nao o do modo base.
    pub fn with_custom_profile(nome: String, profile: crate::modes::ModeProfile) -> Self {
        Self {
            agent_mode: Some(nome),
            custom_profile: Some(profile),
            ..Self::default()
        }
    }

    /// O mesmo contexto, com a hora em que a mensagem do turno chegou. Ver
    /// [`Self::mensagem_recebida_em`].
    pub fn com_mensagem_recebida_em(mut self, quando: std::time::Instant) -> Self {
        self.mensagem_recebida_em = Some(quando);
        self
    }

    /// Só o diretório — o caso do CLI antes de ler modo.
    pub fn with_working_dir(working_dir: Option<String>) -> Self {
        Self {
            working_dir,
            ..Self::default()
        }
    }

    /// Contexto SEM prova de operador: o teto de leitura da superficie. E o
    /// que os wrappers de conveniencia do runtime constroem — caminho sem
    /// contexto prova o MINIMO, nunca privilegio administrativo.
    pub fn sem_prova_de_operador() -> Self {
        Self::default().sem_credencial_de_operador()
    }

    /// O mesmo teto de leitura de [`Self::sem_prova_de_operador`], aplicado a
    /// um contexto JA montado (perfil de agente nomeado, diretorio): o resto
    /// do contexto fica, a camada da superficie fecha. E o par de
    /// [`Self::com_credencial_de_operador`] para a rota que so exige
    /// credencial quando ela esta configurada — sem credencial exigida,
    /// ninguem provou ser operador.
    pub fn sem_credencial_de_operador(mut self) -> Self {
        self.teto_da_superficie = Some(crate::modes::TetoDeCapacidades::sem_prova_de_operador());
        self
    }

    /// Confianca LOCAL declarada (CLI e ferramentas do proprio host): o
    /// operador da maquina, sem superficie remota. Zera o teto da superficie —
    /// explicitamente, nunca em silencio.
    pub fn operador_local(mut self) -> Self {
        self.teto_da_superficie = None;
        self
    }

    /// Credencial de OPERADOR validada pelo gateway (bearer `api_key` em
    /// `/a2a/*` e no MCP HTTP): o chamador carrega a mesma credencial do
    /// administrador. Zera o teto da superficie, explicitamente. So vale onde
    /// a rota EXIGIU a credencial: o A2A, que tambem atende com o gateway sem
    /// `api_key`, usa [`Self::sem_credencial_de_operador`] nesse caso.
    pub fn com_credencial_de_operador(mut self) -> Self {
        self.teto_da_superficie = None;
        self
    }
}
