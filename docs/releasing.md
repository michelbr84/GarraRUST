# Runbook de Release

Como cortar uma release `vX.Y.Z` do GarraIA. Tudo depois do tag é automático.

## 0. Origem de uma release (trava permanente)

Uma release so sai de commit que passou pelos gates. Tres pecas garantem isso,
e nenhuma depende de alguem lembrar:

- **Branches de release protegidas.** `main` (ruleset "Protect main") e as
  linhas de manutencao `maint/**` (ruleset "Protect maintenance branches", com
  as mesmas regras da `main` e os tres `Analyze (...)` do CodeQL) exigem PR,
  bloqueiam force push e exclusao, exigem os checks obrigatorios e nao tem
  bypass. `ci.yml`, `security-gate-bola.yml` e `codeql.yml` disparam para as
  duas.
- **Tags `v*` protegidas.** O ruleset "Protect release tags" so deixa
  administrador do repositorio criar, mover ou apagar uma tag `v*`. Por isso o
  caminho alternativo por `workflow_dispatch` do §2 (tag criada pelo
  `GITHUB_TOKEN`) nao funciona mais: a tag e sempre empurrada por um admin.
- **`verify-release-commit`.** Primeiro job do `release.yml`; todos os outros
  dependem dele. Ele aprova so se o commit da tag esta contido em `main` ou
  `maint/*`, se as regras efetivas dessa branch (lidas da API) exigem PR,
  bloqueiam force push e exclusao e listam checks obrigatorios, e se cada um
  desses checks passou **no proprio commit** (o run do push na branch). So vale o
  check run do app que a regra fixa (`integration_id`; sem fixacao, o GitHub
  Actions): commit status e check run de outro app sao ignorados, porque qualquer
  identidade com escrita pode cria-los com o nome de um check obrigatorio. Espera
  ate 90 minutos pelos checks em andamento; um check reprovado reprova na hora.
  `scripts/release/verify_commit.py`, testes em `scripts/release/tests/`.

- **Evidencias exigidas pela trava** (qualquer uma ausente reprova): run
  disparado por **push de tag `v*`** (o `workflow_dispatch` e recusado); a tag
  aponta exatamente para o commit do run; o commit e o **merge de um PR
  mesclado** em `main` ou `maint/*`; o PR tem as **aprovacoes** que as regras
  da branch exigem, de alguem que nao e o autor; os checks obrigatorios
  passaram no proprio commit. O `deploy.yml` (imagem Docker) passa pela mesma
  trava.
- **Aprovacao antes de publicar.** O job `release` (GitHub Release) e o job
  `docker` do `deploy.yml` rodam no environment **`release`**: revisor
  obrigatorio (o dono) e so tags `v*` podem implantar nele. Os builds rodam
  antes e ficam como artifacts do run; nada e publicado antes da aprovacao no
  GitHub (Actions → o run → *Review deployments*). O job `release` confere que
  o checkout e a tag sao o commit que a trava aprovou e verifica cada asset
  contra o seu `.sha256` antes de subir.
- **GitHub Actions nao aprova PR** neste repositorio
  (`can_approve_pull_request_reviews: false`).

### Chaves de assinatura e credenciais de publicacao

Quem tem a chave do updater assina uma atualizacao que todo app desktop
instalado aceita; quem tem a keystore Android assina um APK que atualiza o app
instalado. Por isso elas so existem para o job de release que passou pela
trava e pela aprovacao do dono, nunca para PR, branch ou CI de desenvolvimento.

