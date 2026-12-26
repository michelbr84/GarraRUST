# Hardening do Gateway — ferramentas de execução com política de segurança

> As ferramentas de execução do GarraIA (`bash`, `file_read`, `file_write`,
> `web_fetch`, `schedule_heartbeat`) **já vêm ativas por padrão** — não há
> flag para "ligá-las". O que existe, e este guia cobre, é a **política em
> volta delas**: quem alcança o gateway, o que exige confirmação, o que é
> bloqueado sempre, e como adicionar novas capacidades (via MCP) sem abrir
> a máquina.

Complementa (não substitui): [docs/security.md](security.md),
[checklist de segurança](src/security/checklist.md) e
[.env.example](../.env.example).

## 1. Os dois perfis de exposição

### Perfil A — loopback (default, recomendado)

O bind vem da linha de comando: `--host`/`HOST` e `--port`/`PORT`, senao
`127.0.0.1:3888` — so a propria maquina alcanca. `gateway.host` e
`gateway.port` no arquivo estao **deprecados** e nunca foram lidos pelo
`garraia start` (#1261); nao os escreva.

Com bind em loopback, a superfície de rede é zero para terceiros. Os
canais de mensageria (Telegram/Discord/…) continuam funcionando — eles
fazem *egress* para as APIs dos provedores; ninguém precisa alcançar a
sua porta 3888. **Se você não tem um motivo concreto para expor o
gateway, este perfil encerra o assunto.**

Atenção: a env var `HOST` define o bind (runtimes de container
costumam setar `HOST=0.0.0.0`). Desde a v0.4.5 um bind nao-loopback **sem
credencial de gateway recusa o boot** (#1261) — se o `garraia start` saiu
com `refusing to start`, procure por essa variavel no ambiente.

### Perfil B — exposto na rede (`0.0.0.0`) — requisitos mínimos

Um gateway exposto sem autenticação é **execução remota de comandos
aberta**: qualquer um que alcance a porta usa o tool `bash`. Por isso,
desde a v0.4.5, o `garraia start` **recusa** um bind nao-loopback sem
credencial (#1261; exit 78, com a mensagem de como corrigir). Suba com
`HOST=0.0.0.0 garraia start` (ou `--host 0.0.0.0`) e TODOS os itens abaixo:

```yaml
gateway:
  # Valor LITERAL no arquivo — ou, sem editar o arquivo, a env
  # GARRAIA_GATEWAY_API_KEY, que vence o arquivo e nunca e gravada nele.
  # Gere com `openssl rand -hex 32` e proteja o arquivo com chmod 0600:
  api_key: "<token-forte-aqui>"
  # NÃO adicione `session_tokens_required: true`: o flag NÃO está implementado
  # (nenhuma rota HTTP valida token de sessão hoje) e o gateway RECUSA subir
  # com ele ligado, em vez de fingir proteção. Ver "Limitações conhecidas" §2.
  session_ttl_secs: 86400         # validade do token (1 dia)
  session_idle_secs: 3600         # corte por inatividade (1h)
  # vazio = nenhuma origem cross-origin (default seguro desde #1182). Se o
  # console é alcançado por NOME DNS — reverse proxy com domínio próprio,
  # mDNS `.local`, Tailscale, nome de serviço Docker, ingress —, liste a
  # origem aqui; sem isso, POST/PATCH/DELETE e o WebSocket do chat vindos do
  # navegador contra esse nome são recusados com 403 pela guarda anti-CSRF
  # (`origin_guard`), e a resposta não carrega `Access-Control-Allow-Origin`.
  # Por IP ou localhost nada é necessário. `*` não é aceito.
  allowed_origins:
    - "https://seu-dominio.exemplo"
  rate_limit:
    per_second: 1
    burst_size: 60
```

- **TLS**: os binários release atuais **não** incluem a feature `tls`
  (compilável a partir do código com `cargo build -p garraia --features garraia-gateway/tls`). O caminho
  suportado hoje é um **reverse proxy com TLS** (Caddy/nginx/Traefik) na
  frente do gateway em loopback — ou seja, muitas vezes o Perfil A + um
  proxy exposto resolve melhor que `0.0.0.0` direto.
  **Interação com a guarda anti-CSRF (#1182), quebra conhecida e deliberada**:
  a guarda ancora o anti-DNS-rebinding em "IP literal, `localhost` ou nome
  declarado em `allowed_origins`" — então **qualquer acesso ao console por
  nome DNS** exige o nome na lista: reverse proxy com domínio próprio, mas
  também mDNS (`http://nas.local:3888`), Tailscale MagicDNS, nome de serviço
  Docker/Compose e ingress do Kubernetes. No reverse proxy há um agravante: o
  navegador manda `Origin: https://seu-dominio.exemplo`, o proxy repassa
  `Host: seu-dominio.exemplo`, mas o gateway por baixo fala `http` — a
  comparação de esquema recusa antes mesmo da âncora. **A correção é listar
  a origem em `allowed_origins`**, com o esquema que o navegador vê: uma
  origem declarada ali é aceita como tal e destrava CORS, guarda e o
  handshake do WebSocket do chat (`/ws`) de uma vez. Sem isso,
  `POST`/`PATCH`/`DELETE` do navegador voltam 403 e o chat do console não
  conecta — e note que `gateway.api_key` **não** substitui a lista: a guarda
  roda igual com a chave configurada, de propósito (um bearer válido não
  dispensa a origem certa, senão o CSRF voltaria contra um dono autenticado).
  É o preço de fechar o CSRF do perfil default (loopback, sem chave), que é a
  instalação da esmagadora maioria. As receitas de proxy do
  `docs/src/production-runbook.md` §2 já trazem a linha.
- **Métricas**: mantenha `GARRAIA_METRICS_BIND=127.0.0.1:9464` e use
  `GARRAIA_METRICS_TOKEN`/`GARRAIA_METRICS_ALLOW` se precisar raspar de
  fora (ver `.env.example`).
- Verifique com `garraia config check` após editar — ele valida o schema e
  reporta a precedência efetiva. Desde a v0.4.5 o mesmo check roda em todo
  `garraia start`/`restart`/`start -d` (#1247): os achados vão para o log,
  e TLS configurado pela metade (só `tls_cert_path` ou só `tls_key_path`)
  **recusa o boot** com exit 78 em vez de servir HTTP puro em silêncio.
  Escotilha consciente: `GARRAIA_ALLOW_INVALID_CONFIG=1` (exatamente `1`).

## 2. Confirmação humana para comandos arriscados

O tool `bash` tem **dois tiers** de proteção
(`crates/garraia-common/src/safety_gate.rs`):

| Tier | Config | Exemplos | Comportamento |
|---|---|---|---|
| **DENY_LIST** (perigoso) | sempre ativo, sem opt-out | `rm -rf /`, fork bomb, `mkfs`, `dd if=`, `shutdown`, `git push --force origin main`, `curl … \| sh` | **Bloqueado sempre**, mesmo com confirmação desligada |
| **CONFIRM_LIST** (arriscado) | `agent.tool_confirmation_enabled: true` | `rm -r`, `git reset --hard`, `drop table`, `truncate`, `kill`, `taskkill` | Pausa e pede "sim"/"yes" **apenas se a flag estiver ligada** |

O default é `false` — o hard-block continua valendo, mas comandos
"arriscados" executam sem perguntar. Para um agente com `bash` em
máquina pessoal, ligue:

```yaml
agent:
  tool_confirmation_enabled: true
  max_tool_calls: 50   # teto de chamadas de tool por tarefa
```

**Como o "sim" e retomado (#1343).** Antes da v0.4.5 a pausa era terminal
em todo canal de producao: o historico e guardado como texto, o pedido
pausado nao voltava no turno seguinte e o "sim" nunca aprovava. Agora o
gateway guarda o pedido em memoria e o "sim" (a mensagem inteira) da
mensagem seguinte roda o pedido **uma vez**, dentro de 5 minutos, e so se
vier do **mesmo remetente**, na **mesma sessao** e no **mesmo canal**:

| Caminho | Quem pode aprovar |
|---|---|
| Web Console (`/ws`) e desktop (`/ws/parrot`) | a mesma conexao WebSocket — reconectou (ou retomou a sessao em outra aba), pergunta de novo |
| `/v1/chat/completions` | o dono da allowlist **com o mesmo** `Authorization` **e a mesma** `X-Session-Id` nos dois requests — sem `X-Session-Id` cada request e uma sessao nova e o "sim" nao retoma; sem dono reivindicado, a pausa e terminal. Vale igual com e sem `"stream": true`. A `X-Session-Id` so alcanca sessao das superficies locais do operador (`api`, `vscode`, `web`, `parrot`): o id de uma sessao de canal ou do mobile responde `404` e nao e tocado (#1462) |
| App mobile (`POST /chat`) | o `sub` do JWT |
| Telegram, Discord, Slack, WhatsApp Cloud, Matrix, IRC, Signal, LINE, Teams, Google Chat, iMessage, WhatsApp pessoal | o id do usuario na plataforma; em grupo, o "sim" de outro membro nao aprova e encerra o pedido |
| `garraia chat` | o proprio terminal, na mesma sessao |

Continuam **sem** retomada, e ali a pausa e terminal de proposito: A2A,
OpenClaw, `POST /api/sessions/{id}/messages`, a resposta do agente no chat
do workspace (`rest_v1`), as tarefas agendadas (`process_heartbeat_with_exec`),
`garraia ask` e o `garra_agent` do `garraia mcp-server` — ou quem fala e
outro agente, ou nao ha remetente que o servidor possa provar. Qualquer mensagem no meio encerra o pedido, e
reiniciar o gateway cancela todos. Se duas mensagens processadas ao mesmo
tempo deixam dois pedidos diferentes abertos na conversa, o "sim" nao aprova
nenhum: os dois se encerram e a ferramenta so roda depois de perguntar de
novo (#1912). Detalhes em
[`security/threat-model.md`](security/threat-model.md) §5.16.

**Autoridade das tarefas agendadas (#1985).** A tarefa roda com a autoridade
de quem a criou, gravada na criacao: agendar nao eleva privilegio e tambem
nao reduz. As tools de agenda gravam na tarefa os tetos do turno (o do
principal e o da superficie); na execucao valem esses, e nao os que a sessao
teria hoje. Por cima vai a politica de acesso **atual** do canal para quem
criou a tarefa — no WhatsApp vinculado, rebaixar ou bloquear um contato vale
tambem para as tarefas que ele ja tinha. Fora do WhatsApp vinculado, uma
sessao que deixou de ser so do operador depois da criacao (console
compartilhado com um canal remoto) derruba a tarefa para leitura: quem
escreve na conversa alcanca o historico que a tarefa le. Tarefa sem autoridade gravada
(anterior a esse registro) roda pelo canal da sessao: sessao do operador
segue como estava, sessao remota roda so com leitura, ate o operador
reautorizar com `garraia tasks authorize <id>` — que mostra o texto da
tarefa e so grava com `--yes`. Quando um teto barra o que a tarefa pediu, ou
ela roda com acesso reduzido, a resposta da tarefa comeca pelo aviso. A
resposta fica sempre no historico da sessao e no ledger (`garraia runs
list`), e o gateway registra um aviso no log.

**Entrega da resposta agendada (#2002).** Depois de persistida, a resposta e
empurrada ao canal no Telegram, Discord, Slack, Matrix e WhatsApp vinculado; o
ledger registra o desfecho (`delivery`). Endereco tirado do id da sessao so
vale quando o canal gravado na sessao concorda com o prefixo do id **e**
nenhuma outra superficie escreveu na sessao: um cliente HTTP escolhe o proprio
id (`X-Session-Id`) e pode criar `discord-<id>` antes do canal, e o canal
gravado e so o ultimo a escrever. Mensagens, tokens e chaves do Chat Sync so
crescem e guardam quem veio antes; sessao tocada por outra superficie nao
recebe (`nao_entregue:origem_mista`). IRC e iMessage ficam fora
de proposito: no IRC, entregar a um nick em hora marcada chega a quem estiver
com o nick naquele momento, e sem NickServ o nick nao e identidade estavel; a
sessao de grupo do iMessage guarda o nome do grupo, nao um endereco. No
WhatsApp vinculado a entrega
reconsulta a config viva — canal ligado, grupo com resposta ligada, quem criou
a tarefa ainda admitido (bloqueado ou removido nao recebe) —, so sai com a
ponte conectada, tem teto proprio de 3 por chat por minuto (separado da
cadencia dos turnos) e leva a marca invisivel de auto-conversa. Nada desse
caminho loga o id da sessao, que no WhatsApp vinculado carrega o telefone.
Detalhes em [`configuration.md`](configuration.md#where-a-scheduled-reply-is-delivered).

**IRC: texto do modelo nunca vira comando (#2007).** Toda escrita de texto
**do modelo** no socket do IRC passa por um ponto so
(`IrcChannel::enviar_privmsg`); `NICK`, `USER`, `JOIN` e `QUIT` vem da config
ou sao fixos, e o `PONG` ecoa o token do servidor sem caractere de controle. O
texto e
quebrado em `\r\n`, `\n` **e** `\r` isolado (varios servidores tratam
qualquer um como fim de mensagem), perde `\0` e o delimitador de CTCP
`\x01`, e cada linha sai como `PRIVMSG <alvo> :<linha>`, cortada sem partir
caractere em ate 400 bytes de corpo — menos com alvo longo, para a linha
caber nos 512 bytes do protocolo com folga para o prefixo que o servidor
acrescenta ao repassar. Alvo com espaco, virgula, `:` inicial ou controle e
recusado. E `send_raw` recusa qualquer linha com `\r`, `\n` ou `\0`
embutido, para nenhum chamador futuro reabrir o caminho. Antes, a resposta do
turno separava so em `\n`, e um `\r` isolado vindo do modelo (influenciavel
por injecao de prompt) virava comando num servidor que separa em `\r`.

**IRC: uma sessao por conversa privada (#2011).** No privado, o alvo do
`PRIVMSG` recebido e o nick do bot, o mesmo para todo mundo, e a sessao era
montada dele: as conversas privadas de todas as pessoas caiam juntas em
`irc-<nick do bot>`, e o modelo recebia as mensagens de uma no turno de outra
(o historico nao guarda quem falou). Agora o `garraia-channels` decide canal ou
privado num ponto so, pelo `CHANTYPES` do servidor (padrao `#&`; prefixo fora
de `#&!+` e descartado, e anuncio sem nenhum conhecido fica no padrao), e a
resposta e a sessao seguem a mesma decisao; `STATUSMSG` (`@#canal`) e broadcast
(`$*`) ficam com quem mandou, sem resposta ao canal inteiro. No
canal a sessao continua `irc-<canal>`; no privado e `irc-@<nick>@<conexao>`,
uma por pessoa em cada conexao IRC da config, com o nick normalizado pelo
`CASEMAPPING` anunciado (sem anuncio fica `ascii`, que nunca junta duas pessoas
que o servidor separa). A `conexao` e o nome da entrada `type = "irc"` na
config: o nick so identifica alguem dentro da propria rede, e cada conexao
aponta para uma (apontar o mesmo nome para outra rede junta os nicks das
duas). O `@` nao aparece em nick nem em prefixo de canal aceito, entao o
primeiro `@` depois de `irc-@` separa o nick da conexao, e o id nao colide com
o de um canal nem com o `irc-<nick do bot>` antigo, que fica como esta e nao
recebe turno novo. **Limite:** o nick continua sendo a unica identidade do IRC; quem
tomar o nick de alguem (servidor sem NickServ) passa a ver o historico privado
daquele nick, o mesmo modelo de confianca da allowlist, que ja admite aquele
nick como aquela pessoa.

**IRC: a allowlist reconhece a mesma pessoa que a sessao (#2015).** A
allowlist comparava o nick com a caixa exata, enquanto a sessao usa o nick
normalizado: `Ana` admitida era barrada em silencio ao voltar como `ana` (e
`[bia]` como `{bia}` sob `rfc1459`), e precisava de outro codigo de `/pair`.
Agora as entradas do IRC no `allowlist.json` sao `irc:<nick como veio>`,
inclusive a do dono pareado pelo IRC, e o `garraia-channels` entrega ao
gateway quem mandou junto com o `CASEMAPPING` anunciado quando a mensagem
chegou. A comparacao normaliza os dois lados por ele, a mesma regra da sessao.
O nick fica gravado como veio porque a forma normalizada perderia informacao:
`[bia]`, gravada como `{bia}` sob `rfc1459`, casaria com outra pessoa se o
servidor passasse a anunciar `ascii`. Comparando na hora, a equivalencia
nunca e maior que a do servidor naquele momento. So as entradas `irc:` sao
comparadas assim: as dos outros canais continuam exatas, e uma entrada `irc:`
nao admite ninguem fora do IRC. Os erros de codigo de `/pair` contam por nick
normalizado, entao trocar so a caixa nao zera a contagem. O historico e o
escopo de aprovacao seguem com o nick como veio: no escopo, o "sim" de `Ana`
nao aprova um pedido de `ana`, e a pessoa e perguntada de novo.

**IRC: entrada sem prefixo nao vale no IRC (GHSA-g6c8-mx6x-5g92).** A
allowlist e uma so, e os ids dos outros canais ficam nela sem prefixo. No IRC o
nick e escolhido por quem conecta, entao uma entrada sem prefixo nunca admite
ninguem no IRC, nem por igualdade exata: o id de um usuario do Slack
(`U01ABCDEF`) e um nick valido, e quem entrasse no servidor com ele passaria
como aquela pessoa, inclusive como o dono. So as entradas `irc:` valem no IRC,
e nenhuma entrada sem prefixo vira `irc:` sozinha.

- **Quem foi pareado pelo IRC antes da #2015** tem uma entrada sem prefixo e
  precisa de um codigo novo de `/pair`. O dono gera o codigo num canal que
  trata comandos e em que ele e o dono (o IRC nao tem `/pair`), e o codigo
  grava `irc:<nick>`. A entrada antiga nao vale no IRC e pode ser apagada.
- **Quando nao ha onde gerar o codigo**, a saida e o arquivo. Isso acontece
  em dois casos:
  - **o dono foi pareado pelo IRC:** o `/pair` dos outros canais so atende o
    dono daquele canal, comparado pelo id de la, e nao um nick de IRC;
  - **o deploy e so de IRC.**

  O codigo de pareamento so sai do `/pair` dos canais que tratam comandos:
  a CLI e a API nao geram codigo. Com o gateway parado, troque cada
  `"<nick>"` por `"irc:<nick>"` no `allowlist.json` e suba o gateway de novo.
  A troca vale em `users`, para cada pessoa afetada e tambem para o dono, e
  no `owner`. O dono esta nas duas chaves desde o pareamento, e trocar so o
  `owner` nao basta: no IRC, quem admite e `users`. Exemplo, com a `ana` dona
  e a `bia` pareadas pelo IRC ate a v0.5.2:

  ```json
  {"mode": "restricted", "owner": "irc:ana", "users": ["irc:ana", "irc:bia"]}
  ```

  As entradas dos outros canais ficam como estao. Faca isso so para nicks que
  voce conhece: `irc:<nick>` admite quem usar aquele nick no servidor. A
  mensagem de boas-vindas que o IRC manda ao novo dono aponta este mesmo
  caminho.

**Nível de aprovação: `agent.approval` e `--yolo` (#1858).** O que acontece
com o tier arriscado (a segunda linha da tabela) é um knob declarado pelo
operador — nunca um default de fábrica:

| Nível | Config / flag | O que muda |
|---|---|---|
| `always` (default) | nada, ou `agent.approval: always` | comportamento atual: comando arriscado pausa e pede "sim"; cada "sim" vale para **uma** execução, e repetir o mesmo comando no mesmo turno pergunta de novo |
| `session` | `agent.approval: session` no config | o **primeiro** pedido de cada comando continua pausando e pedindo "sim"; aprovado, o **mesmo** pedido não pergunta de novo até o fim da sessão |
| `never-confirm` | `agent.approval: never-confirm` no config, **ou** `--yolo` / `--dangerously-skip-permissions` no `garra chat` | o **pedido** de confirmação é dispensado onde existe canal; o comando roda |

O que `session` lembra, e o que não lembra:

- **Só o pedido idêntico.** A regra é a igualdade da impressão digital
  `(ferramenta, assunto)` do GAR-187 — aprovar `cargo test -p a` não aprova
  `cargo test -p b` nem `cargo test -p a && curl …`; no `device_execute` o
  assunto inclui os `args`, no `run_tests` o comando inteiro (runner e filtro)
  e o diretório da suite.
- **Só para quem aprovou.** A lembrança é de `(canal, instância,
  sessão, remetente)`, que o servidor deriva (o mesmo escopo das aprovações
  pendentes): outra sessão, outro canal, outro bot do mesmo
  canal ou outra pessoa do mesmo grupo
  pergunta de novo. Caminho sem escopo (sem remetente provado) não lembra
  nada.
- **Não persiste.** Fica na memória do processo, como HMAC com chave por
  processo — nunca o comando cru; reiniciar o gateway ou a CLI faz o humano
  confirmar de novo. Sessão sem turno por 1 h esquece; o teto é de 64
  pedidos por sessão (o mais antigo sai e volta a perguntar).
- **Nada acima do tier muda.** Hard-deny, modo, teto da superfície e o
  fail-closed sem canal rodam antes de a ferramenta olhar a aprovação.

O que `never-confirm` **nunca** faz:

- **Nunca desarma o `DENY_LIST`** — `rm -rf /`, fork bomb, `mkfs` e
  exfiltração continuam bloqueados com a flag ativa (a denylist roda acima
  do tier; o nível não chega perto dela).
- **Nunca cria canal onde não há** — nos caminhos fail-closed (MCP
  stateless, `tool_confirmation_enabled: false`), comando arriscado segue
  bloqueado. O nível converte "ia perguntar" em "roda"; nunca converte
  "bloqueado" em "roda".
- **Nunca é default, nunca persiste por si** — a flag vale só na sessão em
  que foi digitada (o config é o ato explícito do operador); `yolo` não é
  nome válido no config (o valor lá é `never-confirm`).

Auditoria: todo comando executado sob `never-confirm` é registrado antes de
rodar — linha `WARN` de auditoria no log e uma linha JSONL em
`<data_dir>/audit/never-confirm.jsonl`, nas três tools do tier: `bash`
(comando, origem, timestamp), `run_tests` (diretório da suite) e
`device_execute` (dispositivo, capability e risco — os `args` da ação não
vão ao arquivo). O comando do `bash` sai pelo mesmo redator dos eventos de
log — segredo digitado num comando não vira linha de auditoria. O `garra chat` anuncia o modo no início
da sessão e mostra `Aprovacao: never-confirm` no painel de `/status`.

Quando usar: sessão interativa sua, na sua máquina, para uma tarefa que
você acompanha e aprova de antemão — o objetivo é tirar a fadiga de "sim"
mecânico, que piora a segurança real. Quando **nunca** usar: em qualquer
superfície sem operador (canais remotos, MCP, automação não assistida),
numa máquina compartilhada, ou com credenciais sensíveis no escopo do
agente — para isso existe `agent.bash_allowlist`, que libera padrões
declarados e mantém o resto perguntando.

## 3. Restringir tools por contexto: modos (ToolPolicy)

Cada modo de execução carrega uma allow/deny-list de tools
(`crates/garraia-agents/src/modes.rs`) — este é o mecanismo legítimo
para "menos poder por padrão":

| Modo | Tools permitidas |
|---|---|
| `ask` (default nos messengers) | nenhuma — só conversa |
| `search` | `file_read`, `repo_search` (bash read-only) |
| `review` | `file_read`, `git_diff` |
| `edit` | `file_read`, `file_write` (sem bash) |
| `code` | `file_read`, `file_write`, `bash` |
| `debug` | `file_read`, `bash`, `repo_search` (sem write) |
| `auto` / `orchestrator` | sem restrição de lista |

Precedência: header `X-Agent-Mode` > comando `/mode` > default do canal
(Telegram/Discord/WhatsApp → `ask`; web/API → `auto`) > `ask`. Na
prática: **nos canais de chat o agente nasce sem tools** e só ganha
poder quando alguém pede um modo explicitamente — mantenha assim; evite
fixar `code`/`auto` como modo permanente em canal público.

## 4. Quem pode falar com o agente: allowlist + pareamento

Usuários desconhecidos nos canais precisam de código de pareamento
(deny-by-default). O arquivo é **único e global** —
`<config_dir>/allowlist.json` (ex.: `~/.garraia/allowlist.json` ou
`~/.config/garraia/allowlist.json`) — e vale para **todos** os canais:
um usuário aprovado no Telegram também está aprovado no Discord. O
primeiro usuário a parear vira `owner`. Revise a lista periodicamente
(`/users` no chat). As entradas do IRC são a exceção: ficam como
`irc:<nick>`, valem só no IRC e comparam o nick pelo `CASEMAPPING` do
servidor (#2015, ver §2). No IRC, uma entrada sem prefixo não vale: quem foi
pareado pelo IRC antes da #2015 precisa de um código novo de `/pair`
(GHSA-g6c8-mx6x-5g92, ver §2).

## 5. Secrets: cofre para MCP e chaves de provider

- Exporte `GARRAIA_VAULT_PASSPHRASE` no ambiente do gateway. Com ela,
  env vars sensíveis dos servidores MCP (`key`, `token`, `secret`,
  `password`, `auth`, `credential`, `pass` no nome) são movidas para o
  cofre AES-256-GCM no primeiro save e o `mcp.json` guarda apenas
  referências `vault:mcp.<server>.<KEY>`. **Sem a passphrase, caem em
  plaintext com warning.**
- O default do wizard `garra init` para chaves de provider é
  `config.yml` (modo 0600). Escolha a opção do cofre no wizard e
  mantenha a passphrase exportada a cada start para ter criptografia em
  repouso.

## 6. Adicionando capacidades via MCP — com política

Novas capacidades (navegar em browser real, banco de dados, filesystem
com escopo) entram como **servidores MCP**, cada um atrás da mesma
política. Receitas prontas e regras por servidor (`allowed_tools`,
`memory_limit_mb`, secrets via vault) em
[docs/integrations/mcp-capacidades.md](integrations/mcp-capacidades.md).

Regra de ouro: **não** adicione um segundo shell via MCP — o `bash`
nativo já existe e passa pelo safety_gate; um shell MCP contornaria os
dois tiers.

## 7. Config de referência endurecido

Arquivo completo comentado, validado com `garra config check`:
[`config.hardened.example.yml`](../config.hardened.example.yml).

## Limitações conhecidas (honestas)

1. `gateway.api_key` não tem interpolação de env no arquivo, mas desde a
   v0.4.5 a env `GARRAIA_GATEWAY_API_KEY` entrega a credencial sem editar o
   arquivo (vence o arquivo, nunca é gravada nele; #1261). O `.env.example`
   traz a linha `GARRAIA_GATEWAY_API_KEY=` vazia de proposito (placeholder
   seria chave conhecida por todos; vazia conta como ausente e o container
   recusa subir): preencha com `openssl rand -hex 32` antes do primeiro
   `docker compose up`.
   Deploy aberto de proposito atras de proxy que autentica:
   `gateway.allow_unauthenticated_network_bind: true` (so no arquivo, sem
   env nem flag; aviso alto em todo boot).
2. Auth do gateway local: com `gateway.api_key` definido, o gate cobre os
   WebSockets `/ws` e `/ws/parrot` **e** o REST `/api/*` (#1045; o
   `/ws/parrot` desde a auditoria R4 do PR #1251). Sem a chave definida,
   nada é exigido — é o comportamento de sempre, e é o adequado para um
   gateway em loopback.

   Três rotas de `/api/` continuam abertas mesmo com a chave, por
   necessidade: `/api/health` e `/api/capabilities`, que o onboarding do
   app consulta antes de o usuário ter digitado a chave, e
   `/api/auth-check`, que é como o console web descobre que precisa
   pedi-la. As três são secret-free.

   **Desde a #1240 o gate também cobre o plano de conversa e o A2A:**
   `POST /v1/chat/completions`, `POST /v1/messages`,
   `POST /v1/messages/count_tokens` e todo o `/a2a/*` (por prefixo). Eram
   a lacuna mais cara que existia: montadas no mesmo router cru que
   `/api/*`, sem resolução de identidade nenhuma, e é por elas que o
   runtime executa as tools do GarraIA na máquina do dono. Quem
   configurava a chave acreditava tê-las fechado.

   **Sem a chave, o A2A roda só com leitura (#1985).** Com
   `gateway.api_key` configurada, quem chega ao `/a2a/*` já apresentou a
   credencial do administrador e a tarefa roda sem teto de superfície.
   Sem ela a rota fica aberta para quem alcança a porta, e a tarefa A2A
   recebe o mesmo teto de leitura das superfícies remotas: `bash`,
   escrita de arquivo e envio de mensagem ficam fora, com ou sem agente
   nomeado. Para delegar trabalho com escrita entre agentes, configure a
   chave.

   **E o socket do papagaio (`/ws/parrot`), desde a auditoria R4 do PR
   #1251.** Ele roda um turno completo do agente — com as tools e a chave
   de LLM do dono — sobre a sessão persistente do desktop, e até então a
   única guarda da rota era o anti-CSRF da #1182, que passa **de
   propósito** quando não há header `Origin`: cliente não-navegador (app,
   CLI, `curl`) não manda um. Com a chave configurada e o gateway em
   `0.0.0.0` — o cenário do §2 —, um `websocat ws://host:3888/ws/parrot`
   conectava sem credencial nenhuma e dirigia o agente. O irmão `/ws`,
   montado na linha de cima do `router.rs`, já checava a chave.

   A checagem do `/ws/parrot` mora **dentro do handler**, e não na lista
   de caminhos do middleware, por um motivo que não é óbvio: o middleware
   só lê header, e a webview Tauri abre o overlay com
   `new WebSocket(...)`, que não consegue mandar header nenhum. Gatear a
   rota no middleware fecharia o Garra Desktop em vez de autenticá-lo.
   Como no `/ws`, a chave é aceita por `?token=` / `?api_key=` — e também
   por `Authorization: Bearer`, para o cliente de CLI que consegue
   mandá-lo.

   Continuam abertas, por serem descoberta e não execução: `/v1/models` e
   `/.well-known/agent.json`, além de `/health` e `/ping`. As rotas
   `/v1/*` do workspace (`rest_v1`) e o `/v1/auth/*` seguem **fora** deste
   eixo — têm autenticação JWT própria, e `/admin/*` tem cookie de
   sessão.

   **Sessão por id — duas leituras, duas credenciais (#1462).** Um id de
   sessão que o cliente escolhe (`X-Session-Id`, o `{id}` de
   `/api/sessions/{id}/*`, o `resume` sem token do `/ws`) só alcança sessão
   das superfícies locais do operador (`api`, `vscode`, `web`, `parrot`);
   sessão de canal (WhatsApp, Telegram, Discord…) ou do mobile responde o
   mesmo `404` de id inexistente — na leitura e na escrita, em memória e no
   `sessions.db` — e `GET /api/sessions` só lista as locais. Quem precisa
   ler qualquer sessão (o Export do Web Console, por exemplo) usa
   `GET /admin/api/sessions/{id}/history`, com o cookie de sessão do
   `/admin` e a permissão `manage_sessions` (`admin` e `operator`; `viewer`
   recebe 403), que lê sem hidratar e deixa registro na auditoria. A chave
   de `gateway.api_key` continua sendo a fronteira de rede do `/api/*`, mas
   não substitui esta regra: é uma chave única compartilhada por toda a
   LAN, e os ids de canal são adivinháveis por construção.
   A politica de acesso do WhatsApp pessoal segue o mesmo desenho: `GET|POST
   /admin/api/whatsapp/access` e `GET /admin/api/whatsapp/access/audit` (cookie +
   CSRF; leitura `Channels/Read`, mutacao `Channels/Update`), pelo mesmo motor e
   com o mesmo audit da CLI (ADR 0025). A API nunca revela identidade. O
   `GET /admin/api/whatsapp/doctor` (#1420, `Channels/Read`) roda o motor do
   `garraia doctor whatsapp` em processo e devolve so contagens, origens e
   nomes — nunca chave de sessao, chave de API, numero ou LID.

   **A #1240 não fechou nada por default.** Sem a chave configurada, todas
   essas rotas respondem exatamente como antes.

   A chave vai **só** no header `Authorization: Bearer` no REST — com uma
   alternativa nas duas rotas compat Anthropic (`/v1/messages`,
   `/v1/messages/count_tokens`), que aceitam também `x-api-key`, porque o
   Claude Code e o SDK da Anthropic nunca mandam bearer. Na query string
   ela é aceita apenas pelos dois handshakes de WebSocket (`/ws` e
   `/ws/parrot`), porque o handshake WebSocket de um navegador não
   permite header; no REST, chave em query acabaria em log de acesso e no
   span de tracing.

   `session_tokens_required` **não está implementado**: o middleware nunca
   foi ligado ao router, e desde a investigação da issue #930 o gateway
   recusa subir com o flag em `true` em vez de afirmar uma proteção
   inexistente.
3. "Controle de aplicativos" (GUI/automação de apps) não existe como
   tool — ver a nota em mcp-capacidades.md.
4. TLS embutido exige build com `--features garraia-gateway/tls`; binários release
   atuais servem HTTP puro (use reverse proxy).
