# GarraIA — Wiki

Bem-vindo à wiki pública do **GarraIA** — framework de agentes de IA em Rust, **100% local**, open source (MIT). Binário único de ~16 MB, ~13 MB de RAM em idle, com memória vetorial, modo de voz e 11 canais de chat (Telegram, Discord, Slack, WhatsApp, iMessage e mais) — seus dados nunca saem da sua máquina.

- **Repositório:** https://github.com/michelbr84/GarraRUST
- **Site:** https://garraia.org
- **Releases:** https://github.com/michelbr84/GarraRUST/releases

## Escolha seu caminho

| Quero… | Comece por |
|---|---|
| Instalar e rodar em 5 minutos | [Instalação e Primeiros Passos](Instalacao-e-Primeiros-Passos) |
| Conhecer os comandos do CLI | [Referência da CLI](Referencia-da-CLI) |
| Configurar provedores, canais e secrets | [Configuração](Configuracao) |
| Conectar Telegram, voz, MCP, VS Code, plugins | [Guias de Integração](Guias-de-Integracao) |
| Entender como funciona por dentro | [Arquitetura e ADRs](Arquitetura-e-ADRs) |
| Ligar dispositivos fisicos (MQTT, Home Assistant, Arduino, Raspberry Pi) | [docs/hardware.md](https://github.com/michelbr84/GarraRUST/blob/main/docs/hardware.md) |
| Operar com segurança / reportar vulnerabilidade | [Segurança e Operação](Seguranca-e-Operacao) |
| Contribuir ou ver o roadmap | [Contribuir, Roadmap e FAQ](Contribuir-Roadmap-e-FAQ) |

> Esta wiki é a **porta de entrada**: o conteúdo técnico canônico vive versionado em [`docs/`](https://github.com/michelbr84/GarraRUST/tree/main/docs) e no [README](https://github.com/michelbr84/GarraRUST/blob/main/README.md).

## Novidades

- **[v0.5.6 — Novidades](Novidades-v0.5.6)** · **[What's New in v0.5.6 (English)](Whats-New-v0.5.6)**
  — manutenção e segurança sobre a v0.5.5: **wasmtime 51.0.2** fecha três
  advisories do RustSec no runtime de plugins (RUSTSEC-2026-0691/0692/0693); o
  `latest.json` volta a carregar as notas da release (#2075). Sem mudança de
  comportamento nem migração.
- **[v0.5.5 — Novidades](Novidades-v0.5.5)** · **[What's New in v0.5.5 (English)](Whats-New-v0.5.5)**
  — versão de segurança sobre a v0.5.4, só com as correções: `bash` e `run_tests`
  só com isolamento verificado por efeito, sem fallback para o host (#2140);
  servidores MCP classificados pelo operador e autorização transitiva entre
  agentes (#2141); níveis de acesso no MCP com consulta por padrão (#2139);
  `garra_agent` não trava em resposta longa nem perde tool calls no streaming
  (#2138). **Pede migração** — veja a página.
- **[v0.5.4 — Novidades](Novidades-v0.5.4)** · **[What's New in v0.5.4 (English)](Whats-New-v0.5.4)**
  — manutenção sobre a v0.5.3: **wasmtime 51.0.1** encerra 13 advisories
  (#2068) e o site sai do `websocket-driver` 0.8.1 para 0.8.3 (#82/#83/#84);
  as exceções de `unmaintained` ganham prazo novo (#1938, #1667); o guard de
  injeção indireta vê sósia cirílico maiúsculo e precomposto e 77 letras
  latinas sem decomposição (#2052, #1909); o Voice Chat web deixa de cortar a
  resposta falada por eco do alto-falante (#2065) e o app Android ganha o
  modo de conversa por voz (#2066); `rmcp` 3.12.0 (#1938).
- **[v0.5.3 — Novidades](Novidades-v0.5.3)** · **[What's New in v0.5.3 (English)](Whats-New-v0.5.3)**
  — corrige o aviso **GHSA-g6c8-mx6x-5g92**: no IRC, um nick igual ao id de
  alguém de outro canal não passa mais pela allowlist, que agora só aceita
  `irc:<nick>` (#2015); uma conversa privada do IRC por pessoa (#2011);
  resposta do modelo não vira comando IRC (#2007); console do admin em 503
  com chave insegura ou errada (#1992, #2013) e `admin.db` ilegível recusa o
  boot (#2000); tarefa agendada responde no Discord, Slack, Matrix e WhatsApp
  vinculado (#2002). **Quem foi pareado pelo IRC precisa de um `/pair` novo.**
- **[v0.5.2 — Novidades](Novidades-v0.5.2)** · **[What's New in v0.5.2 (English)](Whats-New-v0.5.2)**
  — **Voice Chat contínuo** no Web Console (`#/voice`, #1754); o **Desktop
  configura quem responde** sem terminal e não grava na configuração de
  outra instalação sem perguntar (#1700, #1824); **WhatsApp vinculado** com
  a conversa "Você", mensagem do restart respondida e nenhum descarte mudo
  (#1813–#1815, #1822); `garra chat --mode` e nível de aprovação
  `agent.approval` (#1858); diagnóstico com SHA-256, commit e tag do build
  (#1914); gate de comandos mais firme e sem falso positivo de literal
  citado (#1791, #1861); fronteira de autorização dos turnos fail-closed e
  `garra tasks` (#1985); HSTS, `rmcp` 3.9.0, wasmtime 50.0.3 e SQLite 3.54.
- **[v0.5.1 — Novidades](Novidades-v0.5.1)** · **[What's New in v0.5.1 (English)](Whats-New-v0.5.1)**
  — o **GarraIA usa o seu plano do ChatGPT**, sem API key, pelo Sign in with
  ChatGPT oficial da OpenAI (#1796): cartão **Continuar com ChatGPT** na
  página Providers e `garra chatgpt`, GPT-6.1 Sol com raciocínio High,
  níveis e velocidades conforme a conta e fallback automático quando o
  limite do plano acaba; voz sem áudio trocado entre usuários (#1754), gate
  que reconhece o executável do Windows (#1791), dependências (#1795) e APK
  Android com a chave de assinatura definitiva.
- **[v0.5.0 — Novidades](Novidades-v0.5.0)** · **[What's New in v0.5.0 (English)](Whats-New-v0.5.0)**
  — o **turno de chat volta ao controle do usuário**: o corte de 120 s sai do
  caminho por padrão (#1751) e a janela de timeout passa a ser herdada por
  toda a CLI (#1778); `/model` aceita **presets e variantes do OpenRouter**
  (`@preset/<slug>`, `:floor`, `:nitro`, `:online`, `:exacto`, #1752/#1764);
  resposta 200 vazia entra no circuito de retry/fallback (#1776); MSRV sobe
  para 1.97 com wasmtime 50 sem o zstd vulnerável (#1714/#1719); a API diz
  quem respondeu (#1733) e o `/api/health` deixa de mostrar verde com chave
  recusada (#1743); Windows de primeira classe (MCP `filesystem`, `file_jail`,
  rollback, voz — #1697); 3xx vira diagnóstico próprio (#1779), `code_review`
  ganha teto próprio (#1780) e o gate fecha o fail-open do PowerShell (#1781).
- **[v0.4.10 — Novidades](Novidades-v0.4.10)** · **[What's New in v0.4.10 (English)](Whats-New-v0.4.10)**
  — o **Garra Desktop** ganha **Assistente de Primeiro Uso** (wizard em pt-BR,
  QR e pareamento sem terminal) e instaladores com **runtime Node privado**
  verificado por GPG + SHA-256, com smoke de instalador nas três plataformas no
  CI; o produto passa a se explicar — catálogo de funcionalidades embutido
  (`garra_capabilities`), diagnóstico nativo (`garra_diagnostics`) e site de
  documentação Docusaurus no GitHub Pages (#1639); o dogfood D1/D3a/D9 vira
  job de CI; no lote de segurança, revoke dos privilégios vazados pela migration 007,
  wasmtime 49.0.4 e `jsonwebtoken` migrando para `aws_lc_rs` (vinte crates a
  menos no lockfile).
- **[v0.4.9 — Novidades](Novidades-v0.4.9)** · **[What's New in v0.4.9 (English)](Whats-New-v0.4.9)**
  — release grande: os **direitos dos titulares de dados** (exportação completa,
  correção de e-mail com fluxo seguro, apagamento com carência e worker
  dedicado) passam a funcionar no gateway; o **MCP HTTP** ganha delegação de
  tarefas (`garra_ask`, `garra_agent` e orquestradores com identidade própria,
  desligados por padrão); uma varredura de advisories de dependências (#1630) e
  o updater do desktop com DMG e `latest.json`.
- **[v0.4.8 — Novidades](Novidades-v0.4.8)** · **[What's New in v0.4.8 (English)](Whats-New-v0.4.8)**
  — segurança no topo: o `bash` no host ganha a **fronteira de allowlist**
  (`HostComAllowlist`, #1272) e o `wasmtime` sobe para 49.0.2 fechando **onze
  advisories**; o Web Console fecha o que a v0.4.7 adiou — a página global
  **Agents & Permissions** (#1433) e o import/export da política (#1435) — e os
  seis canais que o README já anunciava voltam a contar (#1567, badge 11).
- **[v0.4.7 — Novidades](Novidades-v0.4.7)** · **[What's New in v0.4.7 (English)](Whats-New-v0.4.7)**
  — release de correção: o **lote paralelo de ferramentas** deixa de furar o
  orçamento e de derrubar o turno depois de tudo já ter rodado (#1523) — o bug
  que a v0.4.6 levou para produção; junto saem os **presets nomeados de
  permissão** do WhatsApp (#1434) e as famílias `utoipa` 6 e `opentelemetry`
  0.33 atualizadas em bloco.
- **[v0.4.6 — Novidades](Novidades-v0.4.6)** · **[What's New in v0.4.6 (English)](Whats-New-v0.4.6)**
  — **Access Policy v2** (ADR 0025): quem fala com o Garra pelo WhatsApp e até
  onde cada um vai, num motor único da CLI, da API admin e da nova página
  *WhatsApp Access* do console; **registro de capacidades** como fonte única do
  `garra_status`, do `/api/diagnostics` e do próprio modelo, com estado, motivo
  e remediação; MCP `filesystem` confinado ao jail da sessão; circuit breaker
  para ferramenta que falha em série; gateway como servidor MCP em `POST /mcp`;
  e o gate de dogfood D1–D10 obrigatório antes de todo tag.
- **[v0.4.5 — Novidades](Novidades-v0.4.5)** · **[What's New in v0.4.5 (English)](Whats-New-v0.4.5)**
  — `bash` só dentro de sandbox onde não há humano no laço, o "sim" a um
  pedido de confirmação aprovando em todo canal, `garraia whatsapp allow` e a
  ponte que se atualiza no boot, e um boot que recusa bind exposto sem
  credencial.
- **[v0.4.4 — Novidades](Novidades-v0.4.4)** · **[What's New in v0.4.4 (English)](Whats-New-v0.4.4)**
  — WhatsApp pessoal funcionando numa instalação nova, perfis de execução
  `standard` e `isolated-pod` (poder total dentro do pod, nada implícito
  fora), MCP `filesystem` sem `$HOME` e `tool_program` com gate por passo.
- **[v0.4.3 — Novidades](Novidades-v0.4.3)** · **[What's New in v0.4.3 (English)](Whats-New-v0.4.3)**
  — WhatsApp pessoal por dispositivo vinculado (`garra whatsapp` + QR),
  sandbox por tool `agent.sandbox`, cinco fail-opens do MCP fechados e um
  LLM padrão só.
- **[v0.4.2 — Novidades](Novidades-v0.4.2)** · **[What's New in v0.4.2 (English)](Whats-New-v0.4.2)**
  — o Garra saiu da tela: MQTT, Home Assistant, serial/USB e GPIO sob um
  modelo de risco R0-R5, streaming no app, e o canal do `/proc` fechado.
- **[v0.3.9 — Novidades](Novidades-v0.3.9)** · **[What's New in v0.3.9 (English)](Whats-New-v0.3.9)**
  — 48 issues e PRs: terminal que mostra o que o agente faz, memoria
  inspecionavel, e os modos de execucao passando a valer no executor.

## Changelogs

- [Semana 21 (18/05 – 24/05)](Changelog-Semana-21)
- [Semana 20 (11/05 – 17/05)](Changelog-Semana-20)
- [Semana 19 (04/05 – 10/05)](Changelog-Semana-19)

Histórico completo de versões: [CHANGELOG.md](https://github.com/michelbr84/GarraRUST/blob/main/CHANGELOG.md) · [todas as releases](https://github.com/michelbr84/GarraRUST/releases).
