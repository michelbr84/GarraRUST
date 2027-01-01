# TODO

Status operacional do backlog do GarraIA/GarraRUST. Este arquivo complementa
`ROADMAP.md`: o roadmap guarda a direção de produto; este TODO registra o que
foi concluído, o que ficou parcial ou adiado, decisões tomadas e próximos passos
curtos para a próxima sessão autônoma.

**Atualizado:** 2026-12-22 (America/New_York) — estado real do programa Garra Setup e da v0.5.6; histórico anterior preservado.

> O Linear foi descontinuado em 2026-08-18; o planejamento vive no tracker
> interno. Menções a "Done in Linear", "In Review" ou "issues Linear" nas seções
> históricas abaixo são registro da época, não estado atual. IDs `GAR-xxx`
> permanecem como identificadores históricos.

## Próxima entrega de produto — Garra Setup v0.6.0

Escopo do pedido de 2026-12-06: [épico #2083](https://github.com/michelbr84/GarraRUST/issues/2083) e [plan 0368](plans/0368-garra-setup-v0.6.0.md). **Estado em 2026-12-22: 9 das 13 issues de implementação fechadas; v0.6.0 não publicada.**

- **Fechadas:** S01 [#2084](https://github.com/michelbr84/GarraRUST/issues/2084), S02 [#2085](https://github.com/michelbr84/GarraRUST/issues/2085), S03 [#2086](https://github.com/michelbr84/GarraRUST/issues/2086), S05 [#2088](https://github.com/michelbr84/GarraRUST/issues/2088), S06 [#2089](https://github.com/michelbr84/GarraRUST/issues/2089), S08 [#2091](https://github.com/michelbr84/GarraRUST/issues/2091), S09 [#2092](https://github.com/michelbr84/GarraRUST/issues/2092), S10 [#2093](https://github.com/michelbr84/GarraRUST/issues/2093) e S13 [#2096](https://github.com/michelbr84/GarraRUST/issues/2096) (o gate de release; a release em si ainda não rodou por ele).
- **Abertas:** S04 [#2087](https://github.com/michelbr84/GarraRUST/issues/2087) (credenciais; resta o aceite em cofre bloqueado e reboot reais), S07 [#2090](https://github.com/michelbr84/GarraRUST/issues/2090) (depende do serviço Garra Cloud), S11 [#2094](https://github.com/michelbr84/GarraRUST/issues/2094) (pacotes gráficos Linux) e S12 [#2095](https://github.com/michelbr84/GarraRUST/issues/2095) (DMG assinado e notarizado depende de credencial Apple; teste em Mac físico dispensado pelo dono em 2026-12-22, com o recorte de CI declarado em `docs/setup/matriz-plataformas.md`).
- **Decisão do dono em 2026-12-29:** Garra Cloud (S07, #2090) e reboot real do SO (S04, #2087) saem da promessa da v0.6.0; as duas issues seguem abertas. Para o corte ainda faltam as evidências de `canais` (Telegram, WhatsApp e app) e `modalidades` (local e online), e regerar as demais no commit final.
- Fechar o épico somente após publicação e verificação dos artefatos.

Dependências externas: contrato de conexão Garra Cloud, assinatura Windows/Apple e publicação do site de download. Manter bloqueios explícitos; não concluir com mock/QR/health ou remover requisitos para produzir verde.

## Linha estável — v0.5.6 aguardando tag

O PR [#2352](https://github.com/michelbr84/GarraRUST/pull/2352) (wasmtime 51.0.2, RUSTSEC-2026-0691/0692/0693) entrou na `maint/v0.5` em 2026-12-22, commit `aaa89b4b`. A v0.5.5 publicada ainda carrega o wasmtime 51.0.1. Falta, nesta ordem: dogfood de instalação limpa e de upgrade 0.5.5 → 0.5.6, tag `v0.5.6` nesse commit (ação do dono) e levar a seção `[0.5.6]` do `CHANGELOG.md` e as páginas da wiki para a `main`.

## Release v0.4.9 — 2026-10-15

Primeira release grande depois da correção v0.4.7. Duas frentes — direitos dos
titulares de dados e delegação de tarefas pelo MCP HTTP — mais uma varredura de
advisories de dependências e a faixa de correções de confiabilidade.

- **O que entrou.**
  - **Direitos dos titulares de ponta a ponta no gateway.** `GET /v1/me/export`
    passa a incluir o conteúdo pessoal do titular em todos os grupos (mensagens,
    menções, arquivos, memórias, tarefas) numa transação que reaponta a GUC de
    tenant por grupo e declara `exclusions`/`truncated_sections`; `PATCH /v1/me`
    registra a troca de e-mail como `pending` (aplicação é passo manual do
    operador, sem oráculo de enumeração); `DELETE /v1/me` enfileira o apagamento
    com carência de 30 dias, executado pelo `account_purge_worker` sob o role
    dedicado `garraia_purge` (migration 034, só `EXECUTE` nas quatro funções
    `SECURITY DEFINER`, sem `BYPASSRLS`); `POST /v1/me/anonymize` já estava no
    lugar.
  - **Gateway MCP HTTP ganha delegação.** `garra_ask` (#1612), orquestradores
    externos com identidade por env e política por orquestrador (#1613),
    `garra_agent` (#1615) e redação extensível por regex do operador
    (`gateway.mcp_http.redact_patterns`, #1635) — tudo desligado por padrão e com
    orçamento próprio. Os itens 2–4 da #1626 (teto dinâmico do schema de
    `garra_agent` e teste de contrato do bash pela ponte) entraram junto.
  - **Segurança.** Varredura de advisories (#1630) e atestação de proveniência por
    asset (#1606); request-path do gateway negando `unwrap()`/`expect()` (#1569);
    fixture de Postgres destravando 10 testes de integração no CI (#1570).
  - **CLI e desktop.** `garra uninstall` remove a CLI da máquina (sem número de
    issue no CHANGELOG); o desktop ganha DMG no macOS e `latest.json` assinado
    para o updater do app (#1568).
  - **Confiabilidade.** Workers de uploads e recorrência voltam a varrer (advisory
    lock por sessão, #1611); timeout do LLM por provider (#1593); retry de rede no
    GetMe do Telegram (#1594); allowlist do bash avaliando encadeamento por
    segmento (#1592); `garraia doctor mcp` validando a subida do servidor MCP
    (#1595); `garra update`/`rollback` saindo com 70 na falha (#1603); `.env` lido
    só do diretório atual (#1604); `GARRAIA_CONFIG_DIR` inválida caindo no padrão
    com aviso (#1620).
  - **Remoção.** Rascunhos legais e de precificação saem do repositório público
    após a auditoria de exposição (#1616); versões finais publicam em garraia.org.

- **Decisões.**
  - **Advisories fechados sem exceção no `deny.toml`:** nenhum `RUSTSEC` foi
    silenciado por allowlist — todos resolvidos por bump ou troca de crate.
  - **`serde_yaml` → `serde_norway` 0.9.42** (mesma API) para tirar do grafo o
    `unsafe-libyaml` arquivado (RUSTSEC-2024-0449).
  - **PRs do Dependabot substituídos por um PR consolidado** de dependências, em
    vez de mergear um a um.
  - **#1635 (redação por regex do operador) entrou antes do tag**, como item 4 da
    #1626.
  - **Item 1 da #1626 (jail por orquestrador) fica para a v0.4.10**, por decisão
    do dono de 2026-10-10.

- **Wiki.** As páginas v0.4.8 e v0.4.9 foram escritas nesta rodada — a v0.4.8
  tinha sido pulada (`wiki/Novidades-v0.4.9.md` / `wiki/Whats-New-v0.4.9.md`).

### Fica aberto, com bloqueio nomeado

| Item | Bloqueio |
| --- | --- |
| #1636 (assistente de primeiro uso no desktop) | P1, próximo ciclo |
| #1626 item 1 (jail por orquestrador) | R4; adiado para a v0.4.10 por decisão do dono (2026-10-10) |
| #1575, #1574, #1565 (revisão legal, LIA, tabletop, decisões comerciais) | bloqueio jurídico/humano — não fechável por engenharia |

## Release v0.4.8 — 2026-10-07

Release com segurança no topo, cortada antes da v0.4.9. Destaques do CHANGELOG
`[0.4.8]`:

- **Modo `HostComAllowlist` do bash no host** (#1272): a `agent.bash_allowlist`
  vira fronteira real, com a denylist do `safety_gate` sempre na frente; aspas
  passam a proteger a prosa do argumento (#1579).
- **`wasmtime` 48.0.2 → 49.0.2 em dois passos, fechando onze advisories** (quatro
  no 49.0.1, que eleva o MSRV para 1.96; sete no 49.0.2, que não eleva — #1524,
  #1559).
- **O Web Console fecha o que a v0.4.7 adiou**: página global Agents &
  Permissions (#1433) e export/import da política de acesso do WhatsApp (#1435).
- **Os seis canais que o README já anunciava voltam a contar**, badge em 11
  (#1567); resolução de provider LLM endereçando o perfil certo, com fallback e
  SSE corrigidos (#1540, #1541, #1554).
- **Operação e qualidade**: `restart` recusa daemon órfão sob systemd (#1542);
  piso de cobertura de 70% que reprova o build, baseline do ratchet re-medido em
  72,00% (#1566); `telegram_send_voice` (#1557) e sonda de saúde do Chatterbox
  corrigida (#1538).

- **A wiki da v0.4.8 só foi escrita agora.** A página de novidades foi pulada no
  momento do release e só saiu nesta rodada, junto com a da v0.4.9
  (`wiki/Novidades-v0.4.8.md` / `wiki/Whats-New-v0.4.8.md`).
- **Garra Mobile não teve bump de versão na v0.4.8**: o APK saiu como `0.4.7+11`;
  na v0.4.9 vai para `0.4.9+12`.

## Release v0.4.7 — 2026-09-28 (correção)

A v0.4.6 saiu com um bug que só apareceu em produção: o **lote paralelo de
ferramentas furava o orçamento de execução e derrubava o turno** depois de tudo
já ter rodado (#1523). O fix entrou na `main` em 2026-09-28, mas a tag `v0.4.6`
aponta para o commit **anterior** a ele — quem instalou a v0.4.6 continuava com
o bug. O runbook proíbe reutilizar tag publicada (`docs/releasing.md` §Rollback),
então a saída é cortar a versão seguinte.

- **Decisão do dono (2026-09-28):** levar o fix aos usuários numa versão nova
  próxima, em vez de esperar o escopo planejado. Como Cargo exige semver de três
  partes, não existe `0.4.6.1` — o número é `v0.4.7`.
- **Conteúdo da v0.4.7:** o fix do #1523, mais o que já estava verde na `main`
  desde o corte da v0.4.6 — presets nomeados de permissão (#1434) e as famílias
  `utoipa` 6 (#1526) e `opentelemetry` 0.33 (#1527) atualizadas em bloco, com
  grupos novos no `dependabot.yml`.
- **A v0.4.6 publicada não foi tocada:** tag, Release e os 55 assets seguem
  exatamente como saíram.
- **Consequência de roadmap:** o número `v0.4.7` era um milestone com escopo
  planejado. A #1434 saiu e está fechada; **#1433 e #1435 continuam abertas** e
  migram para o milestone seguinte — não foram fechadas para zerar contagem.

### Fica aberto, com bloqueio nomeado

| Item | Bloqueio |
| --- | --- |
| #1433 (página global Agents & Permissions), #1435 (import/export de políticas) | escopo: território R4 de permissões, exige `security-auditor`; adiadas por decisão do dono |
| Linhas D2/D4/D5/D6/D10 do dogfood | telefone, máquina Windows e sessão gráfica — só o dono |

## Fechamento da v0.4.6 — 2026-09-27

O branch `release/v0.4.6` havia sido cortado em 2026-09-25 e a `main` seguiu com
**114 commits** depois disso (o trem #1510 e a PR #1519). Ninguém juntou os dois,
então a `main` continuava em `0.4.5` e não existia tag. Esta rodada fechou isso.

- **Merge do branch de release** com o que era único dele: bump 0.4.6 (workspace,
  `Cargo.lock`, Garra Mobile `0.4.6+10`), plans 0363/0364/0365 e as páginas de
  wiki. O fix de MCP do branch (#1518, PR #1520) era **idêntico** ao que a `main`
  já tinha pela PR #1519.
- **CHANGELOG remontado dos 60 fragmentos.** A seção `[0.4.6]` do branch vinha de
  **18** e estava obsoleta: os fragmentos de #1429 e #1462 foram **reescritos** na
  `main` depois do corte, então o texto do branch contradiria o código. Prosa de
  abertura nova, cobrindo Access Policy v2, registro de capacidades, classes de
  capacidade, circuit breaker, jail único do MCP `filesystem` e `POST /mcp`.
- **Wiki reescrita e páginas permanentes atualizadas** (CLI, Configuração,
  Segurança, Integração, ADRs, Home). As páginas v0.4.6 do branch afirmavam três
  coisas já falsas: que a leitura `GET /api/sessions/{id}/history` ficava como
  estava, que a #1429 era parcial, e que os dois avisos espúrios do
  `/api/diagnostics` eram limite conhecido.
- **Docs de release**: `ROADMAP.md` (a linha de release descrevia só a
  estabilização), `CLAUDE.md` (dizia "24 ADRs" com a 0025 já aceita), os dois
  READMEs (descreviam o WhatsApp pelo modelo `allow`/`owners` sem citar a v2) e
  `plans/README.md` (0365 ausente, 0364 marcada como parada no gate).
- **Higiene de branches**: de 8 para 2. Quatro estavam **100% mergeadas**
  (`feat/1431`, `feat/1436`, `feat/1438`, `fix/playwright-sessoes-vazias`) e duas
  eram cabeça de PR **fechada por decisão** — `fix/1452-pin-toolchain` (o
  `rust-toolchain.toml` quebra o cross-compile do CI; a #1452 saiu pelo
  `scripts/setup-toolchain.sh`) e `fix/1456-minio-pull-retry` (401 sustentado não
  cede a backoff; a #1458 passou a construir a imagem do fonte). O motivo de cada
  uma ficou registrado nas PRs #1454 e #1457, com o SHA para recuperação.
- **Gate de dogfood D1/D9 (Linux) executado contra o candidato e PASSOU** —
  `scripts/dogfood/linux-clean-install.sh --source local`, 13 passos, `.deb`
  `0.4.6` num `ubuntu:24.04` cru, resposta real do modelo, sobrevivência ao
  `restart`. D2/D4/D5/D6 e o trecho WhatsApp de D1/D3 seguem **pendentes do dono**
  (telefone, Windows, sessão gráfica).

### Fica aberto, com bloqueio nomeado

| Item | Bloqueio |
| --- | --- |
| #1433, #1434, #1435 | decisão de escopo do dono: milestone v0.4.7, implementar só a #1434, ou fechar. Não são bloqueio de release |
| Linhas D2/D4/D5/D6 do dogfood | telefone, máquina Windows e sessão gráfica — só o dono |
| Instaladores assinados | sem certificado Windows e sem Apple Developer ID no projeto |
| `mcp.servers` na instalação limpa | `filesystem retrying (causa: other)` não diz que **falta Node**; higiene na linha da #1437, candidata a issue pós-release |

## Concluído em 2026-09-26 — trem v0.4.6: acesso ao WhatsApp de ponta a ponta, honestidade do runtime e dogfood

Ciclo de 26 issues (P0/P1 quase todo) fechado num único trem de merge (PR #1510,
branch `train/v046-f`), no padrão 2026-09-20: PRs carregadas por merge commits
para que o GitHub marque cada uma como merged com um único ciclo de CI.

- **Acesso ao WhatsApp de ponta a ponta.** Access Policy v2 com modos
  explícitos (#1388), acesso default de desconhecidos pela CLI (#1399), página
  WhatsApp Access com preview antes de confirmar sobre o motor único (#1402),
  Test WhatsApp no console com o motor do `garraia doctor whatsapp` (#1420),
  telefone validado igual na API admin e na CLI (#1403) — PRs #1505/#1511.
  Matriz por principal ganha web e memória (#1411, PR #1507); audit dos
  comandos legados de permissão e o wizard oferecendo política logo após o
  pareamento (#1414/#1429, PR #1506); grupos ligados/desligados a quente valem
  já e políticas independentes por grupo com prova de concorrência
  (#1412/#1423, PR #1512); `access.groups.enabled` declarado vence o
  `reply_in_groups` legado (#1501, PR #1509).
- **Honestidade do runtime.** Registro de capacidades como fonte única para
  `garra_status`, `/api/diagnostics` e o modelo (#1381 via PR #1508,
  exercitado pela #1505); o registro diz quando falta contexto e relata
  raiz/repositório (#1416, PR #1508); system prompt impede inferir ausência a
  partir de invisibilidade e `garra_status` diz a verdade sobre raízes
  (#1387); `unify workspace policy` — um só jail por sessão governa file tools
  nativas e MCP filesystem (#1383).
- **Confiabilidade.** Circuit breaker por sessão/ferramenta no único ponto de
  despacho — falha determinística pausa até o fim do turno, timeout abre
  cooldown com backoff exponencial 15s→120s, erro genérico só após três
  iguais (#1417); registro local de confiabilidade de tools/MCP/canais, nada
  sai da máquina (#1438, fatias do trem); ledger CodeQL renumerado por
  conteúdo (#1504, PR #1504).
- **Dogfood como gate.** `docs/releasing.md` §1.5: matriz D1–D10 obrigatória
  antes de todo tag (#1439); automação Linux de D1/D9
  (`scripts/dogfood/linux-clean-install.sh`, #1426); fatia de dados da
  retenção de memória/ledger (`garraia-config::retention` + `garraia-db::
  retention`, #1436); cofre no link — plano da chave sem efeito colateral e
  aperto dos modos do diretório da conta (#1431); teste Playwright do
  WhatsApp Doctor semeando admin serial.
- **Página dedicada em vez de schema genérico.** #1432 resolvida pela página
  WhatsApp Access (o mecanismo genérico de schema no Settings Registry volta
  quando houver segunda superfície que o precise).

### Issues fechadas nesta rodada

#1381, #1383, #1387, #1388, #1399, #1402, #1403, #1411, #1412, #1414, #1416,
#1417, #1420, #1423, #1426, #1428, #1429, #1431, #1432, #1436, #1438, #1439.

### Ficam abertas — decisão de escopo para o ciclo seguinte

| Issue | Estado |
| --- | --- |
| #1433 (página global Agents & Permissions) | Padrão provado pela página WhatsApp Access; generalização depende de decisão de escopo |
| #1434 (presets de permissão) | Base pronta: modos + Access Policy v2 (#1388) |
| #1435 (import/export de políticas) | Política v2 já vive em arquivo próprio separado do cofre |

### Fatias adiadas dentro de issues fechadas (backlog nomeado)

| De | O que falta |
| --- | --- |
| #1431 | UX do wizard consumindo o plano da chave (`SessionKey::plan`) |
| #1436 | Página + `PATCH /admin/api/retention` do console (a fatia de dados já delega para os mesmos achados) |
| #1438 | Endpoint autenticado que expõe o snapshot do registro |
| #1428 | Cenários comportamentais com modelo real — linha D10 do gate, manual por design |
## Concluído em 2026-09-25 — release v0.4.6: estabilização (CI sem registry, workspace por sessão, X-Session-Id)

Pré-voo, inventário das 64 issues e diário de execução em
[`plans/0364-release-v0.4.6-preflight.md`](plans/0364-release-v0.4.6-preflight.md).

- **CI destravado** (#1458 via #1466): o quay.io passou a exigir login em
  2026-09-24 e o check obrigatório `Clippy Linting` falhava em toda PR;
  `scripts/ci/build-minio-image.sh` constrói a imagem do MinIO do fonte da tag
  fixada, sem registry. #1456/#1457 (retry) fechadas como superadas.
- **Workspace padrão por sessão** (#1378 via #1448; achado R4 da #1449
  corrigido estruturalmente — a #1449 fica aberta para o "ok" do dono).
- **`X-Session-Id` e `POST /api/sessions/{id}/messages` não alcançam sessão de
  canal nem do mobile** (#1462 via #1468, via 1 + escrita; via 2 — leitura
  `GET …/history` — é decisão de produto e a issue segue aberta).
- **Hook `pre-tool-use` sem falsos positivos em `rm`** (#1453 via #1467);
  `scripts/setup-toolchain.sh` (#1452 via #1455); gate de dogfood manual no
  runbook (#1439 parcial via #1469).
- **Trem de merge #1470** (#1448 #1455 #1467 #1468 #1469) depois do
  desbloqueio, com o auto-merge da #1448 desligado — a automação cloud o
  reativou no meio e o trem teve de absorver o head novo.
- **Dogfood local (Linux) contra o candidato**: `config check`/`doctor` exit 0
  numa instalação limpa, gateway `healthy`, turno real respondido via API REST
  com Ollama local; dois avisos não acionáveis no `/api/diagnostics` viraram a
  #1471. WhatsApp/telefone, Windows e macOS: pendentes do dono (§6 do plan).

### Fica aberto, com bloqueio nomeado

| Item | Bloqueio |
| --- | --- |
| #1449 | decisão do dono: aceitar a opção 2 (escopo por `session_id`) já implementada na #1448 |
| #1462 | decisão de produto sobre a leitura `GET /api/sessions/{id}/history` (console × isolamento) |
| #1461 | provável não-procede (`cache_roomnames` é o id da sala); confirmar num `chat.db` real |
| #1390, #1429, #1387 | atendidas em parte; o restante é o épico Access Policy v2 (#1388) |
| 43 issues de v0.6.0 | três épicos (Policy v2, Capability Registry, WhatsApp no Web Console) + onboarding desktop (plan 0363) — renumerados de v0.5.0 para v0.6.0 em 2026-10-30 (a v0.5.0 saiu como release de comportamento + correções + CI); milestone a criar pelo dono |
| Release | tag pelo dono depois da tabela de dogfood D1–D9 preenchida (§1.5 do runbook) |

## Concluído em 2026-09-22 — release v0.4.5: bash fail-closed, aprovação nos canais, onboarding do WhatsApp

- **`bash` sem humano no laço** (#1272 via #1352): em `standard` o `garraia mcp-server` e o gateway só registram `bash` e `run_tests` dentro de sandbox `docker`/`podman` válido; `isolated-pod` explícito roda no host do pod. Container com `--cap-drop ALL`, `--pids-limit 512`, `--user`/`--userns=keep-id`; git endurecido em `git_diff`/`code_review`; `file_write` recusa `.git`. Amendment 2026-09-21 do ADR 0024.
- **Sandbox nas tools de repositório** (#1225 via #1353): `run_tests`, `git_diff`, `code_review`, `repo_search` por argv (`wrap_argv` + `sandbox_spawn`); S5 (ssh + container remoto) won't-do, com motivo no threat model §5.13.
- **Boot** (#1261 via #1354, #1365; #1247 via #1355): bind exposto sem credencial recusa com exit 78; env `GARRAIA_GATEWAY_API_KEY`; opt-out só no arquivo; `gateway.host`/`gateway.port` deprecados; `config check` em todo boot, recusa só pela allowlist `BLOQUEIA_O_BOOT` (TLS pela metade), escotilha `GARRAIA_ALLOW_INVALID_CONFIG=1`.
- **Aprovação GAR-187** (#1343 via #1348 e #1366; #1340 via #1342): registro de pedidos pendentes por `(canal, sessão)` com remetente derivado pelo servidor, 5 min, uma vez; pedido sem marcador (#1373); telefone mascarado no log.
- **WhatsApp pessoal** (#1345 via #1356; #1373; #1368): `link` pergunta quem pode falar, `garraia whatsapp allow`, releitura a quente; ponte regravada no boot com `npm ci` só quando a árvore não é provada; `last4` sem sufixo de aparelho; erro de bridge morto com a cauda do stderr.
- **MCP `filesystem`** (#1346 via #1357): versão fixa, recuperação única do cache `_npx`, `/api/mcp/health` com servidores que falharam.
- **`garra_status`** (#1347 via #1351 e #1367): modos com whitelist, canais do `/api/channels`, `withheld` em turno restrito; streaming aplica prompt e `max_tokens` do modo.
- **Runs** (#1227 via #1326 e #1361): `garraia runs list`, `runs.retention_days`, `GET /api/runs`; s7 (`runs resume`) won't-do, motivo em `docs/configuration.md`.
- **Limpeza** (#1226 via #1350, #1358): `garraia-tools` e `garraia-runtime` removidas (22 crates); `tool_program` no snapshot.
- **Runtime e CLI**: aviso de loop antes de abortar (#1295 via #1349); `max-power` sem runtime aninhado, offline de verdade, ajuda e erro de corpo (#1228 via #1362, #1364); smoke de instalação limpa da v0.4.4: TTY do `install.sh` (#1369), log do daemon em append, SIGPIPE e cauda do `/admin/api/logs` (#1371), sessão REST após restart (#1372), chave do provider ligada à própria entrada `llm:` (#1370).
- **Infra**: gate `Changelog presence` e comentários de PR editados no lugar (#1362); Swagger UI vendored (#1359); `freeze-baseline.py --adopt-current-file-metrics` (#1360) e o re-baseline auditado (#1254); upload do AppImage aarch64 conferido no CI (#1344); `skills/assemble-team.md`: um target por worktree (#1374).

### Limites documentados, sem issue de acompanhamento

- `temperature` do modo não chega ao provider (`docs/src/modes.md`).
- Sessão REST encerrada antes da 0.4.5 não tem `api_logout` e volta a ser lida (fragmento da #1372).
- `bash` no sandbox ainda é linha de shell (`wrap_command` + `sh_quote`); nenhum caminho tem `--read-only` nem limite de memória (threat model, prioridade 9).
- O gateway (`garraia_config::provider_keys`) resolve config > env sem olhar a `base_url`; a regra da #1370 vale só na CLI.
- `garraia.log` sem rotação; `/admin/api/logs` lê só a cauda.

## Concluído em 2026-09-21 — release v0.4.4: WhatsApp em instalação nova e perfis de execução

- **WhatsApp pessoal numa instalação nova**: a recusa `FerramentaMcpRegistrada`
  saiu (#1327 via #1330); instaladores criam o alias `garra` e o `update.rs`
  resolve o symlink no macOS (#1328 via #1331); toda instrução do fluxo nomeia o
  executável que está rodando (`garraia-common::executavel`).
- **Perfis de execução** (#1329 via #1338, [ADR 0024](docs/adr/0024-perfis-de-execucao-isolated-pod.md)):
  `standard` (default) e `isolated-pod` (explícito por `execution.profile` ou
  `GARRAIA_EXECUTION_PROFILE`, nunca por detecção de container). Dono declarado
  do WhatsApp (`owners`) ganha o piso `code` só em 1:1; MCP `filesystem` sem
  `$HOME`. Auditoria `security-auditor` APPROVE (6 minors corrigidos) + revisão
  adversarial em quatro lentes (15 achados confirmados, todos corrigidos).
- **`tool_program`** (#1226 S-B): entrou por #1336 (merge da automação, sem
  revisão); revisão pós-merge em três lentes achou 11 pontos, todos fechados em
  #1337, que também fechou o **#1339** (aprovação GAR-187 amarrada ao pedido
  que pausou o turno: saída comum de tool, recusa do gate e resposta do provider
  não carregam mais marcador aprovável). Cada correção provada por mutação.
- **`config check` e o bind** (#1261): #1325 (merge da automação) caía no
  valor do arquivo; #1335 corrigiu para o default do clap. A #1261 foi
  **reaberta**: fechou por `Closes` sem registrar as decisões R5 do dono.
- **CI**: Security Gate com orçamento no step e cache só do registry (#1332 via
  #1333); Dependabot patch-and-minor (#1334).

### Fica aberto, com bloqueio nomeado

| Item | Bloqueio |
| --- | --- |
| #1261 | R5 do dono: opção 2 (recusar bind exposto sem credencial) e destino das chaves `gateway.host`/`gateway.port` do arquivo. Consequência registrada: configs do wizard com `host: 0.0.0.0` passam a sair 2 no `config check --strict`. |
| #1326 (`garra runs list`, #1227 s4) | Adiada: sanitizar controle de terminal em `goal`/`id`, redigir `error_snippet`, alerta CodeQL #175, e ack do dono na #1227 sobre o gate de design. |
| #1226 | S-C: docs de `tool_program` entregues em #1337; falta a decisão explícita de não pôr `tool_program` no `allowed` de `search`/`architect`. S-D e resto da S-E seguem. |
| #1340 | Dimensão temporal da aprovação (pré-existente): um "ok" tardio ainda aprova um pedido já recusado dentro da janela de 6 mensagens. Muda a semântica de retomada da GAR-187 em todos os canais — fatia própria. |
| #1225, #1227, #1228, #1247, #1254, #1272, #1295 | Inalterados desde a v0.4.3 (ver seção abaixo). |

### Processo

- A automação (sessões na conta do dono) mergeou #1324, #1325 e #1336 durante
  o ciclo, sem revisão; #1325 fechou uma issue com decisão R5 reservada e #1336
  era R4 com `security-auditor` obrigatório. Regra reforçada nos comentários:
  issue com "decisão do dono" recebe `Refs`, nunca `Closes`.
- Disco da máquina local encheu duas vezes com caches de build de agentes
  (ENOSPC e `Bus error` no linker). Limpeza de `target*` do scratchpad e dos
  `shared-target-*` de revisões encerradas entra no fim de cada onda.

## Concluído em 2026-09-21 — release v0.4.3: WhatsApp pessoal, faixa de segurança, dois trens de merge

Estado de partida (2026-09-20, 22:25): 14 issues, 9 PRs (1 draft), 2 alertas
CodeQL (#173 falso-positivo com entrada no ledger, #174 real), 0 Dependabot,
0 secret scanning, `main` verde em v0.4.2 + 81 commits.

- **PR #1314 fechado como superseded**: os 15 arquivos de `bridge/whatsapp/`
  já estavam em `main` (#1256/#1265) e `main` estava à frente do branch.
- **Trem 1 (#1317)**: as 8 PRs abertas (#1305 #1307 #1309 #1311 #1312 #1313
  #1315 #1316) revisadas uma a uma e mergeadas com merge commit num único
  branch — cada SHA de cabeça fica alcançável de `main`, e o GitHub marca a PR
  como merged. Conflito único (#1313 × #1305 em `chat.rs`) resolvido mantendo
  os dois blocos; alerta CodeQL 115 reancorado pelo conteúdo (1703). O #1309
  entrou em `main` por **auto-merge** (squash) enquanto o trem estava na fila:
  `origin/main` foi mergeado nos trens e o auto-merge desligado nas outras 7.
- **Trem 2 (#1318)**: 10 correções implementadas em worktrees isoladas e
  revisadas por três lentes independentes (correção, segurança/fail-closed,
  testes + regras), com 4 rodadas de fix antes de entrar — #1295 item 2
  (diagnóstico do loop via `summarize_tool_input`, nunca o JSON cru), #1297
  (rustyline; histórico em disco só com `--persist`/`--resume`), #1276 item 2
  (redação de base64 percent-encoded e `\/`), #1254 (delta vs merge-base;
  `.quality/baseline.json` intocado), #1227 s2 (lease do scheduler) e s3
  (`DbRunLedger` sobre o Mutex tokio), #1225 S2 (cobertura honesta do
  sandbox) / S3 (`ssh` fail-closed) / S4 (smoke com Docker real no CI),
  #1226 S-E (`execute_program` deprecated). Validação local: 87 suítes,
  2791 testes, 0 falhas; Docker 5/5.
- **Docs**: wiki `Novidades-v0.4.3` + `Whats-New-v0.4.3`; README/README.pt-BR
  (24 crates, WhatsApp pessoal entregue), SECURITY.md (32 tabelas FORCE RLS),
  Dockerfile (label de versão morto removido), `docs/architecture.md` (24
  crates), comparação Hermes/OpenClaw, Referência da CLI completa, MSRV 1.95
  na wiki, SOUL.md com o snapshot rotulado.
- **Segurança & quality**: #174 corrigido em código (allowlist de nome de
  asset, #1315); #173 é falso-positivo com entrada no ledger — o #1316 corrige
  a comparação por span e o dismissal é aplicado pelo
  `codeql-apply-dismissals.yml` depois do merge.
- **v0.4.3 cortada** a partir de `main` com 89 fragmentos de changelog
  agregados por `assemble.py --write`; `pubspec.yaml` sobe junto (0.4.3+7).
  Tag `v0.4.3` empurrado por `git push` a partir da máquina local — o
  `send-pack` cortado da v0.4.2 era do proxy das sessões cloud — para o
  merge commit `05537bd`; `release.yml` e `deploy.yml` dispararam pelo push.
- **Automação da release, o que saiu e o que não saiu.** A GitHub Release
  publicou 43 assets (os 7 binários crus com `.sha256`, archives, MSI/NSIS,
  desktop `.deb`/AppImage, APK, `install.sh`/`install.ps1`, `SHA256SUMS`;
  corpo vindo da prosa do CHANGELOG). Duas falhas, ambas corrigidas para a
  frente no PR #1323: (a) o **Deploy** (imagem ghcr) caiu no builder porque o
  Dockerfile não copiava `bridge/` e o `garraia-channels` embute o bridge
  WhatsApp com `include_str!` — a imagem `v0.4.3` foi republicada por
  `workflow_dispatch` do branch `release/v0.4.3-docker` (= `05537bd` + só os
  dois commits de fix), sem mover o tag; (b) o job **`package-linux`** caiu no
  passo do AppImage aarch64 (`cd "$RUNNER_TEMP"` antes de caminhos relativos —
  a primeira release com o binário ARM64 presente expôs o bug), e por isso a
  v0.4.3 **saiu sem** `garraia-linux-x86_64.{deb,rpm,AppImage}`. Não se
  redisparou o `release.yml`: o `softprops/action-gh-release@v3` sobrescreve
  assets de mesmo nome e os binários crus têm de ficar byte-idênticos (regra
  15). Best-effort por política (`docs/releasing.md`); volta na próxima.

### Issues fechadas nesta rodada

#1301 (#1307), #1298 (#1305), #1297 (#1318).

### Issues que ficam abertas — cada uma com bloqueio nomeado

| Issue | Entregue | O que falta e quem decide |
|---|---|---|
| #1225 | S1–S4 | S2 estrutural (rotear `run_tests`/`git_diff`/`code_review`/`repo_search` pelo sandbox) e S5 — R4, fatia própria; S6 (OpenShell/Crabbox) é decisão do dono |
| #1226 | S-A, S-E | S-B (`tool_program` intrínseca, R4 com security-auditor) é feature nova — fora da janela de release; S-C/S-D dependem dela |
| #1227 | s0–s3 | s4+ (`garra runs list`, retenção, API, resume) aguardam a decisão de design registrada na issue |
| #1228 | relatos de dogfood | processo — o dono fecha quando o relato bastar |
| #1247 | caminho 1 (docs) | caminhos 2/3 (gate de boot) — decisão do dono; a própria issue propõe o 2 para a v0.4.4 |
| #1254 | critério 3 (sinal distinguível) | re-baseline é R5 — dono |
| #1261 | caminho 3 (docs) | fail-closed no bind e destino das chaves mortas do arquivo — R5 |
| #1272 | doc honesta + sandbox wired | default do `agent.sandbox` no MCP e jail do `bash` — R4/R5 |
| #1276 | itens 1 e 2 | re-medir contra sessão WhatsApp real pareada — gate manual |
| #1295 | item 2 | item 1 (warn-once) muda a semântica do guarda — dono |
| #1299 | #1304, #1305 | detecção antes da chamada exige a preferência `provider.only` da conta, que a API do OpenRouter não expõe |

### Lições operacionais desta rodada

- **Auto-merge ligado numa PR + checks estritos = squash em série competindo
  com qualquer trem.** Verificar `autoMergeRequest` no início da rodada e
  desligar nas PRs que vão entrar por trem.
- **Trem de merge com merge commits** faz o GitHub marcar cada PR carregada
  como merged; oito ciclos de CI em série viraram um.
- **Worktree do Workflow nasce em `main`, não no HEAD corrente**: passar o SHA
  base por `args` e mandar o agente fazer `checkout -b` explícito; conferir
  `merge-base` antes de montar o trem.
- **Revisão adversarial em três lentes pagou**: pegou `signal-hook` OFF
  instalando um segundo handler de SIGINT no rustyline (o oposto do que o
  comentário afirmava), dump de input cru no erro do loop, um Warning
  incondicional que quebrava `config check --strict` e um `warn!` por chamada
  no caminho do `garra mcp-server`.

## Concluído em 2026-09-15 — repo zerado (só `main`): M1 do desktop, Dependabot, épico #1181 fechado

Estado de partida: 1 issue, 6 PRs e 7 branches. Estado de chegada: 0 issues,
0 PRs, só `main` — mesmo padrão de 2026-08-18 e 2026-09-07.

- **PR #1205 (`garra desktop`, M1 do épico #1181) mergeado** (`043401a`):
  subcomando `garra desktop [--status] [--no-launch]`, resolução em
  `garraia_desktop_core::locate`, exit codes 0/69/70, zero Tauri na CLI,
  `desktop.yml` passa a disparar em `crates/garraia-desktop-core/**`.
- **Cinco PRs do Dependabot mergeados em série**: #1199 (wasmtime-wasi
  48.0.2), #1201 (grupo patch-and-minor: toml, uuid, console, ipnet), #1203
  (lopdf 0.45.0), #1204 (dirs 7.0.0 — major, mas o diff do crate é uma linha
  em `preference_dir`, função que este repo não chama) e #1202 (poise 0.7.0 —
  nenhum `poise::` referenciado em `garraia-channels`). Todos verdes no CI da
  head atualizada; nenhum recebeu commit manual (Dependabot para de rebasear
  branch editada).
- **Épico #1181 (Desktop Control Center) fechado por decisão do dono.** M0
  (#1195) e M1 (#1205) entregues; **M2–M7 passam a ser rastreados no
  `ROADMAP.md` §4.1** ("Control Center -- M2..M7"), com risco, pré-requisitos
  e o critério de "não quebrou nada" copiados do corpo do épico. O ADR 0021
  continua a decisão de arquitetura; a issue deixa de ser o tracker.

### Lições operacionais desta limpeza

- **A proteção de `main` exige branch atualizada** (strict status checks):
  um PR verde mas `behind` não mergeia, e **cada merge em `main` põe todos
  os outros PRs `behind` de novo**. Com N PRs abertos são N ciclos de CI em
  série (~1 h cada); não adianta atualizar todos de uma vez. Para lotes do
  Dependabot, mergear do menor risco para o maior.
- Auto-delete de head branch está ligado: a branch some no merge. Se sobrar
  órfã, `branch-cleanup.yml` via `workflow_dispatch` (`confirm=true`) apaga
  tudo exceto `main` e heads de PR aberto — `git push --delete` daqui é
  cortado pelo proxy.

### Follow-up opcional (não bloqueante)

- `crates/garraia-media/Cargo.toml`: o comentário sobre o `lopdf` diz "drop
  `default-features = false` once a lopdf release > 0.44.0 ships the fix"
  (J-F-Liu/lopdf#518 / #527). Com o 0.45.0 em `main`, vale reavaliar num PR
  próprio, com o teste de PDF (#1208) como guarda.

## Concluído em 2026-09-13 — epic de hardware fechado + release v0.4.2

- **#1131 (hardware skills) fechada** (PR #1170): adapters e presets viram
  conteúdo empacotável. `garraia-skills` ganhou `kind` + `provides` no
  frontmatter e varredura recursiva (`hardware/<slug>/SKILL.md`, sem seguir
  symlink, com teto de profundidade); `garraia-hardware` ganhou a feature
  `skills` com o `CatalogoDeSkills` e as duas regras que o manifesto não
  escolhe — lista fechada de transportes (outro carrega inerte) e risco
  efetivo = `max(adapter, skill)`, ou seja, um skill só sobe risco. Seis
  skills oficiais em `skills/hardware/`; Zigbee e Matter como preset sobre o
  Home Assistant, nunca stack própria. Modbus e ROS2 ficam de fora até
  existir adapter no core.
- **#1124 (epic garraia-hardware) fechada** (PR #1171): as sete slices estão
  entregues. `docs/hardware.md` amarra a plataforma inteira (camadas, north
  star passo a passo, risco R0-R5 e as três invariantes); ADR 0020 ganhou
  seção de desfecho; ROADMAP marca a Fase 7 correspondente.
- **v0.4.2 cortada** a partir de `main` com 47 fragmentos de changelog
  agregados (`scripts/changelog/assemble.py --write`). Versão do workspace e
  do `pubspec.yaml` do mobile bumpadas juntas.

### Como a v0.4.2 foi tagueada — e o que isso implica

**A tag saiu por `workflow_dispatch`, não por push**: o proxy de egresso da
sessão autônoma corta o `git push origin v0.4.2` (`send-pack: unexpected
disconnect`, quatro tentativas com backoff). Foi usado o caminho alternativo
que o `docs/releasing.md` §2 já documenta — Actions → Release → Run workflow
em `main` com `version=v0.4.2` —, e o `softprops/action-gh-release` criou a
tag no commit do run (`fd8f487`).

Consequência conhecida desse modo, e por isso registrada aqui: uma tag criada
pelo `GITHUB_TOKEN` **não dispara** workflows de tag-push, então o
`deploy.yml` (imagem ghcr) precisou de dispatch manual com `tag=v0.4.2`.
Nesse modo a imagem sai com `v0.4.2` + `latest` + sha, **sem** as derivadas
semver. Confirmado na publicação (digests lidos direto do registry):

| Tag | Digest | Situação |
|---|---|---|
| `v0.4.2` | `sha256:64d9acd…` | nova, multi-arch (linux/amd64 + linux/arm64) |
| `latest` | `sha256:64d9acd…` | aponta para a v0.4.2 |
| `0.4.2` | — | não existe |
| `0.4` | `sha256:bc3caf…` | **obsoleta** — ficou na release anterior |

A linha do `0.4` é a que morde: é uma tag **móvel**, ela não deixou de
existir, apenas parou de andar. Quem fizer `docker pull
ghcr.io/michelbr84/garraia:0.4` hoje recebe a versão anterior sem nenhum
aviso. Até ser corrigida, `v0.4.2` e `latest` são as tags confiáveis desta
release.

Quem for cortar a próxima release de uma máquina com saída de rede livre deve
preferir o push da tag: o `deploy.yml` dispara sozinho, as derivadas semver
voltam a ser geradas e o `0.4` volta a andar.

Release publicada com 53 assets, incluindo os seis binários crus e o
`<asset>.sha256` irmão de cada um — o que o `garra update` exige
(`crates/garraia-cli/src/update.rs:42-48` e `:127`).

### Verificação pendente do release (mesma limitação das anteriores)

Instalação limpa e `garra update` 0.4.1 → 0.4.2 continuam **não testados
nesta sessão**: o container não alcança `garraia.org` nem
`objects.githubusercontent.com`.

## Concluído em 2026-09-11 — varredura autopilot: DNS órfãos, CodeQL e higiene

- **#1099 (bug) fechada**: 5 CNAMEs da zona `garraia.org` (`chatterbox`, `api`,
  `llm`, `n8n`, `video`) apontavam para o Cloudflare Tunnel **deletado**
  `ccda170d-…` → HTTP 530 eterno (deleção de túnel não cascata no DNS).
  Removidos via API Cloudflare com decisão do dono. Restam na zona, para
  decisão futura: `api-dev`/`cloud-api`/`dev-api`/`gw-dev` (túneis também
  deletados) e `api-cloud`/`cloud` (túnel `garra-dev` down — pode ser máquina
  local que liga às vezes). `docs/voice.md` (PR #1115) já declara voz como
  serviço local; `RuntimeMode.cloud` do mobile falha agora com DNS error
  (mais rápido que 530) e continua overridável via `--dart-define`.
- **#1142 (CI/CodeQL) fechada**: PR #1154 corrigiu os sentinelas `all`; run
  34652716700 provou 160 alertas em todos os estados com **0 em
  `admin/recovery.rs`** — os 3 FPs nunca materializaram, nada a dispensar no
  ledger; #1136 já mergeado.
- **Skill `/max-power`** (trabalho de sessão anterior esquecido no working
  tree) entrou via PR próprio.
- **Higiene do TODO (itens antigos fechados)**:
  - bloco `KNOWN_PRE_PS1_TAG="v0.3.3"` + argumento extra do probe
    `release-cdn/install.ps1` removidos do `install-endpoints.yml` (o próprio
    workflow pedia após release ≥ v0.3.4; estamos na v0.4.1);
  - `.claude/commands/garra-routine.md` migrado de Linear (descontinuado
    2026-08-18) para o tracker interno (issues GitHub) e nota do trigger
    desativado;
  - `docs/deployment/config.turboquant.yml` criado — o
    `docker-compose.turboquant.yml` montava um config que não existia;
  - comentário "16 binários" do `ci.yml:528` verificado: correto hoje (16
    binários em `crates/garraia-auth/tests/`).

## Lancada 2026-09-09 — v0.4.1: canais e seguranca

**A v0.4.1 esta tagueada** em `27659ae` (workflow Release disparado pelo push da
tag, 11 jobs de build). O passo 2 do `docs/releasing.md` esta feito.

### O que entrou

| Issue | O quê | PR |
| --- | --- | --- |
| #1050 | os sete canais escritos mas nunca chamados passam a subir | varios |
| #1045 | gate de `gateway.api_key` em `/api/*` | #1061 |
| #1047 | `/ws` emite o turno enquanto acontece (metade servidor) | #1063 |
| #1075 | re-landing do hardening R1-R3 do bash e do gate | #1077 |
| #1070 | assinatura HMAC do webhook do WhatsApp | #1080 |
| #1079 | status dos canais push vem do que subiu, nao do registry | #1082 |
| #1078 | aprovacao vinculada ao comando + cobertura do gate | #1083 |
| #1086 | injecao de argumento no `sha` do rollback de skill | #1087, #1092 |

### A licao do ciclo: afirmar so o que foi medido

Os dois issues de seguranca do lote anterior sairam maiores do que a descricao
deles sugeria, cada um com um segundo buraco atras do primeiro. Este ciclo
acrescentou um terceiro padrao, mais incomodo: **uma protecao afirmada que nao
existia**.

O #1087 dizia que o separador `--` impedia o `git` de ler o sha como opcao. A
revisao mediu, e eu confirmei em git 2.43.0:

```
git revert --no-edit -- "--output=/tmp/pwn"   ->  /tmp/pwn CRIADO
git add    -- "--output=/tmp/pwn"             ->  pathspec, nada criado
```

O `revert` repassa ao parser de revisoes o que nao consumiu. No `add` o
separador funciona; no `revert`, nao. A validacao estava certa e era a unica
barreira — o texto e que mentia, e o risco era alguem relaxar a validacao
confiando numa camada inexistente. Corrigido no #1092.

O #1087 tambem atribuia a escrita arbitraria ao `git diff`, que **nao tem um
unico caller no workspace**. Quem truncava arquivo era o proprio `git revert`.

Como isso passou: nenhum teste dessa area executa git de verdade — os runners
sao mocks. A regra que fica: **comentario que afirma comportamento de
ferramenta externa precisa ter sido medido**, nao deduzido.

### Entrou em main depois da tag (vai na proxima versao)

A v0.4.1 foi tagueada em `27659ae`; estes tres mergearam depois, de proposito —
os fragmentos deles nao descrevem a `[0.4.1]`, entao entrariam na release sem
estar no changelog dela.

| Issue | O quê | PR |
| --- | --- | --- |
| #1081 | metade Flutter do streaming: `/ws` no chat do app, botao Parar, fallback para POST | #1090 |
| #1084 | canal procfs fechado (`PR_SET_DUMPABLE`) + `run_tests` com paridade de gate | #1091 |
| #1086 | `GitSha` tipado — fecha o alerta CodeQL #166, que a primeira correcao nao fechou | #1095 |

O #1095 merece nota: o #1087 corrigiu a vulnerabilidade de verdade, mas o
alerta continuou aberto — e certo, pelo modelo do CodeQL. A validacao devolvia
`()` e a string original seguia para `Command::args`, entao o fluxo de dados
nao tinha mudado. So fechou quando o valor entregue ao `git` passou a ser um
que o modulo **constroi** a partir do alfabeto aceito. Dispensar o alerta teria
sido errado: nao era falso positivo.

### Aberto depois deste lote

- **#1093** (ALTO) — as rotas mutantes de `/api/learning/*` rodam `git` no repo
  do dono **sem auth e com CORS `Any`**, entao qualquer pagina que o dono abra
  dispara `git revert` no repositorio dele. O `rollback` ainda aceita qualquer
  commit, nao so os da skill. O #1086 fechou o **formato** do argumento; a
  **capacidade** ficou intacta. Conserto barato: o endpoint hoje e inalcancavel
  pela propria UI (mismatch de path relativo/absoluto quebra o `history`), entao
  exigir auth custa zero para o usuario.
- **#1094** (BAIXO) — cinco itens de higiene no `garraia-learning`.
- Divida registrada: `check.rs` (3529 linhas) e `safety_gate.rs` (1776) pedem
  quebra em modulos.

### Acoes do dono

| Item | Por que |
| --- | --- |
| Instalacao limpa, `garra update` 0.4.0 → 0.4.1, checksum dos assets | o container das sessoes autonomas nao alcanca `garraia.org` nem `objects.githubusercontent.com` (proxy devolve `403 CONNECT tunnel failed`) — **nao foi testado** |
| Validar o APK em aparelho real (`docs/mobile-qa-checklist.md` §8) | pendente desde a v0.4.0 |
| Secrets `ANDROID_KEYSTORE_*` para assinar o APK de release | pendente desde a v0.4.0 |
| Decidir o #1093 | e postura de produto: quem pode chamar `/api/learning/*` |

## Em andamento 2026-09-07 — v0.4.0: Garra Mobile local-first (ADR 0016 amendment)

A v0.3.9 foi tagueada em 2026-09-07 (Release verde, 51 assets). A v0.4.0 entra
em seguida com o primeiro corte utilizável do Garra Mobile — a hipótese
"Termux como runtime, Flutter como interface" validada e registrada no
amendment da ADR 0016. Detalhe em `docs/mobile/architecture.md`.

| Item | Estado |
| --- | --- |
| Home Garra Neon + `RuntimeConnection` (local/LAN/cloud) + onboarding sem login + telas dos tiles | **entregue** (`apps/garraia-mobile`, 15 testes, `flutter analyze` limpo, visual provado via `build web` + screenshot) |
| `/api/capabilities` anuncia `memory`/`learning-skills`/`projects`/`modes` | **entregue** (`capabilities.rs::feature_flags`, teste trava o contrato) |
| APK no CI (`mobile.yml`) e na release (`build-android-apk`, best-effort) | **entregue**; assinatura de release depende dos secrets `ANDROID_KEYSTORE_*` (**ação manual do dono**) |
| Swagger UI pre-baixado em todo job que compila o gateway (composite action) | **entregue** — o E2E de `main` caiu por isso no dia do corte da v0.3.9 |
| Ponte Kotlin `RUN_COMMAND`, pairing por token local, foreground service | **v0.6.x** (estratégia §Fase 1, fechamento; era v0.5.x até 2026-10-30) |
| Trocar `flutter_markdown` (descontinuado) por fork mantido | dívida 0.4.x |
| Validar o APK em aparelho real (`docs/mobile-qa-checklist.md` §8) | **pendente — dono** |

## Estado 2026-09-07 — v0.3.9 publicada, zero issues abertas

**O repositório está com zero issues abertas.** A v0.3.9 saiu em 2026-09-07
(https://github.com/michelbr84/GarraRUST/releases/tag/v0.3.9), 51 assets, os
8 binários crus com os `.sha256` irmãos.

Ela tinha sido preparada em 05/09 — `Cargo.toml` bumpado, seção no CHANGELOG
— e **nunca foi tagueada**, então nada tinha sido publicado. O conteúdo dela
acabou sendo a soma daquele lote com tudo que entrou depois: 48 issues e PRs,
de #933 a #1012.

| Trilha | Estado |
| --- | --- |
| A operacional (#928-#930) | **fechada**. #947 (a2a_send) foi fechado sem merge pelo dono; a direção migrou para a #965, entregue no PR #1016. A #929 foi fechada como `not_planned` |
| B — épico #944 Terminal UX v2 | **fechado**. #933, #934/#935, #936, #937, #938, #939, #940, #941, #942, #943, #995, #996 |
| C — memória semântica | **fechada**. #948-#965, incluindo o `garra memory` completo e o benchmark de recall (#958) |
| Bloco de modos (#979-#988) | **fechado**. A `ToolPolicy` passou a valer no executor — antes era só pedida no prompt |
| SEC #1012 | **fechada** no PR #1018 |

### Decisões pendentes com o dono

Nenhuma bloqueia trabalho:

1. **ADR 0018** (`Proposed`) — aceitar é o gatilho para remover o crate órfão
   `garraia-embeddings` num PR próprio.
2. **#1012, §2 vs §3** — implementei a §2 (auth-free explícito, nenhum cliente
   quebra). A §3, exigir auth de verdade em `/v1/chat/completions`, quebraria
   todo cliente local apontado para o gateway.
3. **`Security Gate (BOLA & Tenant Isolation)` como required check** — é branch
   protection (`docs/security/protect-main-ruleset.md`).
4. **O wiki** deve apontar para `docs/src/memory.md` em vez de `docs/memory.md`?

### Registrado, não corrigido — cada um merece PR próprio

Todos conferidos contra o código em 2026-09-07:

- **Agent card do A2A publica o `system_prompt`** de cada agente sem
  autenticação. Um prompt que funcione como controle fica anulado ao ser
  público.
- **`state.a2a_tasks` é um `DashMap` sem expiração** — tarefas completadas
  acumulam, sem teto.
- **`tools:` continua ignorado no `POST /api/chat`.** O mecanismo existe desde
  o #1016; falta estendê-lo.
- **`commands.rs` tem 27 `unwrap()` em código de produção** — o arquivo não tem
  `#[cfg(test)]`, então nenhum é de teste. Regra absoluta 4.
- **`/ws/parrot` sem auth** e as **5 rotas A2A do router sem auth** — loopback é
  a única proteção.
- **Arquivos grandes** (Quality Ratchet, report-only): `chat.rs` 2653,
  `server.rs` 1572, `memory_cmd.rs` 1579 linhas. O `memory_cmd.rs` cruzou
  1500 no #1017, desta sessão. O `me.rs` (7510 em 2026-11-21) foi dividido
  em `rest_v1/me/` no #1966.
- ~~**`garra about`** escreve ANSI incondicional em saída redirecionada~~ —
  resolvido: `about_text(style)` deriva cor e desenho do mesmo dono do #942
  (`ui::Capabilities::detect()`), com testes afirmando o caminho plain.
- **O `session_id` logado é controlado pelo cliente** e pode conter PII.
- ~~**`openclaw_bridge.rs`** segue no disco (`garraia-agents/src/tools/`)~~ —
  removido: nunca registrado no `tools/mod.rs` nem referenciado (morte desde
  2026-04-06); recuperável do histórico se tool-sharing do OpenClaw entrar no
  roadmap.

## Concluído 2026-09-04/05 — segundo lote de campo (#920-#925), 4 PRs

Seis issues novas do mesmo relator (Samsung A16 / Android 13 / Termux, v0.3.8
de release, Garra em produção orquestrado pelo Hermes via MCP). Como no lote
anterior, **a verificação mudou o diagnóstico de 4 das 6** — daí o lote não ter
virado seis PRs mecânicos.

Ordem escolhida (há duas dependências reais de código, não é preferência):

| PR | Issues | Estado |
| --- | --- | --- |
| 1 | #920 + #925 | **entregue** (#926) — instalador, doctor, docs |
| 2 | #923 + #924 | **entregue** (#927) — superfície de tools do agente |
| 3 | #921 | **entregue** (#931) — telegram_send + entrega agendada |
| 4 | #922 | **entregue** (#932) — continuidade WS/REST + âncora CodeQL |

PR2 antes do PR3 porque corrigir a #924 direito torna a lista de tools do
runtime mutável, o que elimina a janela de `Arc::get_mut` em `server.rs:252` —
hoje o único ponto onde a tool da #921 caberia. PR3 antes do PR4 porque os dois
editam o `metadata` de `state.rs:580-583`/`683-686`.

### O que a verificação mudou

- **#924 não é contador.** As tools MCP entram no `AgentRuntime` só no boot
  (`server.rs:99-117`) e o runtime congela dentro de um `Arc` na linha 117. Se o
  connect do boot falha e o health monitor reconecta depois, `list_servers()`
  passa a reportar 14/connected e o runtime nunca recebe nada — e o
  tool-calling do LLM lê `tool_definitions()`. É capacidade, não cosmética. O
  doc comment de `router.rs:1306` ("includes MCP tools") hoje é falso.
- **#923 não é sandbox.** Produção passa `allowed_directories: None`. A causa é
  não haver expansão de `~` em lugar nenhum, `working_dir` ser ignorado, e o
  erro não nomear o caminho — foi por isso que o agente disse ao usuário que o
  arquivo "não existia".
- **#921 tem pré-requisito morto.** `Channel::send_message` do Telegram exige
  `telegram_chat_id` no metadata, e nada no repo escreve essa chave (2 hits,
  ambos leituras). `execute_scheduled_task` (`server.rs:1015-1024`) já falha em
  silêncio hoje: **a entrega de heartbeats agendados para Telegram está
  quebrada e ninguém tinha percebido.**
- **#922 são dois bugs.** O do REST é uma linha: `mobile_chat.rs:142` passa
  `&[]` sob um comentário factualmente falso ("history already hydrated into
  runtime session" — o `AgentRuntime` não guarda histórico).

### PR1 (entregue): #920 + #925

**#920 — o wrapper do #909 não fechou o caso, e a razão importa.** "O exec
falha no Termux" são duas falhas com o mesmo sintoma: (A) o host não consegue
exec'ar o wrapper *script*; (B) o wrapper roda e o exec interno do ELF falha. O
`LD_PRELOAD` do lote anterior cobre B. **A é insolúvel dentro de um wrapper**,
porque o wrapper também precisa ser exec'ado.

A generalização, agora no ADR 0016: no Termux, `command:` apontando para
qualquer coisa nossa é frágil por construção; a única invocação que não depende
de nada do Termux é a que usa um binário do sistema Android como `argv[0]`
(`/system/bin/linker64 $PREFIX/bin/garraia mcp-server`). O `install.sh` escreve
`garra-mcp-server-linker` para B; para A a resposta é documental, e o `doctor`
imprime a receita com o caminho real preenchido.

**#925 — e um erro meu corrigido no meio do caminho.** A primeira versão da
mensagem dizia "para habilitar: export GARRAIA_JWT_SECRET=…". O §4 do
`docs/auth-config.md` desmente: `AuthConfig::from_env` é all-or-nothing sobre
quatro variáveis e o secret só é ligado depois que os dois pools Postgres
passam no guard de role. Setar só ela destrava **nada** — a mensagem mandaria o
usuário para um beco sem saída. Um teste fixa essa honestidade.

Raio de alcance verificado (não chutado): `MobileAuth`
(`mobile_auth.rs:107`) resolve o secret via `AppState::jwt_signing_secret`, logo
`/chat` e o TOTP caem junto com `/auth/*`; console web, `/ws`,
`/v1/chat/completions`, `mcp-server` e os canais seguem de pé.

Validação: 2201 testes passando; a única falha é a ambiental de sempre
(`migration_001_applies_and_schema_is_sane`, sem `/var/run/docker.sock`), em
crate que o diff não toca. `detect_platform.sh` 21 → 28.

## Concluído em 2026-09-04 — #910 fechada + guarda de plataforma do asset Android

Fechava-se o lote Termux (#909-#913). A #910 pedia três coisas, **todas já
entregues** quando foi reexaminada: asset `garraia-android-aarch64` publicado
(desde a v0.3.6), `install.sh` detectando Termux (`install.sh:196-234`, por
`$TERMUX_VERSION` **ou** `$PREFIX` *com.termux*, com precedência sobre o
`uname`) e build-from-source documentado (`docs/installation.md:230-263`).

Ficou aberta aguardando confirmação do relator, que não respondeu a nenhum dos
dois comentários. Fechada como `completed` com a evidência do artefato
publicado — não do código:

```
garraia-android-aarch64: ... interpreter /system/bin/linker64   (bionic)
garraia-linux-aarch64:   ... interpreter /lib/ld-linux-aarch64.so.1  (glibc)
```

### A lacuna que o report expôs e ninguém tinha fechado

A frase do relator — *"o instalador baixa, checksum passa, e a execução
falha"* — descreve uma falha que passava por **todas** as verificações: o
checksum confere justamente porque o arquivo é o publicado; ele só não roda na
plataforma certa.

O `release.yml` checava se o asset Android **existe** (`::error` de ausente),
nunca se ele **é** Android. E o job `Android (Termux) check` do `ci.yml` roda
`cargo ndk check`, que compila sem produzir binário para inspecionar. Um erro
de target atravessaria o pipeline inteiro e apareceria só no aparelho do
usuário.

Novo passo em `release.yml`, job `build-android-arm64`, entre o empacotamento
e o upload: assere via `readelf` que o interpreter é `/system/bin/linker64` e a
machine é `AArch64`. Testado nos dois sentidos contra os binários reais da
v0.3.7 — o par ideal, mesma arquitetura e loaders diferentes:

```
garraia-android-aarch64 -> exit 0
garraia-linux-aarch64   -> exit 1   (o bug da #910 reconstruído)
```

Consequência deliberada: o job é best-effort (está em `needs:` do job
`release`, não no `if:`). Se a guarda disparar, o asset não sobe e o `::error`
de ausente avisa — publicar nenhum asset Android é melhor que publicar um
glibc renomeado, porque aí o `install.sh` dá 404 explícito em vez de instalar
algo que morre no `exec`.

É o mesmo padrão da guarda de frescor do `install.sh`, escrita por causa desta
mesma issue: o endpoint respondia 200, tinha shebang, parseava em `sh -n` — e
estava errado mesmo assim.

**Backlog aberto pelo lote:** zero issues abertas no repo após esta.

## Em andamento 2026-09-04 — de-flake do boot do gateway (PR #916)

Depois do merge do #915 (`chore(release): v0.3.7`) quatro jobs ficaram
vermelhos na `main` em `6f4ec06`: `Test (ubuntu-latest)`, `Coverage`,
`E2E Tests` e `Playwright E2E`, mais o `Security Gate (BOLA)`.

**Não é regressão do #915** — aquele commit tocou 4 arquivos e nenhum `.rs`, e
a árvore idêntica (`f8109bb`) passou 20/20 no PR minutos antes.

**Não é flake.** O re-run (attempt 2) falhou nos mesmos quatro jobs e nos
mesmos passos — `Start gateway` estourando 35 s duas vezes, `Run tests` e
`Generate lcov coverage`. Isso corrige a leitura inicial: um flake seria
intermitente; um download de npm dentro do orçamento de boot falha de forma
consistente assim que o registry fica lento.

### Causa raiz

`crates/garraia-gateway/src/server.rs:97` chama
`McpPersistenceService::provision_filesystem_if_missing()` no boot, que grava
uma entrada MCP com `command: "npx"` e `args: ["-y",
"@modelcontextprotocol/server-filesystem", …]`. O boot seguinte spawna esse
servidor, e o `-y` **baixa o pacote do npm na primeira execução** — dentro do
caminho crítico do start.

O `projects_test.rs` faz `config.mcp.clear()` justamente para não depender de
MCP; o provisionamento desfazia isso pelas costas, gravando no config dir
temporário do próprio teste.

### Correções (PR #916)

1. Opt-out `GARRAIA_DISABLE_MCP_AUTOPROVISION` em
   `provision_filesystem_if_missing()`, cobrindo os dois call sites
   (`server.rs:97` e `state.rs:219`), + 3 unit tests.
2. `GARRAIA_DISABLE_MCP_AUTOPROVISION=1` nos passos "Start gateway" do
   `E2E Tests` e do `Playwright E2E` no `ci.yml`.
3. Opt-out nos 5 fixtures que sobem o gateway.
4. **Config dir isolado** em `rest_v1_me.rs` e `router_smoke_test.rs`, os dois
   únicos que subiam o gateway sem desviar `GARRAIA_CONFIG_DIR` — liam o config
   dir REAL do desenvolvedor (XDG: `~/.config/garraia`). O opt-out sozinho não
   os salvava: ele impede *gravar* a entrada, não *spawnar* servidores de um
   `mcp.json` que já exista. O `skins_test.rs` já fazia esse desvio, com o
   comentário "Point config dir to a temp location to avoid loading real MCP
   configs" — o problema era conhecido ali e nunca foi propagado.
5. O fixture do `projects_test.rs` deixou de engolir o erro de `server.run()`
   (`let _ =`) e o laço de espera passou a `panic!` com o erro de boot em vez
   de retornar em silêncio e produzir um `ConnectionRefused` sem contexto.

Medição local com o `mcp.json` poluído presente e o cache do npx frio:
`rest_v1_me` FAILED em 40,56 s → ok em 0,27 s. Os quatro fixtures no mesmo
pior caso: 22 testes, 0 falhas, nenhuma linha `Secure MCP Filesystem Server
running on stdio`.

### Fora de escopo, para um PR seguinte

- Migrar `projects_test.rs` para `build_router_for_test` + `oneshot`
  (`server.rs:766`, já existe sob `#[cfg(feature = "test-helpers")]`) — sem
  socket nenhum. É a solução estrutural.
- Reavaliar os `#[ignore]` de `auth_test.rs:71` e `gateway_integration.rs:70,82`,
  marcados com "server.run() exits silently on startup in CI … Deferred to the
  gateway-test-fixture follow-up PR". O #916 **é** aquele follow-up; os ignores
  podem cair depois que a causa comum estiver corrigida na `main`.

## Concluído em 2026-09-03 (Termux hardening — issues #909-#913)

Retorno de campo da Fase 0 (v0.3.6) num Samsung A16 / Android 13 / Termux, com
o Garra em produção orquestrado por outro agente via MCP. Cinco issues, um só
tema. Detalhes e rationale no Amendment 2026-09-03 da `docs/adr/0016-mobile-termux-local-first.md`.

- **Containment de filhos MCP no Android corrigido** (#913): `apply_parent_death_signal`
  era `#[cfg(target_os = "linux")]` em `crates/garraia-agents/src/mcp/manager.rs:1088`,
  e `target_os = "android"` **não** é coberto por isso em Rust — todo filho MCP
  no Termux ficava órfão quando o gateway morria. O bionic expõe o mesmo `prctl`.
- **`LD_PRELOAD` injetado nos filhos MCP no Android** (#913): novo
  `termux_ld_preload` em `manager.rs`, puro (a sonda de existência é parâmetro),
  com 7 unit tests. Sem ele, servidor npm/pip morre no shebang `/usr/bin/env`.
  Nunca sobrescreve valor explícito do config nem herdado.
- **Wrapper `$PREFIX/bin/garra-mcp-server`** (#909): `install_termux_mcp_wrapper`
  no `install.sh`; o exec falha *antes* de o processo existir, então a correção
  tem de estar no pai. 7 casos novos em `tests/install_sh/detect_platform.sh`
  (21 passando). Ausência de espelho em `install.ps1` justificada por escrito
  nos dois cabeçalhos (regra 16).
- **Bloco Termux acionável no `garra doctor`** (#909/#911/#913):
  `collect_termux_check` em `crates/garraia-cli/src/doctor.rs` — trust store,
  `SSL_CERT_FILE` (só quando há Postgres), termux-exec, `LD_PRELOAD`, wrapper,
  `$PREFIX/bin` no PATH. Cada item não-OK imprime o passo seguinte. Não altera
  exit code. 7 unit tests.
- **#911 apurado como não-aplicável ao `garra`, e sob guarda**: `cargo tree -p
  garraia --target aarch64-linux-android --invert rustls-platform-verifier`
  devolve "did not match any packages". O crate só entra via `reqwest 0.13`
  ativado pelo `tauri-plugin-updater` do `garraia-desktop`, nunca buildado para
  Android. Novo job `android` no `.github/workflows/ci.yml` com a guarda
  (verificada nos dois sentidos) + `cargo ndk check`, fechando também o gap de
  o target só compilar na tag — que foi como o bug do cargo-ndk 4.x escapou.
- **#910 apurado como já entregue**: a v0.3.6 publica `garraia-android-aarch64`
  (51 MB, confirmado na API). A causa do relato é `install.sh` estale servido
  pelo `garraia.org` (publish manual, regra 17). Guarda de frescor na sonda do
  `install-endpoints.yml` (verificada contra o `install.sh` da v0.3.5), e a
  ausência do asset no `release.yml` virou `::error` em vez de `::warning`.
- **Documentação Termux ponta a ponta** (#912): `docs/installation.md` ganhou
  `### Android (Termux)`, linha na tabela de assets, `### Build on Termux
  (fallback)` com o override de LTO/OOM (`Signal 9`), e três seções de
  troubleshooting; `docs/mcp.md` e `docs/cli-mcp-server.md` cobrem as duas
  direções de MCP; wiki pt-BR e `docs/index.md` atualizados.

- **Sonda de endpoints rodada, e o diagnóstico de #910 corrigido.** Eu havia
  atribuído o relato a um `install.sh` estale servido pelo `garraia.org`. Está
  errado: o `public/install.sh` do repo do site já tem o ramo Termux, e o run
  manual do `install-endpoints.yml` em `46fe0ff` (o primeiro com a guarda de
  frescor) passou nos 8 endpoints — *"Todos os endpoints de instalação servem o
  script correto"*. A timeline fecha contra a hipótese: o site foi atualizado
  2026-09-03 00:23Z e a issue foi aberta 14:47Z. Explicação provável: o
  repórter testou antes de a v0.3.6 ser publicada (22:13Z do dia anterior), o
  que bate com ele descrever o binário em uso como build própria com NDK r27d.
  Correção postada em #910.

### Próximos passos

1. Validar em aparelho real (só o dono tem o Samsung A16): `install.sh` →
   `garraia doctor` → `garra-mcp-server` sob host MCP com env filtrado.
2. Fechar #910 quando o repórter confirmar a instalação, e #911 (não se aplica
   ao binário `garra`; o job `android` do `ci.yml` mantém o invariante).
3. Nota de manutenção: o `install.ps1` servido pelo `garraia.org` está ~700
   chars atrás do `main` (a nota de paridade da regra 16 que entrou no #914).
   É comentário, não comportamento — o sync diário resolve. Se quiser antes,
   é um publish manual no Lovable.

## Concluído em 2026-09-02 (Fase 0 Garra Mobile + fix Dependabot Updates)

- **Fix dos runs falhando do Dependabot Updates (#281-283)**: entradas
  `docker`/`docker-compose` apontando para `/deploy/docker` (que nunca
  existiu no repo público — layout do privado) removidas do
  `.github/dependabot.yml`; bumps `futures 0.3.34` + `toml 1.1.5`
  pré-aplicados à mão para contornar o bug upstream dependabot-core
  [#12487](https://github.com/dependabot/dependabot-core/pull/12487)
  (VersionResolver vs LockfileUpdater em workspaces).
- **Fase 0 Garra Mobile Local ([ADR 0016](docs/adr/0016-mobile-termux-local-first.md))**
  na v0.3.6: job `build-android-arm64` no `release.yml` (bionic
  `aarch64-linux-android` via cargo-ndk; openssl vendido; asset
  `garraia-android-aarch64` aditivo, regra 15); branch Termux no
  `install.sh` + suíte `tests/install_sh/detect_platform.sh`; braço
  `("android", "aarch64")` no `garra update`; `garra doctor` novo
  subcomando (sysexits 0/2/65, `--json`/`--strict`, probe SSRF-vetado);
  `llamacpp` keyless wired no CLI (chat/ask/set-model) e no bootstrap do
  gateway (lockstep `provider_key_env`).
- **Fix shellcheck herdado de #904**: a prosa "# shellcheck list of the
  installer job" em `tests/install_sh/detect_platform.sh` era parseada
  como diretiva (SC1073/SC1072) e derrubava o job Install.sh shellcheck
  no `main` desde 2026-09-02T17:01Z.

### Próximos passos (Fase 0 → v1)

1. **Release v0.3.6** — validar o job `build-android-arm64` via
   `workflow_dispatch` antes da tag; tag + GH release com o asset android +
   `.sha256`; **publish manual do site na Lovable é passo do dono** (regra
   17 — o merge não muda o que garraia.org serve).
2. **Aparelho real** (dono): Termux → `curl install.sh | bash` →
   `garraia doctor` → `garraia chat` na cloud/LAN; depois da tag,
   `garraia update` dentro do Termux.
3. **v1 — companion Kotlin/Compose** (ADR 0016): RUN_COMMAND +
   `allow-external-apps`, cap 100KB no PENDING_INTENT, detecção do fork
   Play, foreground service.

## Concluído em 2026-09-02 (auditoria docs ↔ código)

- **Reconciliação de `README.md`, `ROADMAP.md` e `TODO.md` com `main@v0.3.5`**:
  662 afirmações verificadas contra código, CI e API do GitHub; 300 corrigidas.
  Destaques: MSRV 1.94 → 1.95 no badge/Quick Start; `--features tls` não existe
  no binário (documentado `cargo build -p garraia --features garraia-gateway/tls`);
  bloco `embeddings:`/`memory.auto_extract` reescrito na forma real do
  `AppConfig`; transports MCP aceitos no `config.yml` (`stdio`/`http`);
  matriz de assets ganha os bundles do Garra Desktop; `POST /v1/messages` +
  `garra agents setup` (plan 0360 / ADR 0014) documentados pela primeira vez;
  contagens unificadas (22 crates, 33 migrations, 37 tabelas, 32 sob FORCE RLS,
  6 binários CLI, wasmtime 48). ROADMAP: ~50 checkboxes `[ ]` já entregues
  marcados com evidência; contradições GAR-410 / GAR-603 / GAR-641 (9/10)
  resolvidas; §7 e cabeçalho atualizados; nova §4.4 (canais sem wiring).
- **Docs irmãos sincronizados** no mesmo PR: `README.pt-BR.md`, `CLAUDE.md`,
  `CHANGELOG.md` ([0.3.4] e [0.3.5] completados), `docs/installation.md`
  (MSRV + receita Docker que fazia `ENTRYPOINT ["garraia"]` de um binário
  `garra`), `docs/configuration.md`/`docs/memory.md`/`docs/hardening-gateway.md`
  (chaves inventadas `auto_extract`/`extraction_interval`/`max_facts`,
  `--features tls`), `CONTRIBUTING.md` (MSRV, links `linear.app`),
  `plans/README.md` (linha 0362; 0358 mergeado; 0022-0024 reapontados),
  `docs/adr/README.md` (data do 0009), `.github/dependabot.yml` (comentário
  MSRV).

## Concluído em 2026-09-01 (release v0.3.5 — Garra Desktop Linux + Chat Bar)

- **Release v0.3.5 publicada** (plan 0362, Amendment 2026-09-01 do ADR 0015):
  Release run #13 via `workflow_dispatch` com os 10 jobs verdes (incl. os
  best-effort `package-linux`, `build-linux-desktop`, `build-windows-aarch64`,
  `build-windows-installer`), Deploy #12 manual e `install-endpoints.yml` #7
  verde no mesmo dia. 47 assets, incluindo
  `garraia-desktop-linux-x86_64.{deb,AppImage}`.
- **Garra Desktop para Linux** (`.deb` + AppImage x86_64 via bundler Tauri):
  job best-effort `build-linux-desktop` no `release.yml` + gate
  `build-linux-bundles` no `desktop.yml`, `scripts/build-desktop-linux.sh`
  (irmão do `build-installer.ps1`). O `.deb` declara
  `Provides/Conflicts/Replaces: garraia` porque instala o sidecar em
  `/usr/bin/garraia`. Docs em `docs/installation.md` §"Garra Desktop on Linux".
  Antes disso, quem baixava o AppImage esperando o papagaio recebia a CLI.
- **Garra Chat Bar**: barra flutuante (`chat_bar.rs`, `ui/chat-bar.html`)
  substitui o quick-chat (`quick_chat.rs`/`quick-chat.html` removidos);
  `Ctrl+Space`, item da bandeja, posição/visibilidade persistidas em
  `chat-bar.json`; cliente WebSocket compartilhado em `ui/ws.js`. Uma única
  sessão `parrot-desktop` com o papagaio.
- **Streaming no `/ws/parrot`**: frames `{"type":"chunk"}` por delta + o
  `{"type":"response"}` final autoritativo (`parrot_ws.rs`).
- **Papagaio visível de novo**: `ui/assets/parrot-sprite.png` estava no
  `.gitignore` (todo MSI da v0.3.4 embarcava um overlay transparente que ainda
  comia cliques); commitado + job `assert-ui-assets` no CI.
- **Deps de segurança**: argon2 0.6 + pbkdf2 0.13 + password-hash 0.6.1 em
  `garraia-auth` (GAR-669 slice 3, fecha o Dependabot #430; registrado em
  `docs/security/dependabot-status.md`).
- **Fixes menores**: `.deb` da CLI volta a carregar LICENSE/README (#897);
  `install-endpoints.yml` sobrevive a errexit e imprime o código HTTP (#892);
  `tests/install_ps1/platform.ps1` em ASCII puro para o PSScriptAnalyzer;
  `set -euo pipefail` no `Get version` do `package-linux`; bumps do dependabot
  (#894/#895).

## Concluído em 2026-08-31 (release v0.3.4 + pacotes Linux + Windows ARM64)

- **Release v0.3.4 publicada** (plan 0361, ADR 0015): `[Unreleased]` fundido na
  seção `[0.3.4]` do CHANGELOG (data 2026-08-31). Primeira release a exercitar
  a matriz do plan 0359 (archives, MSI/NSIS, `install.ps1`); 43 assets.
  Publicação: Release #12 via `workflow_dispatch` (`version=v0.3.4`) + Deploy
  #11 manual (tag via `GITHUB_TOKEN` não dispara workflows de tag-push —
  documentado no runbook §2/§4); `install-endpoints.yml` #6 verde em seguida.
- **Pacotes Linux `.deb`/`.rpm`/AppImage** no novo job best-effort
  `package-linux` do `release.yml`: nfpm 2.47.0 + appimagetool 1.9.1, ambos
  pinados por versão + SHA-256; empacotam os binários já buildados
  (`/usr/bin/garraia`; `.deb` exige `libc6 >= 2.35`); nomes de asset sem
  versão. Config em `packaging/`. ADR 0015 registra a decisão de toolchain
  (nfpm vs cargo-deb/fpm; appimagetool 1.9.1 porque o AppImageKit 13 foi
  marcado obsoleto pelo upstream).
- **Windows ARM64 nativo best-effort**: job `build-windows-aarch64`
  (`aarch64-pc-windows-msvc`; wasmtime é Tier 3 nesse alvo — falha não bloqueia
  a release), `garra update` com o arm `(windows, aarch64)` + primeiro módulo
  de testes do `update.rs`, `install.ps1` instalando o nativo (pinar
  `GARRAIA_VERSION < v0.3.4` em ARM64 dá 404 — caveat documentado).
- **Paridade de testes dos instaladores** (regra 16): nova suíte
  `tests/install_ps1/platform.ps1` (registrada no `installer-powershell` do
  ci.yml) e caso mixed de `SHA256SUMS` com `.deb`/`.rpm`/`.AppImage` nos
  `checksum_format` **dos dois lados** (o sh só cobria o irmão `.sha256`).
- **Docs sincronizadas**: READMEs (incl. a linha estale do pt-BR que dizia
  "MSI/APK até a v0.2.1"), `docs/installation.md` (tabela + seção Linux
  packages + caveat `garra update` sob pacote root-owned), `docs/releasing.md`
  (matriz de assets + verificação + Deploy manual), wiki, ROADMAP §4.1
  (restantes: só DMG notarizado + AppImage aarch64), CLAUDE.md regra 15
  (lista aditiva ganha `.deb`/`.rpm`/`.AppImage`); typo do ADR 0014 (plan
  0360, não 0361) corrigido.

## Concluído em 2026-08-27..30 (v0.3.3 + plans 0355-0360)

- **Release v0.3.3** (2026-08-27): primeira com `install.sh` como asset de
  release (13 assets: 5 binários crus + `install.sh` + `SHA256SUMS`).
- **wasmtime 47 → 48 + MSRV 1.94 → 1.95** (PR #865, 2026-08-28): migra a API
  WASI; `ci.yml` ganha o job `MSRV check (1.95)`. *(Badges e docs seguiram em
  1.94 até 2026-09-02.)*
- **sqlx 0.9** (PR #868): `SqlSafeStr` enforçado pelo compilador;
  `AssertSqlSafe` só em alvos de teste (regra 5 do CLAUDE.md).
- **Guard SSRF centralizado** em `garraia_common::ssrf` (`vet_url` +
  `pinned_client`; PRs #869/#883/#889; regra 14 do CLAUDE.md).
- **`garra chat`**: spinner de atividade + `Ctrl+C` cancela o turno em vez de
  matar o processo (PR #884); default Ollama `qwen3.8:latest` (plan 0357).
- **ADR 0013** (plan 0355): motor de recorrência RFC 5545 em
  `garraia-workspace::recurrence` + `tasks_recurrence_worker` (migration 033)
  e lifecycle dos servidores MCP.
- **Interop Hermes ↔ Garra via MCP** (PR #859); workflow
  `codeql-apply-dismissals` (PR #871); `wiki/` sincronizado com o GitHub Wiki
  (`wiki-sync.yml`); lopdf 0.44 (plan 0356) e rmcp 1.7 → 2.2 (plan 0358, PR
  #876) destravados em 2026-08-29.
- **`garra agents setup|status|link|rollback|web`** (plan 0360, front-end do
  AgentDeck para provisionar GarraIA/OpenClaw/Hermes/Claude Code com um mesmo
  provedor+modelo) + **shim Anthropic-compatible `POST /v1/messages`**
  (ADR 0014, 2026-08-30) para o Claude Code apontar para o gateway. *(Ficou fora
  do README/ROADMAP/CHANGELOG até 2026-09-02.)*
- **`install.ps1`** (`irm | iex`) + archives `.tar.gz`/`.zip` + MSI/NSIS via
  `build-installer.ps1` (plan 0359, PR #878, 2026-08-30).

## Concluído em 2026-08-18 (cleanup total + v0.3.1/v0.3.2)

- **Repo zerado e verificado**: 0 issues abertas, 0 PRs abertos, só a branch
  `main` (ainda verdadeiro em 2026-09-02). Trigger `garra-routine-trigger.yml`
  **desativado** no GitHub (`gh workflow disable`, reversível; o arquivo ainda
  tem o `schedule` — o estado vive só no GitHub) — era ele que mantinha 1 issue
  de tracking rolante.
- **Linear descontinuado**: planejamento interno migrou para o tracker interno.
  README/ROADMAP/CLAUDE.md atualizados (links mortos removidos dos docs de topo;
  `plans/README.md` e `docs/adr/README.md` mantêm as URLs antigas como índice
  histórico; IDs `GAR-xxx` preservados).
- **Fix crítico LGPD** (plan 0354, PR #843): `POST /v1/me/anonymize` retornava
  **500 em toda chamada** desde junho (coluna fantasma `user_identities.login`
  portada do repo interno sem o schema — regra 14). Agora anonimiza
  `provider_sub` + `users.email` + `group_invites.invited_email` com token
  determinístico de UUID completo. Revisado por security-auditor +
  code-reviewer. Era a causa do cargo-mutants vermelho desde 2026-04-28.
- **Gap estrutural de CI fechado** (PR #843): job `auth-integration` roda os 15
  binários de integração do garraia-auth (matriz RLS 81 cenários) em todo PR —
  antes o `cargo test --workspace` os pulava silenciosamente
  (`required-features`). Promover a required check: tracker interno #164.
- **Deps consolidadas** (PR #844): jsonwebtoken 11, validator 0.21, base64
  0.23, serial_test 4, itertools 0.15, uuid/tauri, e **wasmtime 47 em par**
  (grupo dependabot novo evita o par quebrado; 47 → 48 + MSRV 1.95 vieram no
  PR #865 em 2026-08-28). lopdf destravado em 2026-08-29 (0.42→0.44 com a
  feature `time` off, plan 0356) e **rmcp destravado no mesmo dia** (1.7→2.2,
  `ContentBlock`, plan 0358) — do #163 resta só o salto 3.x. h2 0.4.16
  (RUSTSEC-2026-0258).
- **CI higiene** (PR #842): `timeout-minutes` em e2e/playwright (2 runs de 6h
  presos no download do Chromium em 2026-08-17), `Cross.toml` para o build
  ARM64.
- **Releases**: **v0.3.1** (fix LGPD + deps, 4 binários) e **v0.3.2** (PR #846:
  cross da git + **sqlx native-tls → rustls** `tls-rustls-ring-native-roots`) —
  **primeira release com `garraia-linux-aarch64`** (5 binários).
- Issue #827 (domínio `get.garraia.cloud`) fechada *not planned* — 429 mitigado
  por release asset + jsDelivr (#826); RUSTSEC do `lru` migrado para o tracker
  interno #162 (re-triage ≤ 2026-11-14).

## Histórico (maio–junho 2026, sessões `garra-routine`)

Registro das entregas das sessões autônomas anteriores. Todos os PRs abaixo
foram mergeados (ver `plans/README.md` para hash e data de cada um).

### 2026-06-10

- GAR-835 / plan 0297 — Docs Tier 2 scaffold: migration 026 + POST/GET /v1/groups/{group_id}/doc-pages:
  - Migration `026_doc_pages.sql`: `doc_pages` table with FORCE RLS, NULLIF fail-closed group
    isolation policy, `GRANT SELECT/INSERT/UPDATE` to `garraia_app`, keyset + parent indexes.
  - `WorkspaceAuditAction::DocPageCreated` → `"doc_page.created"` added to `garraia-auth`.
  - `docs.rs`: `CreateDocPageRequest`, `DocPageResponse`, `DocPageSummary`, `ListDocPagesResponse`,
    `ListDocPagesQuery`; `create_doc_page` (POST 201, authz DocsWrite) and `list_doc_pages`
    (GET, cursor-keyset, optional `parent_page_id` filter, authz DocsRead); 6 unit tests pass.
  - Routes wired in all 3 `mod.rs` branches (full / auth-stub / no-auth stub).
  - `openapi.rs`: paths + schemas registered.
  - ROADMAP §3.8 Tier 2: `doc_pages` schema + 2 API endpoints marked ✅.
  - PR #706 squash-merged 2026-06-10 (`54f88bc`) — 20/20 CI green.

### 2026-06-05..06

- GAR-806 / plan 0269 — GET /v1/groups/{group_id}/tasks/{task_id}/comments/{comment_id}:
  - `get_task_comment` handler in `comments.rs`: validates group_id, TasksRead check,
    SET LOCAL both RLS configs, single query (`task_comments WHERE id=$1 AND task_id=$2 AND deleted_at IS NULL`),
    returns `CommentResponse`; 404 for deleted/cross-group/unknown (no existence leak).
  - Route wired as `get(tasks::get_task_comment)` alongside delete+patch in all 3 `mod.rs` branches.
  - `super::tasks::comments::get_task_comment` added to `openapi.rs` paths list.
  - ROADMAP §3.8 and §3.4 updated with GET single task-label (GAR-802) and GET single comment (GAR-806).
  - 6 unit tests: serializes all fields, nil author_user_id → null, nil edited_at → null,
    edited_at UTC ISO-8601 Z, nil UUID round-trip, task_id preserved.
  - `cargo clippy --workspace` clean (0 warnings). 12 total comments tests pass.
  - Branch `routine/202506061830-get-task-comment`; squash-merged PR #655 (`760dfd8`) 2026-06-06.

- GAR-800 / plan 0266 — PATCH /v1/groups/{group_id}/task-labels/{label_id}:
  - `PatchTaskLabelRequest { name, color }` + `patch_task_label` handler in `labels.rs`.
  - COALESCE UPDATE (at least one field required → 400, 404 on 0 rows, 409 on duplicate name).
  - `WorkspaceAuditAction::TaskLabelEdited` added to `audit_workspace.rs` (PII-safe).
  - Routes wired in all 3 `mod.rs` branches (full / auth-only stub / no-auth stub).
  - OpenAPI: `super::tasks::labels::patch_task_label` path + `PatchTaskLabelRequest` schema.
  - 6 unit tests: name-only / color-only / both-absent roundtrip, hex valid/invalid, response nil-UUID.
  - `cargo clippy --workspace` clean; 634 unit tests pass. Branch: `routine/202506060020-task-label-patch`.
  - Merged PR #649 (`28d052a`).

- GAR-798 / plan 0265 — GET /v1/threads/{thread_id}:
  - `get_thread` handler in `chats.rs` (before `patch_thread`): validates group_id, ChatsRead check,
    SET LOCAL both RLS configs, single JOIN query (`message_threads JOIN chats WHERE group_id = $2`),
    returns `ThreadDetailResponse`; 404 for cross-group or unknown threads (no existence leak).
  - Route wired as `get(chats::get_thread).patch(chats::patch_thread)` in all 3 `mod.rs` branches.
  - `super::chats::get_thread` added to `openapi.rs` paths list.
  - Removed now-unused standalone `patch` import from `mod.rs`.
  - 6 unit tests: serializes all fields, nil title → null, nil created_by → null,
    unresolved → null resolved_at, resolved → UTC ISO-8601 Z timestamp, nil UUID round-trip.
  - `cargo clippy --workspace` clean (0 warnings). Branch: `routine/202506051820-get-thread`.
  - Merged PR #646 (`7913904`).

- PR #643 (docs/mark-plan-0263-merged) — merged (20/20 CI green); GAR-794 fechado.

- GAR-795 / plan 0264 — PATCH /v1/groups/{group_id}/tasks/{task_id}/comments/{comment_id}:
  - `TaskCommentEdited` variant added to `WorkspaceAuditAction` in `garraia-auth`.
  - `EditCommentRequest` + `EditedCommentResponse` types in `comments.rs`.
  - `patch_task_comment` handler: sender-only (404 for other authors), body_md 1-50k validated,
    `edited_at = now()` in same UPDATE, audit `body_len` only (no PII).
  - Route wired in all 3 `mod.rs` branches; OpenAPI path + components registered.
  - 6 unit tests pass. `cargo clippy --workspace` green (622+6 tests, 0 warnings).
  - Closes CRUD gap: POST/GET/DELETE were GAR-520; PATCH was missing.
  - Squash-merged PR #644 (`6974812`) 2026-06-05 — 20/20 CI green.

- GAR-794 / plan 0263 — POST /v1/me/invites/{invite_id}/accept:
  - `accept_my_invite` handler in `me.rs`: UUID-based authenticated accept.
  - Atomic tx: UPDATE group_invites (with all terminal guards in WHERE) + INSERT group_members + audit InviteAccepted.
  - 410 (expired) distinguished from 404 via follow-up SELECT when UPDATE returns None.
  - 409 (already member) via SQLSTATE 23505 on group_members INSERT.
  - Route registered in all 3 mod.rs branches; OpenAPI path + AcceptMyInviteResponse schema registered.
  - 6 unit tests covering: serialization, no-PII fields, role variants, nil UUID round-trip, PendingInviteSummary excludes accepted_at, exactly-3-fields shape.
  - Completes the invite lifecycle: list (GAR-777) → accept (GAR-794) / decline (GAR-783); token-based accept (plan 0019) unchanged.

### 2026-06-02..03

- GAR-777 / plan 0255 — GET /v1/me/invites (caller-scoped pending group invites inbox):
  - Merged PR #621 (`762d63c`) after CI went 20/20 green; bookkeeping PR #624 (docs/mark-plan-0255-merged) merged.

- GAR-780 / plan 0257 — GET + DELETE /v1/groups/{id}/invites/{invite_id} (invite revocation):
  - Migration 024: `revoked_at` + `revoked_by` columns on `group_invites`; recreated partial unique index to exclude revoked rows (enables re-invite after revocation).
  - `WorkspaceAuditAction::InviteRevoked` variant + `"invite.revoked"` string + test assertion.
  - `list_invites` WHERE updated: `AND revoked_at IS NULL`.
  - `get_invite` handler: returns `InviteSummary` (404 if not found/accepted/revoked).
  - `revoke_invite` handler: `UPDATE SET revoked_at = now()`, emits `InviteRevoked` audit event, 204 No Content (404 if already accepted/revoked).
  - Routes in all 3 `mod.rs` branches. OpenAPI paths + schemas (`InviteSummary`, `ListInvitesResponse`).
  - 5 unit tests (serialization, cursor, role round-trip, no `revoked_at` in response).
  - Squash-merged PR #625 (`46a8658`) 2026-06-03 — 20/20 CI green; bookkeeping PR (docs/mark-plan-0257-merged) merged.

### 2026-05-31..06-01

- GAR-767 / plan 0246 — GET /v1/me/files (caller-scoped uploaded-files inbox):
  - `ListMyFilesQuery` struct with `group_id` (required), `after`, `limit`, `folder_id` (optional).
  - `MyFileSummary` fields: `id`, `group_id`, `name`, `mime_type`, `size_bytes`, `folder_id` (skip_if_none), `created_at`, `updated_at` (skip_if_none).
  - `MyFilesResponse` with `items` + `next_cursor` (skip_serializing_if None).
  - 4-branch query (cursor × folder_id filter), keyset on `(files.created_at DESC, files.id DESC)`.
  - Route `.route("/v1/me/files", get(me::list_my_files))` registered in all 3 `mod.rs` branches.
  - OpenAPI annotation + component registration in `openapi.rs`.
  - 8 new unit tests (serialization, limit clamp, folder filter, cursor, large size).
  - Branch `routine/202506010015-me-files-inbox`; merged 2026-06-01 via PR #603.

- GAR-765 / plan 0245 — GET /v1/me/chats (caller-scoped chat membership inbox):
  - `ListMyChatsQuery` struct with `group_id` (required), `after`, `limit`, `type` (optional).
  - `ChatMembershipSummary` fields: `chat_id`, `group_id`, `name`, `type`, `role`, `joined_at`, `muted`, `last_read_at`.
  - `MyChatsMembershipResponse` with `items` + `next_cursor` (skip_serializing_if None).
  - 4-branch query (cursor × type filter), keyset on `(cm.joined_at DESC, cm.chat_id DESC)`.
  - Route `.route("/v1/me/chats", get(me::list_my_chats))` registered in `mod.rs`.
  - OpenAPI annotation + component registration in `openapi.rs`.
  - 8 new unit tests (serialization, type filter validation, cursor, muted/last_read_at).
  - Branch `routine/202605311818-me-chats-inbox`; merged 2026-05-31 via PR #601 (`2bf1f5b`).

### 2026-05-25..29

- GAR-733 / plan 0215 — Search slice 14 (`types=groups` group name FTS):
  - `SearchResultType::Group` variant; `include_groups: bool` in `ValidatedSearch`.
  - `parse_and_validate`: recognizes `"groups"`, rejects non-user scope with 400.
  - `GroupSearchRow` struct + `fetch_groups()` async (runtime `to_tsvector('simple', g.name)`).
  - Handler block: `if validated.include_groups { ... }` mapping to `SearchResult`.
  - 6 unit tests (scope guards + multi-type combos). No migration needed — FORCE RLS migration 018.
  - PR #561 squash-merged 2026-05-29 (`1bb2f10`).

- GAR-705 / plan 0187 — Health run 30: all surfaces clean, priority (i). PR #508 squash-merged (`ef040ad`).

- GAR-467 / plan 0188 — Q6.5 Mutation Testing — audit_event observability coverage:
  - Added `count_audit_action(...) == 1` assertion to all 7 terminals of `verify_credential_with_ctx`.
  - Added `row.ip.is_some()` assertion to all non-argon2id terminals (T3–8).
  - New test `null_stored_hash_emits_unknown_hash_audit`: seeds user with NULL password_hash,
    asserts `Err(UnknownHashFormat)` + 1 audit row committed + ip populated.
  - Total: 11 integration tests (was 10). Tests-only PR, no production code changes.
  - PR #509 squash-merged (`a1b0fdd`).

- GAR-702 / plan 0184 — Health run 28: all surfaces clean, priority (i). PR #504 squash-merged.

- GAR-703 / plan 0185 — Search slice 5 (`types=files` file name FTS):
  - `SearchResultType::File` variant added.
  - `include_files: bool` in `ValidatedSearch`.
  - `parse_and_validate`: recognizes `"files"`, rejects non-group scope.
  - `FileSearchRow` struct + `fetch_files()` async function (runtime tsvector 'simple').
  - Handler: `if validated.include_files { ... }` block mapping to `SearchResult`.
  - 6 new unit tests; `unknown_type_rejected` updated to use `"tasks"` (not `"files"`).
  - ROADMAP.md + plans/README.md + TODO.md updated.
  - Branch: `routine/202605251215-search-slice5-files`, PR #505, merged `bb8c040`.

- GAR-697 / plan 0179 — Search slice 4 (`has_attachment` filter):
  - Migration 020 (`message_attachments` M:N join table, FORCE RLS via JOIN
    through messages, índice `message_attachments_message_idx` para o EXISTS
    subquery path).
  - `search.rs`: `SearchQuery.has_attachment: Option<bool>`, validação (rejeita
    quando `types` não inclui `messages`), predicado SQL EXISTS-equality trick.
  - Tests: 5 unit tests novos (slice 4 block), S18/S19/S20 integration scenarios.
  - ROADMAP.md + plans/README.md + TODO.md atualizados.
  - Branch: `routine/202605250015-search-has-attachment`; merged 2026-05-25 via PR #498 (`be8c880`).

## Parcialmente concluído

- GAR-603 Runpod Load Balancer Serverless:
  - Concluído por evidência estática/docs: `garra start` em modo HTTP,
    container bindando `0.0.0.0`, rotas `/ping` e `/health`, `PORT`/`HOST`,
    Dockerfile sem REPL, receita local Docker, settings Runpod e distinção
    queue-based vs Load Balancer.
  - Pendente: smoke Docker local e smoke público
    `https://<ENDPOINT_ID>.api.runpod.ai/ping`.
  - Pendente técnico: suporte a `PORT_HEALTH` separado quando a health port
    precisar diferir de `PORT`; hoje a documentação exige `PORT_HEALTH=PORT`.
- GAR-641 Garra Learning Agent (9/10): tudo entregue exceto GAR-646 Skill
  Retriever — `retriever.rs` é stub que retorna erro até a Fase 2.1; o CLI
  de override (`garra skills approve|lock|rollback|...`) e o módulo
  `skill_override` também são stubs (só a Web UI faz isso hoje).
- Desktop auto-updater: `tauri-plugin-updater` ligado (`check_for_updates`/
  `install_update` na bandeja) mas inerte — sem chave de assinatura e nenhum
  workflow publica `latest.json` (`docs/releasing.md` §Débito conhecido).

## Adiado com justificativa

- GAR-372 / Fase 2.1 RAG embeddings: scaffold do crate `garraia-embeddings`
  entregue (PR #396, 2026-05-18 — traits + `DeterministicProvider`); faltam o
  `PgVectorStore` real (sqlx/pgvector sobre `memory_embeddings`), o
  `MxbaiProvider` (candle, ADR 0001/0002) e o wiring em learning/agents.
  Adiado por ser o maior slice aberto da Fase 2 e pré-requisito do GAR-646.
- GAR-374 / Object storage S3-compatible validation: adiado por depender de
  MinIO/S3/R2/GCS ou CI com serviço externo configurado (o `S3Compatible`
  existe atrás da feature `storage-s3`). Desde #1230 o step `storage-s3` do
  job `clippy` exercita MinIO real (testcontainer com a imagem do quay.io e
  `GARRAIA_REQUIRE_DOCKER=1`); o que segue adiado é S3/R2/GCS de produção.
- GAR-410 / CredentialVault final: adiado por ser item crítico de segurança e
  amplo. O que já existe: leitura de secrets centralizada em
  `garraia-config::auth` (plan 0046) e refactor do `admin/secrets.rs` (plan
  0133). O que falta: gateway consumindo o cofre como fonte única, rotação de
  chaves, master key via argon2id. (ROADMAP §1.1 dizia "mergeado em
  2026-05-17" — corrigido para "parcial" em 2026-09-02.)
- GAR-504 / benchmark evidence run: o run em VM x86_64 está versionado em
  `benches/agent-framework-comparison/results/2026-08-28-vm/` e alimenta a
  tabela do README; só o run de referência no droplet 1 vCPU / 1 GB segue
  adiado por depender de infra externa.
- Execução async/provider-backed das native skills GarraMaxPower: ✅ Done —
  seam `SkillCompleter` (inversão de dependência, sem edge skills→agents) +
  `run_provider_backed` + `AgentTeam::run_with_completer` + `garra max-power`
  com provider resolvido pela mesma chain do `garra chat`; degrada para o
  modo determinístico offline quando não há provider (com hint explícito).

## Pendências abertas

- `ROADMAP.md` continha dezenas de itens `[ ]` já entregues — reconciliado em
  2026-09-02 apenas onde havia evidência clara (path:line). Itens sem evidência
  ficaram `[ ]`.
- Débitos de código encontrados na auditoria de 2026-09-02 (viram itens, não
  patches na PR de docs) — **limpos 2026-09-15 (PR de débitos):**
  - ~~`sessions.db` cai em `~/.garraia/data/`~~ ✅ — `server.rs` agora usa
    `AppConfig::resolved_data_dir()` (fonte única, mesmo `memory.db`/`admin.db`).
  - ~~Feature `tls` sem passthrough no binário `garraia`~~ ✅ — resolvido pelo
    PR #1213 (`tls = ["garraia-gateway/tls"]`).
  - `docker-compose.turboquant.yml` monta `docs/deployment/config.turboquant.yml` — **resolvido 2026-09-11**: config criado (provider `llamacpp` keyless apontando para o serviço `llama-turboquant:8080`).
  - ~~`benches/agent-framework-comparison/results/2026-08-28-vm/README.md:12`
    cita checkout `ea06286`~~ ✅ — corrigido para `f34cbfa` (o que
    `environment.txt:42` registra).
  - ~~Comentário "16 binários" em `ci.yml`~~ ✅ — corrigido para 15 (contagem
    real de `crates/garraia-auth/tests/*.rs`; `common/` é módulo, não binário).
  - `MemoryConfig` não tem `auto_extract`/`extraction_interval`/`max_facts`
    (a extração roda em todo turno, sem knob) — **resolvido 2026-09-15**: chaves
    `memory.auto_extract` (default `true`) e `memory.max_facts` (teto por turno,
    maior confidence) implementadas com gate no `AgentRuntime` + wiring no
    bootstrap; `extraction_interval` deliberadamente não implementado (menor
    ganho, exige contador por sessão).
  - ~~`.claude/commands/garra-routine.md` ainda instrui consultar o Linear~~ ✅ —
    já atualizado (linha 16 documenta a descontinuação do Linear; nenhuma
    instrução remanescente de consultar o Linear).
- ~~`install-endpoints.yml`: tolerância `KNOWN_PRE_PS1_TAG="v0.3.3"`~~ ✅ —
  bloco já removido do workflow (nenhuma ocorrência); só resta o marker de
  frescor com nota sobre tolerâncias futuras.
- `GAR-492`: decidir no tracker interno se o épico fecha como MVP completo ou
  se abre follow-ups — **execução provider-backed das native skills ✅ Done**
  (PR #1218); resta o dogfood em bug real com relatório de review.

## Decisões tomadas

- 2026-09-02: reconciliar docs com código **só** com evidência apontável;
  manter as seções históricas de maio–junho como registro datado (com a nota
  sobre o Linear no topo) em vez de apagá-las; bugs de código achados durante
  a auditoria viram pendências aqui, não patches na PR de docs.
- 2026-05-24: marcar GAR-603 como parcialmente concluído, não totalmente
  fechado — a implementação/documentação está presente, mas falta prova
  operacional recente em Docker e Runpod público.
- 2026-05-24: criar `TODO.md` como backlog operacional, evitando sobrecarregar
  `ROADMAP.md` com detalhes de sessão.

## Próximos passos recomendados

1. ~~Promover `Auth Integration (test-support)` a required check do ruleset
   (tracker interno #164)~~ — **feito**: é um dos 7 checks obrigatórios do
   ruleset `Protect main` (confirmado em 2026-10-30; o `cargo-mutants` semanal
   segue verde).
2. Retomar o salto **rmcp 2.2→3.x** quando houver janela (tracker interno
   #163). `Cargo.lock` está em 2.2.0; o 3.x mantém
   `ContentBlock`/`Role`/`PromptMessage` e as features que usamos, mas adiciona
   módulos novos (`mrtr`, `request_state`, `service/client/`, `mcp_headers`)
   ainda não auditados. O `@dependabot ignore` de rmcp foi aplicado por
   comentário em PR, não pelo `.github/dependabot.yml`. lopdf fica em 0.44 com a
   feature `time` desligada até um release > 0.44.0 trazer o fix do upstream
   #518.
3. ~~Re-triage do RUSTSEC-2026-0253 (`lru` via aws-sdk-s3) até 2026-11-14~~ —
   **fechado em 2026-09-12**: `lru` 0.18.4 no `Cargo.lock`, ignore removido dos
   dois arquivos (NOTE em `deny.toml`); as exceções vivas estão na #1667
   (renovadas até 2026-12-31 em 2026-10-30).
4. ~~Limpar o bloco `KNOWN_PRE_PS1_TAG` do `install-endpoints.yml` e ajustar
   `.claude/commands/garra-routine.md` para o tracker interno~~ — **feito
   2026-09-11** (ver bloco de conclusão no topo).
5. Desktop (ROADMAP §4.1): chave de assinatura + `latest.json` para o
   `tauri-plugin-updater`; DMG notarizado; AppImage aarch64
   (`--runtime-file` + segundo pin de runtime).
6. Fase 2.1 (GAR-372 → GAR-646): `PgVectorStore` + `MxbaiProvider` + wiring do
   Skill Retriever — único item aberto do épico GAR-641.
7. Débitos de código da auditoria (ver Pendências): começar por
   `sessions.db` no config dir e pelo passthrough `tls` no binário — ambos
   pequenos e com docs já apontando para o comportamento esperado.
8. Rodar smoke Docker GAR-603:
   `docker build -t garraia:local .`,
   `docker run --rm -p 3888:3888 garraia:local`,
   `curl -fsS http://localhost:3888/ping`,
   `curl -fsS http://localhost:3888/health`;
   depois o smoke público Runpod `curl -fsS https://<ENDPOINT_ID>.api.runpod.ai/ping`
   quando houver endpoint. Abrir follow-up para `PORT_HEALTH` separado só se o
   Runpod exigir listener distinto de `PORT`.
9. Decidir destino de GAR-492 (ver Pendências).
10. A cada release, repetir o checklist de sincronia dos docs: versão, badge
    MSRV, contagens (crates / migrations / tabelas / FORCE RLS / binários /
    wasmtime), matriz de assets do `release.yml`, bloco novo aqui e no
    cabeçalho do ROADMAP, `[Unreleased]` do CHANGELOG. Candidato a virar seção
    do `docs/releasing.md`.