| Credencial | Onde fica | Quem recebe |
|---|---|---|
| `TAURI_SIGNING_PRIVATE_KEY` (updater do desktop, chave `7D6D5962482883E7`; sem senha, nao ha `..._PASSWORD`) | secret do environment `release` | so o step de build de `build-windows-installer`, `build-linux-desktop` e `build-macos-desktop` do `release.yml` |
| `ANDROID_KEYSTORE_BASE64`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS`, `ANDROID_KEY_PASSWORD` | secrets do environment `release` | so o step que grava a keystore em `build-android-apk` do `release.yml` |
| `GITHUB_TOKEN` com escrita (`contents`, `packages`, `attestations`, `id-token`) | gerado por execucao | so os jobs `release` (GitHub Release) e `docker` (GHCR), ambos no environment `release` |

Nao ha certificado Authenticode (Windows), conta de notarizacao Apple nem token
de registry (crates.io, npm, Docker Hub): a imagem vai para o GHCR com o
`GITHUB_TOKEN`.

- **Environment `release`.** So tags `v*` implantam nele, com o dono como
  revisor obrigatorio e sem bypass de administrador. Um job de branch ou de PR
  que declare o environment e recusado pelo GitHub antes de receber qualquer
  secret; um job de tag espera a aprovacao. Uma tag sozinha nao publica: a
  trava (`verify-release-commit`) roda antes e a aprovacao vem depois dela.
- **Duas aprovacoes por release.** Os quatro builds que assinam ficam
  pendentes juntos assim que a trava passa (*Review deployments* aprova os
  quatro de uma vez); o job `release` pede a segunda aprovacao com os
  artefatos ja prontos, checksums e assinaturas conferidos.
- **CI de desenvolvimento sem chave.** O `desktop.yml` assina os artefatos de
  updater dos PRs com uma chave descartavel gerada no runner
  (`scripts/ci/ephemeral-updater-key.sh`); o `mobile.yml` usa a keystore de
  debug. Nenhum dos dois referencia secret de assinatura.
- **O que roda ao lado da chave.** Nos jobs que assinam: actions fixadas por
  SHA (o comentario diz a versao), nenhum cache restaurado, `tauri-cli`
  `=2.13.0` com `--locked`, e o secret so no `env` do step que assina, nao no
  do job. O codigo e o do commit que a trava aprovou.
- **Checagens.** `scripts/release/check_signing_secrets.py` (job *Changelog
  fragments* do CI) recusa workflow que leve um secret de assinatura a job sem
  o environment, sem a trava, com action nao fixada, com cache, com o secret no
  `env` do job ou interpolado no `run:`, e recusa `pull_request_target`,
  `workflow_run`, `secrets: inherit` e `toJSON(secrets)`. No job `release`,
  `scripts/release/verify_updater_sig.py` confere cada `.sig` contra a pubkey
  do `tauri.conf.json` (Ed25519 do RFC 8032) antes do `latest.json`: o bundler
  so avisa quando a chave nao e o par da pubkey, e uma chave recadastrada
  errada publicaria atualizacoes que nenhum app aceita. No `build-android-apk`,
  o APK so sai assinado pelo certificado SHA-256
  `4fdb7d4b7dbef2323d866bb925861ad0d476bae34536ee082fb103fca02fa56a` (CN=GarraIA,
  o da v0.5.4); sem a keystore no environment o job falha em vez de publicar um
  APK com a keystore de debug, que nao atualiza o app instalado.
- **Limite atual.** Os agentes ainda usam a credencial de administrador do
  dono: com ela daria para aprovar a implantacao pela API ou mudar o
  environment. Ate a separacao de identidade (abaixo), isso e regra de
  conduta, nao controle; o ganho imediato e que nenhum PR, branch ou workflow
  de desenvolvimento recebe a chave.
- **Rotacao** (nao feita; so com evidencia de comprometimento ou decisao do
  dono). Updater: publicar antes uma versao assinada pela chave atual que ja
  traga a pubkey nova no `tauri.conf.json`, e so depois trocar o secret; sem
  esse passo os apps instalados param de atualizar. Android: rotacao com
  linhagem do APK Signature Scheme v3 (`apksigner rotate`) ou reinstalacao.

### Agentes e credenciais

Objetivo: agentes trabalham sozinhos no GitHub, mas sem autoridade para
desligar as proprias barreiras nem publicar release nao autorizada.

| Pode | Nao pode |
|---|---|
| ler o repositorio; criar e atualizar branches de desenvolvimento; abrir e atualizar issues e PRs; ler resultados de CI; reexecutar jobs; responder a revisoes | alterar rulesets, protecoes, environments, secrets, colaboradores ou configuracoes; aprovar o proprio trabalho; aprovar implantacao do environment `release`; criar, mover ou apagar tags `v*`; disparar `release.yml`/`deploy.yml` |

Modelo de identidades:

- **Uma identidade por agente, sem papel de administrador.** Preferencia: uma
  GitHub App instalada so nos repositorios autorizados, com permissoes
  *Contents: read & write*, *Pull requests: read & write*, *Issues: read &
  write*, *Checks: read*, *Actions: read* (ou *write* so para reexecutar jobs),
  *Metadata: read*, e **sem** *Administration*, *Environments*, *Secrets*,
  *Workflows* nem *Members*. Tokens de instalacao duram uma hora. Alternativa:
  token *fine-grained* por agente, com as mesmas permissoes e validade curta.
  Sem a permissao *Workflows*, o agente nao consegue nem empurrar mudanca em
  `.github/workflows/`: quem muda o mecanismo de release e o dono.
- **A credencial de administrador nao fica ao alcance dos agentes.** Uma
  credencial restrita nao adianta se o agente consegue ler a do dono. Ela nao
  pode estar no `gh` nem no *credential helper* do Git do usuario em que os
  agentes rodam, nem em variavel de ambiente, arquivo de configuracao,
  servidor MCP ou perfil de navegador acessivel a eles. Na pratica: os agentes
  rodam num usuario do sistema (ou container) proprio, e a sessao de
  administrador do dono fica no usuario dele.
- **Quando a identidade dos agentes estiver separada**, o ruleset da `main` e
  o de `maint/**` passam a exigir uma aprovacao de alguem que nao e o autor
  do ultimo push, com revisao de *code owner* nos caminhos do mecanismo de
  release (`.github/workflows/`, `scripts/release/`, `SECURITY.md`), e o
  environment `release` liga *prevent self-review*. Antes disso essas opcoes
  travariam o fluxo: o autor e o aprovador seriam a mesma conta.

**Release de manutencao** (ex.: `v0.5.5` a partir da `v0.5.4`): crie
`maint/vX.Y` a partir da tag estavel, abra o PR do backport e do bump contra
ela, e corte a tag no commit do merge, como na `main`. Depois, leve para a
`main` a secao do `CHANGELOG.md` e as paginas da wiki, e apague os fragmentos
de `changelog.d/` que a release de manutencao ja consumiu.

## 1. Preparar (via PR — o `main` é protegido)

1. Bump da versão do workspace em `Cargo.toml` (`[workspace.package] version`).
   **Junto com o bump:** `catalog_version` em
   `crates/garraia-gateway/assets/catalogo-funcionalidades.json` recebe a mesma
   versão — o teste `versao_do_catalogo_casa_com_a_versao_do_workspace` (#1670)
   falha se as duas divergirem. Antes de subir o número, confira se o catálogo
   descreve o que a versão entrega (itens novos, pré-requisitos e limitações que
   mudaram): é dele que o Garra tira a resposta sobre as próprias
   funcionalidades.
2. Rodar `cargo check` para o `Cargo.lock` acompanhar (nunca editar o lock à mão).
3. Juntar os fragmentos de changelog acumulados desde a última versão:

   ```bash
   python3 scripts/changelog/assemble.py            # confere o que vai entrar
   python3 scripts/changelog/assemble.py --write    # insere no [Unreleased] e apaga os fragmentos
   ```

   Os PRs não editam mais o `CHANGELOG.md` direto — cada um deixa um arquivo em
   `changelog.d/<seção>/` (ver `changelog.d/README.md`), justamente para dois PRs
   paralelos não colidirem na mesma seção. Este passo é onde os fragmentos viram
   changelog de verdade. Revise o texto agregado antes de seguir: o script junta,
   não escreve por você.
4. `CHANGELOG.md`: mover o conteúdo de `## [Unreleased]` para uma nova seção
   `## [X.Y.Z] - AAAA-MM-DD` (data narrativa em horário da Flórida,
   ver CLAUDE.md §Convenção de datas). `[Unreleased]` volta vazio.
5. Abrir PR, aguardar CI verde e mergear. A ruleset "Protect main" exige **8
   checks obrigatorios** (confira na API: `GET /repos/michelbr84/GarraRUST/rulesets`
   → o ruleset ativo): **Format Check**, **Clippy Linting**, **Test (ubuntu-latest)**,
   **Test (windows-latest)**, **Security Gate (BOLA & Tenant Isolation)**,
   **Auth Integration (test-support)**, **Gateway Integration (Postgres)** e
   **Unit tests (windows-latest)** (obrigatorio desde 2026-11-03, depois de 5
   rodadas verdes na `main` do job que a #1762 ampliou com os testes do binario
   `garra` e o clippy da CLI e do gateway no Windows).
   Preserve os oito — o RC nao afrouxa gate obrigatorio.

## 1.5 Gate de dogfood — obrigatório antes do tag (#1439)

O CI prova que o código compila e que os testes passam; **não** prova que uma
instalação limpa funciona para uma pessoa. A v0.4.4 e a v0.4.5 saíram verdes
e quebraram no caminho real (WhatsApp numa instalação nova, `NoRoots`,
status que mentia). Por isso, antes de empurrar o tag, alguém com máquina e
telefone executa a matriz abaixo **contra o candidato** e registra data, sistema
e quem executou. Linha sem data = release não sai.

**Onde o candidato existe — e onde ele NÃO existe.** Até a v0.5.x o
`release.yml` **não tinha modo de teste**: o `workflow_dispatch` aceitava só
`version`, e o job `release` usava `softprops/action-gh-release` com
`draft: false` — ele **criava o tag no commit do run e publicava a Release de
verdade**. Dispará-lo esperando artefato de teste publicava a release sem
querer. (Esta seção afirmava o contrário até 2026-09-28.)

Desde a ligação do portão do Setup (#2096) e a correção do staging (#2413), o
dispatch tem o input booleano **`publish`**, desmarcado por padrão: sem ele o
run é **staging** — `scripts/release/verify_commit.py` aceita o evento e aprova
o commit da branch pedida (existe no remoto e é o HEAD dela; numa branch de
release `main`/`maint/*`, exige os checks obrigatórios dela no próprio commit),
os jobs de build sobem seus artifacts no run, e nada cria tag, Release ou
move o canal estável. Dispatch **com** `publish` marcado é recusado pelo
portão: publicar exige push de tag `v*`. O staging só existe no `release.yml`,
que passa `--publish` ao portão; o dispatch do `deploy.yml` não passa e continua
recusado, porque o job seguinte dele publica a imagem.

O que o staging **não** monta: o job `release`, que prepara `release/`,
`SHA256SUMS`, `latest.json`, o manifesto do Setup e roda `setup_gate.py`, usa o
environment `release`, cuja política de branches só aceita tags `v*` — por isso
ele fica no caminho de publicação. Num staging os pacotes ficam nos artifacts
dos jobs de build do próprio run; o `latest.json`/manifesto só existem quando
há publicação (ou no `desktop.yml`, que não publica nada). Os jobs que assinam
(`build-android-apk`, `build-windows-installer`, `build-linux-desktop`,
`build-macos-desktop`, `build-macos-intel-desktop`) também são pulados: um
staging constrói código de qualquer branch e não recebe as chaves. Ele sai sem
esses pacotes; para os do desktop, use o `desktop.yml`.

O escopo que o portão exige não fica só no código: ele lê a matriz versionada
`release-setup/matriz-v0.6.0.json` (plataformas, formatos gráficos, entradas do
updater e evidências obrigatórias). Matriz ausente, ilegível ou de outro
contrato reprova a release com `MATRIZ_AUSENTE`/`MATRIZ_INVALIDA`; encolher a
lista é reduzir a promessa e exige decisão registrada do dono. O manifesto de
evidências (`release-setup/setup-<versão>.json`) é produzido por
`scripts/release/setup_manifest.py`, que **mede** o `sha256` de cada pacote no
diretório da release, copia assinatura só do que outro passo marcou como
`verificada: true`, tira as entradas do updater do `latest.json` real e recusa
evidência de outro commit, hash que não existe mais, arquivo de formato
desconhecido ou promessa (`idiomas`/`modalidades`/`canais`) omitida. Manifesto
sem essas entradas não é aceito: o portão continua reprovando o que o gerador
não conseguiu provar.

Fora dele, cada grupo de linhas tem uma origem de candidato diferente, e três
delas **não precisam de tag nenhum**:

| Linhas | Candidato, sem publicar nada |
|---|---|
| D1, D3a, D9-linux | `scripts/dogfood/linux-clean-install.sh --source local` no checkout do candidato — empacota com o mesmo `packaging/nfpm.yaml` da release e instala num `ubuntu:24.04` cru |
| **D5, D6** | **`gh workflow run desktop.yml --ref <sha>`** — o `desktop.yml` tem `workflow_dispatch`, `permissions: contents: read` e **nenhum passo de publicação**: ele constrói MSI + NSIS no `windows-latest` e `.deb` + AppImage no `ubuntu-22.04` e sobe os bundles como *artifacts* (`garraia-desktop-windows-pr`, `garraia-desktop-linux-pr`). Baixar o artifact do run e instalar à mão é o candidato de desktop |
| D2 | precisa de *asset publicado*, mas **aceita um tag pinado**: `install.ps1 -Version <tag>` / `$env:GARRAIA_VERSION` (e `install.sh --version <tag>`) baixam a tag pedida em vez da `latest`. Um prerelease `vX.Y.Z-rcN` serve |
| **D4** | **não tem candidato pré-tag, por desenho do código.** `crates/garraia-cli/src/update.rs:9` fixa `RELEASES_API` em `.../releases/latest` — sem flag, sem env var, sem override. Testar `garra update` da versão anterior para a nova exige que a nova **seja** a `latest`, isto é, exige a publicação |

Daí duas consequências que valem como regra, não como opinião:

- **D4 e D8 são pós-publicação por desenho**, não pré-requisitos do tag. No D8 as
  URLs do `garraia.org` resolvem a release `latest`; no D4 é o próprio
  `update.rs` que só conhece a `latest`. Exigir os dois antes do tag é uma
  dependência circular — eles são verificação do §4.8, e uma falha ali vira a
  versão seguinte.
- **D1b, D3b, D7b, D10** e o trecho WhatsApp do D1 continuam manuais por desenho:
  precisam de dois telefones reais e de leitura humana da resposta do modelo.
  Nenhum caminho de build os automatiza.

Para o que sobra, os caminhos reais, e a escolha é do dono:

1. **Prerelease `vX.Y.Z-rcN`** por push de tag — produz assets reais e e marcado
   prerelease automaticamente (`release.yml` usa `prerelease: true` e, desde o
   preparo do RC, `make_latest: false` explicito), entao nao vira `latest` nem
   e servido por `/releases/latest`, e nem o `install.sh` nem o `garra update`
   o alcancam. Habilita D2 (via `-Version vX.Y.Z-rcN`). Ponto de atencao sobre
   o MSI: o `ProductVersion` do WiX e numerico de tres partes e **nao expressa
   prerelease semver**, mas quem o alimenta e a **versao do Cargo** (o
   `crates/garraia-desktop/src-tauri/tauri.conf.json` nao declara `version`,
   entao o bundler Tauri le `version.workspace` do `Cargo.toml`), **nao a tag
   git**. Com o bump de RC mantido **puro** (`0.4.10` no `Cargo.toml`, sem
   `-rcN` — ver a secao "Pre-lancamento (RC)"), o job do MSI e os demais
   bundlers desktop passam no tag `-rc`, e o step fail-closed do `latest.json`
   (que recusa sem ao menos um `.sig` de updater) tambem. Fosse a versao do
   Cargo `0.4.10-rc1`, o WiX quebraria.
2. **Aceite de risco registrado**, como na v0.4.6 (PR #1522): tagear com a
   cobertura que existe e rodar as linhas manuais depois, com o compromisso
   escrito de que uma falha vira a versão seguinte. A decisão vai no corpo da PR
   de release e no corpo da Release.

| # | Cenário | Onde | O que prova | Automatizado? |
|---|---|---|---|---|
| D1 | Instalação limpa da CLI (`curl \| sh`), `garraia init` com um provedor, `garraia whatsapp link`, um número autorizado, "oi" → resposta real | Ubuntu 22.04 limpo, com Node 20+ | o caminho que o usuário faz | parcial — **Linux automatizado até "resposta real"** por `scripts/dogfood/linux-clean-install.sh` (`.deb` num `ubuntu:24.04` cru, provedor Ollama local, sessão REST, `restart`, `stop`); o `whatsapp link` e o número autorizado continuam manuais |
| D2 | Mesmo cenário via `irm \| iex` | Windows 10/11 | paridade dos instaladores (regra 16) | não |
| D3 | `garraia restart` → nova mensagem responde **sem** QR; `allow` sobrevive | Ubuntu + Windows | persistência da sessão e da política | fixture `serve-echo` + manual |
| D4 | `garraia update` da release anterior para o candidato; `garraia rollback` | Ubuntu | o contrato dos assets crus (regra 15) e o `.old` | não — e **pós-publicação por desenho**: `update.rs:9` só conhece `releases/latest` |
| D5 | Desktop: MSI instala, papagaio e Chat Bar aparecem, `garraia status` no terminal mostra o sidecar, sair encerra o sidecar | Windows 11 | o bundle e o sidecar | manual, mas o **bundle sai sem tag** pelo `desktop.yml` (dispatch → artifact `garraia-desktop-windows-pr`) |
| D6 | Desktop: `.deb` idem | Ubuntu 22.04 (X11) | idem | manual, mas o **bundle sai sem tag** pelo `desktop.yml` (artifact `garraia-desktop-linux-pr`) |
| D7 | Duas identidades autorizadas pedem `list_dir`; nenhuma vê os arquivos da outra | Ubuntu | isolamento do workspace por sessão (#1449) | teste de integração + manual |
| D8 | `install-endpoints.yml` verde depois de publicar | — | `garraia.org` serve os instaladores (regra 17) | sim (workflow) |
| D9 | `GET /api/diagnostics` numa instalação limpa sem nenhum aviso espúrio; `garraia doctor` exit 0 | Ubuntu + Windows | honestidade do status (#1437, #1387) | parcial — **Linux automatizado** pelo mesmo script (`doctor --json` exit 0, `doctor whatsapp --json` exit 69 com a linha `whatsapp.linked`, `/api/health` `healthy`); Windows manual |
| D10 | Perguntas diretas de capacidade ao agente ("Você tem MCP?", "Pode escrever arquivos?", "Por que não lê esta pasta?") numa sessão `standard` e numa `isolated-pod` | Ubuntu + Windows | a resposta do modelo bate com o registro de capacidades — nada de "não tenho MCP" com MCP escondido nem "não tenho filesystem" com workspace só esperando seleção (#1428, #1387) | não — os fundamentos (nota do prompt e registro de capacidades) são cobertos em CI por `nota_garra_status.rs` e pelos testes do registro; a resposta do modelo continua manual |

**D1/D9 Linux — como rodar a automação (#1426).** Numa máquina com
Docker e Ollama (`ollama pull qwen3.5:0.8b`), a partir do checkout do
candidato:

```bash
scripts/dogfood/linux-clean-install.sh --source local        # empacota este checkout com o nfpm da release
scripts/dogfood/linux-clean-install.sh --run-id <run-id>     # ou o .deb de um run já verde do release.yml (testa a release ANTERIOR)
```

O script sobe um `ubuntu:24.04` sem nada de desenvolvimento, instala o
`.deb` com `apt-get install`, roda os doctors, aponta o provedor para o
Ollama do host (sem chave paga), sobe o gateway na **3899** (nunca na 3888
do host), exige uma resposta real do modelo por REST, reinicia e prova que
a sessão e a config sobreviveram, e encerra com `garraia stop`. A evidência
inteira (logs, JSONs, resposta do modelo, `.deb` testado) fica em
`dogfood/linux/<data-hora>/` (gitignored) com um `resumo.txt` PASSOU/FALHOU
por passo — é esse resumo que vai na tabela da PR de release. Sem
`--source`/`--run-id`, o default baixa o pacote do **último run verde do
`release.yml`**, o que testa a release anterior e não o candidato: serve
para reproduzir um bug de campo, não para o gate.

Regras do gate:

- **Contra o candidato, não contra `main`**: o que se testa é o que vai ser
  publicado.
- **Segredos fora da evidência**: transcrições redigidas, telefones só pelos
  quatro últimos dígitos, nenhuma chave em screenshot.
- **Falhou, não sai**: uma linha vermelha vira issue com o log e a release
  espera a correção — nunca "sai e conserta na próxima".
- A tabela preenchida vai no corpo da PR de release (bump + CHANGELOG), para
  ficar ao lado do que ela libera.

A automação do que dá para automatizar (D1 com ponte falsa, D3, D7, D9) é a
issue #1426; a parte Linux de D1/D9 já roda pelo script acima, o resto (D2,
D4, D5, D6 e o trecho WhatsApp de D1) segue manual e está aqui de propósito
— um gate que só existe numa issue não gateia nada. O desenho completo, com
o que o CI cobre e o que só pessoa cobre, está em
[`plans/0364-release-v0.4.6-preflight.md`](../plans/0364-release-v0.4.6-preflight.md) §6.

## 1.6 Pre-lancamento (RC)

Quando o dono autoriza publicar um candidato (`vX.Y.Z-rcN`) **como
pre-release**, antes da estavel. O objetivo e provar o pacote no mundo real
sem mover o canal estavel: a automacao marca o RC como prerelease, **nao** o
torna `latest` e **nao** o distribui pelo canal de atualizacao estavel.

Runbook (exemplo `v0.4.10-rc1`):

1. **Branch `release/v0.4.10`.** O `check_presence.py` isenta exatamente
   `^release/v\d+\.\d+\.\d+$` deste repo (`scripts/changelog/check_presence.py:56`),
   entao a PR de bump+nota nao precisa de fragmento proprio. Qualquer outro
   nome de branch continua cobrado.
2. **Bump PURO: `0.4.10`** em `Cargo.toml` (`[workspace.package] version`),
   **sem** `-rcN`. O `-rcN` vive **so na tag git**. Motivo: o `ProductVersion`
   do WiX e o campo `version` do `latest.json` vem da versao do Cargo (o
   `tauri.conf.json` nao declara `version`); uma versao de Cargo com `-rc`
   quebraria o job do MSI e poderia derrubar o step fail-closed do
   `latest.json` (§1.5, item 1). `cargo check` para o `Cargo.lock` acompanhar,
   e o `catalog_version` do catalogo de funcionalidades sobe para o mesmo
   `0.4.10` (§1 passo 1).
3. **NAO rode `assemble.py --write`.** Juntar os fragmentos no `[Unreleased]`
   e apaga-los e **passo da estavel** (§1 passo 3). No RC os fragmentos
   **ficam** em `changelog.d/` — eles entram de uma vez quando a estavel sair.
4. **CHANGELOG (opcional):** se quiser uma nota no corpo da Release, adicione
   uma secao curta `## [0.4.10-rc1] - AAAA-MM-DD` (data narrativa, horario da
   Florida) com um paragrafo de abertura — o `scripts/release/notes.py` extrai
   so a prosa antes da primeira subsecao `###`. Nao mova os fragmentos para
   dentro dela.
5. **Merge da PR com os 8 checks verdes** (§1 passo 5).
6. **Dogfood no CI (§1.5):** Actions → **Dogfood Linux (clean install)** → Run
   workflow, `ref = release/v0.4.10` (antes do tag) ou `ref = v0.4.10-rc1`
   (depois). Roda `scripts/dogfood/linux-clean-install.sh --source local` num
   `ubuntu-latest`, falha se o `resumo.txt` disser FALHOU e sobe
   `dogfood/linux/**` como artifact. (O `workflow_dispatch` so aparece depois
   que `dogfood-linux.yml` esta na default branch.)
7. **Tag por push** (nunca `workflow_dispatch` sem `publish` — sem o flag ele
   só faz staging; com o flag, publica de verdade. §1.5):

   ```bash
   git fetch origin main
   git tag v0.4.10-rc1 <sha-do-merge>
   git push origin v0.4.10-rc1
   ```

8. **Conferencias pos-run** (a automacao, nao o humano, garante o canal):
   - `GET /repos/michelbr84/GarraRUST/releases/tags/v0.4.10-rc1` → `.prerelease == true`.
   - `/releases/latest` **continua apontando para a estavel anterior**
     (ex.: `v0.4.9`) — o `make_latest: false` do `release.yml` garante isso.
   - O `latest.json` servido por `releases/latest/download/latest.json`
     permanece o da estavel: **inalterado**. O `latest.json` do RC existe so
     como asset do proprio prerelease, nao e servido pela `latest`, entao o
     updater Tauri dos apps instalados nao o enxerga.
   - `garra update` (que so conhece `/releases/latest`,
     `crates/garraia-cli/src/update.rs:9`) **nao** oferece o RC.
   - Docker (`deploy.yml`): a imagem sai so com `0.4.10-rc1` + sha — **sem**
     `latest` e **sem** `0.4` (o `docker/metadata-action` nao deriva
     `{{major}}.{{minor}}` de prerelease, e `latest` so entra em default
     branch ou dispatch com `latest=true`).

9. **Precisou de `-rc2`?** Corte uma tag **nova** (`v0.4.10-rc2`) — **nunca
   reutilize** `v0.4.10-rc1` (clientes podem ter cacheado assets; ver Rollback).
   A versao do Cargo segue `0.4.10`.

Quando a estavel `v0.4.10` for cortada, ai sim roda-se o `assemble.py --write`
(os fragmentos acumulados viram changelog), remove-se a secao `[rcN]` de
rascunho se existir, e segue-se o §1 normal.

## 2. Tag

```bash
git fetch origin main
git tag vX.Y.Z <sha-do-merge>   # ou no HEAD de origin/main
git push origin vX.Y.Z
```

**Caminho alternativo (usado nas v0.3.3/v0.3.4, bloqueado desde a v0.5.5 pelo ruleset de tags, ver §0): `workflow_dispatch`.**
Actions → Release → Run workflow em `main` com `version=vX.Y.Z`. O
`softprops/action-gh-release` cria o tag no commit do run. **Atenção:** um tag
criado assim nasce do `GITHUB_TOKEN`, que **não dispara** workflows de
tag-push — o `deploy.yml` (imagem ghcr) precisa então de dispatch manual com
`tag=vX.Y.Z` (passo 6 da verificação). Nesse modo a imagem sai com as tags
`vX.Y.Z` + `latest` + sha, sem as derivadas semver `X.Y.Z`/`X.Y`.

## 3. O que o tag dispara (automático)

| Workflow | Publica |
|---|---|
| `release.yml` | Binários linux-x86_64/arm64, windows x86_64/arm64, macos-intel/arm64 + os archives correspondentes + pacotes Linux (`.deb`/`.rpm`/AppImage) + `install.sh` + `install.ps1` + os instaladores desktop do Windows + `SHA256SUMS` **e** um `<asset>.sha256` por asset (obrigatório: `garra update` lê o per-asset — `crates/garraia-cli/src/update.rs`) + o `latest.json` do updater desktop + uma **attestation de proveniência** por asset, numa GitHub Release com notas geradas |
| `deploy.yml` | Imagem `ghcr.io/michelbr84/garraia` multi-arch (amd64+arm64), tags `X.Y.Z`, `X.Y` e sha |

Assets da `release.yml`, em detalhe:

| Asset | Origem | Obrigatório? |
|---|---|---|
| `garraia-{linux,macos}-{x86_64,aarch64}`, `garraia-windows-x86_64.exe` | os 5 jobs de build principais | x86_64 sim; aarch64 best-effort |
| `garraia-windows-aarch64.exe` | job `build-windows-aarch64` | **best-effort** (wasmtime é Tier 3 nesse alvo) |
| `garraia-*.tar.gz` / `garraia-windows-{x86_64,aarch64}.zip` | step `Package archives` | acompanha o binário correspondente |
| `garraia-linux-{x86_64,aarch64}.deb` / `.rpm` | job `package-linux` (nfpm pinado, ADR 0015) | **best-effort**; aarch64 depende do binário aarch64 |
| `garraia-linux-x86_64.AppImage` | job `package-linux` (appimagetool pinado) | **best-effort** |
| `install.sh`, `install.ps1` | copiados do repo | sim |
| `garraia-desktop-windows-x86_64.msi`, `…-setup.exe` | job `build-windows-installer` | **best-effort** na série 0.5.x; **obrigatório** para a v0.6.0 (gate S13; o build falha sem o NSIS desde #2093) |
| `garraia-desktop-linux-x86_64.deb` / `.rpm` / `.AppImage` | job `build-linux-desktop` (bundler do Tauri via `scripts/build-desktop-linux.sh`) | **best-effort** no build; `.deb`/`.rpm` gerado e reprovado na instalação real (`smoke-deb-dpkg-release`, `smoke-rpm-dnf-release`, #2094) bloqueia a publicação; AppImage ~80-100MB (embute webkit2gtk) |
| `garraia-mobile-android.apk` | job `build-android-apk` (Flutter, `apps/garraia-mobile`) | **best-effort**; assinado com os secrets `ANDROID_KEYSTORE_*` quando existem, senão com a keystore de debug do runner (o job avisa) |
| `SHA256SUMS` + um `<asset>.sha256` por asset | step `Generate checksums` | sim |
| `latest.json` (updater do desktop Tauri) | step `Generate latest.json` (`scripts/release/latest-json.py`, #1568/#1590) | sim — fail-closed: sem nenhum artefato de updater com `.sig` o step recusa |
| attestation de proveniência por asset (`gh attestation verify`) | step `Attest build provenance` (`actions/attest-build-provenance@v4`) | sim — ver §4.3 |

**Por que os binários crus continuam publicados.** `garra update` resolve o
asset por nome exato (`update.rs:42-48`) e exige o `<asset>.sha256` irmão
(`:127`). Os archives são **aditivos**: trocá-los pelos binários quebraria o
auto-update de toda instalação já existente no momento em que ela pulasse para
essa versão. Não renomeie nem remova os assets crus.

**Instaladores desktop, ARM64 do Windows, pacotes Linux e o APK são best-effort.**
Os jobs `build-windows-installer`, `build-windows-aarch64`, `package-linux`,
`build-linux-desktop` e `build-android-apk` estão no `needs:` do job `release` mas deliberadamente
**fora** da condição `if:` — mesmo padrão do `build-linux-arm64`. Uma falha emite `::warning::` e a
release sai sem o asset correspondente, sem `continue-on-error` (proibido pelo
CLAUDE.md). Modo de falha conhecido: o `ProductVersion` do WiX é numérico de
três partes e não expressa prerelease semver, e ele vem da **versao do Cargo**
(o `tauri.conf.json` nao declara `version`, entao o bundler le
`version.workspace` do `Cargo.toml`), **nao da tag git** — uma **versao de
Cargo com `-rc`** faz o job do MSI falhar, nao o tag `-rc` por si so. O gating
absorve isso. O `package-linux` roda separado do
job `release` de propósito: nfpm e appimagetool são pinados por versão +
SHA-256, e uma falha deles não pode bloquear a release (ADR 0015).

Pré-releases: versões com `alpha`/`beta`/`rc` no nome são marcadas como
prerelease automaticamente.

## Auto-updater do desktop Tauri (ativo desde a v0.4.8)

O updater do app desktop está **ligado e publicado** desde #1568 (PR #1586,
2026-10-07) e consertado de ponta a ponta pelo #1590 (2026-10-08):

- `tauri.conf.json` aponta para `releases/latest/download/latest.json` com a
  `pubkey` do signer preenchida, e `bundle.createUpdaterArtifacts` liga a
  emissão dos `.tar.gz`/`.zip` de updater com a `.sig` ao lado.
- O step `Generate latest.json` do `release.yml` monta o arquivo a partir dos
  `.sig` estagiados (`scripts/release/latest-json.py`) e o publica como
  asset. O gerador é **fail-closed**: sem nenhum artefato de updater com
  `.sig`, o step recusa (exit 1) em vez de publicar um `latest.json` vazio.
- **Plataformas ausentes são omitidas**, não viram entrada vazia: um build
  best-effort que não saiu contribui menos assinatura, não uma entrada quebra.

Limite da primeira release com o updater (v0.4.8): o tag saiu **antes** do
#1590, então o `latest.json` publicado cobre só `linux-x86_64` e
`darwin-aarch64` — sem `windows-x86_64` (os `.nsis.zip`/`.msi.zip` com `.sig`
não existiam ainda) e sem `darwin-x86_64` (macOS Intel não buildou). Nas
releases seguintes o Windows entra no `latest.json` sempre que o job
best-effort do instalador Windows passar.

O caminho de atualização da **CLI** (`garra update`) é separado e não é
afetado por nada desta seção — ele segue no `<asset>.sha256` por asset
(regra 15). Os `.sig` do updater Tauri e as attestations do GitHub são
canais distintos e ambos verificáveis: `gh attestation verify` para os
assets crus (§4.3), e o próprio updater do app para os artefatos assinados
com a chave do Tauri.

## 4. Verificar

1. Actions: run `Release` verde para o tag (com no máximo os jobs best-effort
   em vermelho: linux-arm64, macos-arm64, windows-aarch64, installer,
   package-linux).
2. `https://github.com/michelbr84/GarraRUST/releases/latest` aponta para a
   versão nova, com todos os assets e seus `.sha256`, e os 5 nomes crus da
   release anterior presentes **byte-idênticos** (superfície do `garra
   update`, regra 15). O `latest.json` do updater desktop (o mesmo que o app
   consulta) deve listar as plataformas cujos jobs best-effort passaram —
   plataforma faltando ali = aquele build não saiu nesta release.
3. Attestations: `gh attestation verify garraia-linux-x86_64
   -R michelbr84/GarraRUST --tag vX.Y.Z` — o step `Attest build provenance`
   do `release.yml` assina cada asset com a identidade do workflow; verificar
   ao menos o binário principal de cada plataforma. Falhou = a release saiu
   sem a attestacao (o step roda antes do `Create Release`, entao um run
   vermelho ali significa release sem assets novos).
4. `garra update` a partir da versão anterior encontra e instala a nova.
   Este é o teste que prova que os formatos novos continuaram aditivos.
5. Windows: `irm https://github.com/michelbr84/GarraRUST/releases/latest/download/install.ps1 | iex`
   numa máquina real; abrir um terminal **novo** e confirmar `garraia --version`
   (prova que o PATH persistiu no registro, não só na sessão).
6. Pacotes Linux (quando o `package-linux` passou):
   `docker run --rm -v $PWD:/pkg ubuntu:22.04 bash -c "apt-get update -q && apt install -y /pkg/garraia-linux-x86_64.deb && garraia --version"`;
   `docker run --rm -v $PWD:/pkg fedora rpm -qip /pkg/garraia-linux-x86_64.rpm`;
   `chmod +x garraia-linux-x86_64.AppImage && ./garraia-linux-x86_64.AppImage --version`.
7. Deploy da imagem: com tag criado via push, o run `Deploy` dispara sozinho;
   com release via `workflow_dispatch`, disparar Actions → Deploy com
   `tag=vX.Y.Z` (ver §2). Depois `docker pull ghcr.io/michelbr84/garraia:<tag>`.
8. Garra Mobile: baixar `garraia-mobile-android.apk`, conferir o `.sha256`, instalar por
   sideload num Android 11+ e rodar a seção 1 e a seção *Runtime* do
   `docs/mobile-qa-checklist.md`. Sem os secrets `ANDROID_KEYSTORE_*` o APK não atualiza
   por cima de uma instalação assinada por outra chave — desinstale antes.
9. No dia seguinte, o `install-endpoints.yml` agendado deve estar verde —
   inclusive a sonda `release-cdn/install.ps1`, que ficava vermelha por design
   enquanto nenhuma release publicava o `install.ps1`.

## Rollback

Release ruim: apagar a Release e o tag (`git push origin :refs/tags/vX.Y.Z`),
corrigir via PR e cortar `vX.Y.Z+1`. Nunca reutilizar um tag já publicado —
`garra update` verifica SHA-256 e clientes podem ter cacheado os assets.
