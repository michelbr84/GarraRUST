# Portao de release do Garra Setup (v0.6.0)

`scripts/release/setup_gate.py` é o gate verificável da etapa **S13** do Garra
Setup ([#2096](https://github.com/michelbr84/GarraRUST/issues/2096)). Ele
existe porque o processo atual publica mesmo quando um pacote Desktop falta:
fechar issues ou ter testes Rust verdes não prova o compromisso de produto.

A série **0.5.x continua com o processo atual** — o gate só se aplica a versões
`>= 0.6.0`. Renomear o título da release, desligar uma flag ou omitir o
manifesto **não** libera a 0.6.0: sem manifesto, o gate reprova.

## Contrato

O manifesto é um JSON gerado no run (não escrito à mão) cujo campo `contrato`
deve ser exatamente
`garra-setup/v0.6.0`. Qualquer outro valor é `CONTRATO_INVALIDO`.

```json
{
  "contrato": "garra-setup/v0.6.0",
  "versao": "0.6.0",
  "commit": "<sha256 de 40 hex do candidato>",
  "artefatos": [
    {
      "plataforma": "windows",
      "arquitetura": "x86_64",
      "formato": "exe-nsis",
      "nome": "Garra_0.6.0_x64-setup.exe",
      "sha256": "<64 hex>",
      "assinatura": {"tipo": "authenticode", "verificada": true, "identidade": "..."},
      "proveniencia": {
        "verificada": true,
        "sujeito_sha256": "<64 hex>",
        "workflow": ".github/workflows/release.yml"
      }
    }
  ],
  "atualizador": {
    "nome": "latest.json",
    "entradas": ["windows-x86_64", "linux-x86_64", "darwin-aarch64", "darwin-x86_64"]
  },
  "promessas": {
    "idiomas": ["en", "pt", "es", "fr"],
    "modalidades": ["local", "online"],
    "canais": ["telegram", "whatsapp", "app"],
    "retomada": ["reinicio", "cancelamento", "recuperacao"]
  },
  "evidencias": [
    {
      "id": "instalacao-limpa-windows",
      "tipo": "instalacao-limpa",
      "plataforma": "windows",
      "commit": "<mesmo SHA do manifesto>",
      "status": "success",
      "artefatos_sha256": ["<hash de cada pacote realmente instalado>"],
      "canal": "stable"
    }
  ]
}
```

## Onde o manifesto mora e quem o executa

O que é versionado é o contrato do escopo: `release-setup/matriz-v0.6.0.json`
(alvos e formatos) e `release-setup/promessas-v0.6.0.json` (idiomas,
modalidades e canais). O manifesto em si **não** é escrito à mão nem
versionado: o job `release` do `.github/workflows/release.yml` o gera no próprio
run, a partir dos pacotes realmente construídos, e o portão o lê no mesmo run.

O `release/` é misto (assets da CLI, `SHA256SUMS`, `.sha256` irmãos,
`install.sh`/`install.ps1`, `latest.json`, APK). Por isso o run encena antes,
com `scripts/release/stage_setup_artifacts.py`, apenas os pacotes que
`setup_manifest.classificar()` aceita, em `release-setup/artefatos`, e aponta
**gerador e portão** para esse diretório — sem lista de exceções que esconderia
um pacote mal nomeado.

O portão roda no job de publicação depois de `latest.json` (entrada do gerador)
e do manifesto, e antes de `softprops/action-gh-release`. O passo não tem `if:`
de versão: o próprio script devolve OK para a série 0.5.x, e um `if:` que erre o
formato da tag sumiria com o gate em silêncio. Versão com `-` (pré-release) é
avaliada como canal `rc`; o resto, como `stable`.

A ligação é verificada por `scripts/release/tests/test_release_wiring.py` e
`test_manifest_wiring.py`, que leem o workflow e reprovam se um passo sumir,
perder a versão/manifesto/artefatos encenados ou for movido para depois da
publicação. `test_stage_setup_artifacts.py` cobre o staging.

## O que o gate exige

- **Matriz prometida** (`FORMATOS_OBRIGATORIOS`): `.exe` NSIS e `.msi`
  (Windows x86_64), `.AppImage`, `.deb` e `.rpm` (Linux x86_64), `.dmg` em
  Apple Silicon e Intel. Pacote CLI não satisfaz pacote gráfico.
- **Artefato presente e hash medido** igual ao do manifesto (`ARTEFATO_AUSENTE`,
  `HASH_DIVERGENTE`).
- **Chave de artefato única**: duas entradas para o mesmo
  `plataforma/arquitetura/formato` não passam (`ARTEFATO_DUPLICADO`, nomeando
  os dois arquivos) — sem isso uma delas sairia publicada sem conferência, por
  trás do índice do gate. O gerador do manifesto recusa o diretório com dois
  nomes na mesma chave antes de escrever o arquivo.
- **Assinatura verificada** por artefato (`ASSINATURA_NAO_VERIFICADA`):
  Authenticode no Windows; Developer ID **e** notarização/stapling no macOS;
  checksum de pacote publicado no Linux.
- **Critério alternativo explícito (aceite de risco S13, 25/12/2026):** por
  decisão do dono (opção 2), enquanto não houver certificados Authenticode e
  Developer ID, o portão aceita `assinatura.tipo ==
  "sha256-proveniencia-updater"` com `aceite == "s13-2026-12-25"` **somente**
  quando, no mesmo artefato, o sha256 for válido, a proveniência do job estiver
  verificada com o digest medido e o `latest.json` do candidato declarar
  `signature` (`.sig` do updater) para todos os alvos da matriz. Sem qualquer
  uma dessas provas o pacote reprova como não verificado. O tipo alternativo
  não é Authenticode nem notarização: o risco residual é o aviso de confiança
  do Windows/macOS, registrado em `#2083` (decisão do dono de 25/12/2026);
  quando houver certificado, os tipos fortes voltam a ser exigidos.
- **Proveniência atestada** por artefato (`PROVENIENCIA_AUSENTE`,
  `PROVENIENCIA_NAO_VERIFICADA`): `gh attestation verify` tem de provar que o
  pacote saiu do `release.yml` deste repositório e que o digest atestado é **o sha256 medido**.
  Assinatura diz quem assinou e hash diz que bytes; nenhum dos dois prova de
  qual build o arquivo veio. O mapa vem de
  `scripts/release/setup_proveniencia.py` (no `release.yml`, o passo
  *Prove Setup package provenance* roda depois da attestation e antes do
  portão) e entra no gerador por `--proveniencia`; arquivo sem atestação entra
  como `verificada: false` e reprova. A atestação é emitida **antes** do
  portão, sobre tudo que está em `release/`: ela prova que o arquivo passou
  pelo run de release, não que o candidato foi aprovado — um corte reprovado
  deixa atestações publicadas, mas nenhuma release.
- **Updater completo** para todos os alvos da matriz (`UPDATER_INCOMPLETO`).
  O portão lê também o `latest.json` que esta release vai publicar
  (`--latest-candidato`): a versão tem de ser a do manifesto e cada alvo
  prometido precisa de `signature` e `url` não vazias, par exigido igualmente
  na geração do manifesto (`UPDATER_METADADOS_INVALIDOS`). Ele é distinto do
  `latest.json` do canal **estável** (`--latest-json`), usado só na regra de
  canal abaixo: numa RC, o do candidato aponta para a própria RC.
  Alvo **fora da matriz** é promessa quebrada nas duas pontas
  (`UPDATER_ALVO_DESCONHECIDO` no portão e recusa na geração): um
  `linux-aarch64` a mais não tem pacote, assinatura nem evidência, e o updater
  passaria a oferecer update para quem nunca recebe build.
- **Evidências** de instalação limpa e atualização por plataforma, mais
  idiomas, modalidades, canais e retomada (`EVIDENCIA_AUSENTE`), com status
  `success` — `skipped`, `cancelled`, `missing` e erro de API não valem
  (`EVIDENCIA_NAO_EXECUTADA`).
- **Vínculo ao SHA inteiro** do candidato: commit de 40 hex no manifesto
  (`COMMIT_INVALIDO`) e evidência do mesmo commit (`EVIDENCIA_SHA_DIVERGENTE`).
- **Evidência não envelhece em silêncio**: se o hash de um pacote citado pela
  evidência não é mais o atual, a evidência é invalidada (`EVIDENCIA_ANTIGA`).
- **Evidência de plataforma cita o pacote testado**: instalação limpa ou
  atualização sem nenhum `sha256` de pacote no relatório só declara status —
  não prova qual arquivo foi instalado — e reprova (`EVIDENCIA_SEM_ARTEFATO`),
  nomeando o tipo e a plataforma.
- **Evidência de plataforma cita pacote daquela plataforma**: citar só o hash de
  outro alvo (por exemplo, `instalacao-limpa (windows)` listando apenas o
  AppImage do Linux) não prova a instalação no alvo prometido e reprova
  (`EVIDENCIA_PLATAFORMA_DIVERGENTE`). Citar também pacotes de outras
  plataformas continua válido, desde que ao menos um seja do próprio alvo.
- **Evidência de plataforma cobre cada arquitetura prometida**: o alvo da matriz
  é plataforma + arquitetura, então um relatório `macos` que cite só o DMG Apple
  Silicon não prova o DMG Intel (nem o inverso) e reprova
  (`EVIDENCIA_ARQUITETURA_AUSENTE`, nomeando a arquitetura sem teste). O gerador
  aceita um relatório por tipo e plataforma: testado nos dois Macs, o mesmo
  relatório cita os dois DMGs, repetindo `--artefato`. Só se cita pacote
  realmente testado; quem executou o teste é registrado no bloco de
  proveniência de execução (item abaixo).
- **Proveniência de execução da evidência**: além da proveniência do
  **artefato** (atestação do build), cada evidência carrega
  `proveniencia_execucao`. Evidência sem esse bloco reprova
  (`EVIDENCIA_SEM_PROVENIENCIA`) e bloco inválido reprova
  (`EVIDENCIA_PROVENIENCIA_INVALIDA`): proveniência de outro commit, `origem`
  fora de `actions|manual`, no `actions` `run_id`/`run_attempt` não numéricos,
  `job`/`workflow_ref`/`runner` ausentes, e no `manual` `operador` ou `maquina`
  vazios. O emissor grava o bloco automaticamente: rodando no GitHub Actions
  usa `GITHUB_RUN_ID`, `GITHUB_RUN_ATTEMPT`, `GITHUB_JOB`,
  `GITHUB_WORKFLOW_REF`, `RUNNER_NAME/OS/ARCH` e recusa quando `GITHUB_SHA`
  difere do `--commit` (relatório emitido de outro checkout não prova este
  candidato); fora do Actions grava `origem: manual` com `--operador` (ou
  usuário do ambiente) e o nome da máquina. O bloco é **declarado**: o portão
  confere a forma e o vínculo com o commit, não consulta a API do GitHub para
  atestar que o run existiu — por isso o ref `evidencias/setup` continua sendo
  a raiz de confiança (ver abaixo).
- **Instalação limpa cobre cada formato prometido**: `.exe` e `.msi`, ou `.deb`,
  `.rpm` e `.AppImage`, são instaladores distintos, e instalar um não prova o
  outro. Em `instalacao-limpa`, formato da matriz sem pacote testado reprova
  (`EVIDENCIA_FORMATO_AUSENTE`, nomeando o formato).
  Limite conhecido: `atualizacao` é cobrada só por arquitetura, porque um
  formato novo (o `.rpm` gráfico) não tem versão publicada de onde atualizar.
- **Canal coerente**: versão pré-release ou `latest.json` estável divergente
  não passam como `stable` (`CANAL_INCOMPATIVEL`). Num corte `rc` o
  `latest.json` **estável** também é conferido: se ele já aponta para uma
  pré-release, o gate reprova em vez de deixar o updater dos usuários estáveis
  na RC.
- **Promessa coberta**: idioma/modalidade/canal/cenário de retomada anunciado
  sem evidência de cobertura reprova (`PROMESSA_NAO_COBERTA`), e promessa
  omitida reprova (`PROMESSA_AUSENTE`): os cenários de `retomada` prometidos em
  `release-setup/promessas-v0.6.0.json` (reinício, cancelamento,
  recuperação — plano 0368 §9) são cobrados um a um.
- **Fora da promessa da v0.6.0 (decisão do dono, 2026-12-29)**: `cloud`, porque
  o Garra Cloud ainda não publica o login
  ([#2090](https://github.com/michelbr84/GarraRUST/issues/2090)), e `reboot`,
  porque falta execução com reinício real do SO
  ([#2087](https://github.com/michelbr84/GarraRUST/issues/2087)). As issues
  seguem abertas. As regras do portão não mudaram: quando um item voltar ao
  arquivo de promessas, a evidência dele volta a ser cobrada.
- **Canal exige comunicação real**: a promessa `canais` só é coberta por
  evidência que declara `"execucao": "real"`. Evidência sem o campo reprova
  (`EVIDENCIA_NATUREZA_AUSENTE`), valor fora de `real|simulado` reprova
  (`EVIDENCIA_NATUREZA_INVALIDA`) e item coberto apenas por execução simulada
  reprova (`PROMESSA_SO_SIMULADA`), nomeando o canal. É o plano 0368 §9:
  "comunicação real pelos caminhos anunciados; fixtures da UI não substituem
  integração externa". Os canais prometidos são Telegram, WhatsApp e o chat do
  app (`app`), como no épico #2083. O gerador (`setup_evidence.py`) e o emissor
  (`setup_evidence_report.py --execucao real|simulado`) aplicam a mesma regra
  antes de gravar.
- **Modalidade declara a natureza e Cloud exige execução real**: a evidência de
  `modalidades` também precisa declarar `"execucao": "real"|"simulado"` — sem o
  campo reprova (`EVIDENCIA_NATUREZA_AUSENTE`). Um ensaio **simulado** cobre
  `local` e `online`, mas não a promessa `cloud`, quando ela é declarada: o item fica de fora da
  cobertura real e reprova (`PROMESSA_SO_SIMULADA`, nomeando `cloud`). É o
  plano 0368 §4: "link ou mock não fecha #2090". O gerador e o emissor
  (`--execucao`) aplicam a mesma regra antes de gravar.
- **Versão legível e a mesma do manifesto**: `--versao` aceita a tag como o
  `release.yml` a entrega (`v0.6.0`) e o número puro (`0.6.0`). Versão que o
  gate não consegue ler reprova (`VERSAO_INVALIDA`) em vez de ser tratada como
  série antiga, e manifesto de outra versão não vale (`VERSAO_DIVERGENTE`).
- **`latest.json` pedido tem de ser lido**: `--latest-json` ou
  `--latest-candidato` apontando para arquivo ausente ou ilegível reprova
  (`LATEST_JSON_ILEGIVEL`).
- **Promessa não pode ser encurtada no manifesto**: o manifesto *repete* as
  listas de `release-setup/promessas-v0.6.0.json`, e o portão compara as duas.
  Item prometido que o manifesto não declara — ou `promessas` ausente por
  inteiro — reprova com `PROMESSA_REDUZIDA` nomeando o tipo e os itens. Sem
  essa comparação, `"idiomas": ["en"]` passava e a cobertura exigida encolhia
  junto: publicar 0.6.0 com recorte de escopo pela via mais barata. O arquivo
  versionado é exigido (`PROMESSAS_CONTRATO_AUSENTE`; `--promessas` para outro
  caminho), ilegível/de outro contrato/lista vazia reprovam
  (`PROMESSAS_CONTRATO_INVALIDA`) em vez de desligar a checagem. Declarar item
  **a mais** continua permitido — só exige a evidência de cobertura dele.
  O contrato precisa declarar `idiomas`, `modalidades`, `canais` e `retomada`
  como listas não vazias de texto; `promessas` do manifesto fora de objeto é
  reportada como `PROMESSA_INVALIDA` em vez de interromper o portão.

## Uso

No workflow, o portão recebe o manifesto gerado e o staging do mesmo run:

```bash
python3 scripts/release/setup_gate.py \
  --versao "${VERSION#v}" \
  --manifesto "release-setup/setup-${VERSION#v}.json" \
  --canal "${CANAL}" \
  --artefatos release-setup/artefatos \
  --latest-candidato release/latest.json
```

Fora do workflow, sobre um diretório já encenado:

```bash
python3 scripts/release/stage_setup_artifacts.py \
  --origem release --destino release-setup/artefatos
python3 scripts/release/setup_gate.py \
  --versao 0.6.0 \
  --manifesto release-setup/setup-0.6.0.json \
  --canal stable \
  --artefatos release-setup/artefatos \
  --latest-candidato release/latest.json
```

Saída `0` quando passa; `1` listando um bloqueio por linha, no formato
`CODIGO: detalhe`. O relatório imprime códigos e alvos — nunca identidade de
assinatura, token ou caminho privado.

## Como registrar a evidência real

As evidências por plataforma (`instalacao-limpa`, `atualizacao`) e as gerais
(`idiomas`, `modalidades`, `canais`, `retomada`) vêm de **execuções reais** em
máquina/VM limpa. Job de build do CI não produz instalação: um `cargo tauri
build` verde não instala nada, então nenhum job de build grava esse relatório.

Quem executa o teste de aceite grava o relatório com o emissor — sem editar
JSON à mão e já validado contra a matriz:

```bash
python3 scripts/release/setup_evidence_report.py \
  --commit <sha40> \
  --matriz release-setup/matriz-v0.6.0.json \
  --artefatos release-setup/artefatos \
  --saida relatorios-do-setup/v0.6.0/windows-instalacao.json \
  --tipo instalacao-limpa --plataforma windows --status success \
  --artefato Garra_0.6.0_x64-setup.exe \
  --artefato Garra_0.6.0_x64_en-US.msi \
  --operador "quem executou o teste" \
  --detalhe "VM limpa Windows 11 23H2; wizard completo"
```

O emissor recusa, **antes de gravar**: SHA que não é o inteiro de 40 hex,
tipo fora da matriz para aquela plataforma (ou tipo de plataforma sem
`--plataforma`), artefato que não é o nome simples de um arquivo do diretório
encenado (caminho, `..` e symlink recusam, pela mesma regra do gerador),
evidência geral que cita artefato, `idiomas`/`modalidades`/`canais` sem
`--cobertura`, `canais`/`modalidades` sem `--execucao real|simulado` (canal só
cobre a promessa com comunicação real e `cloud` não fecha com mock),
`--status` fora de `success`/`failure`/`skipped`, `--saida` que
não termina em `.json` e `--saida` que já existe (substituir um relatório
gravado pede `--forcar`). O emissor grava `proveniencia_execucao` sempre:
`origem: actions` quando roda no GitHub Actions (recusa se `GITHUB_SHA` não for
o `--commit`), `origem: manual` fora dele com `--operador` (ou usuário do
ambiente) e o hostname da máquina. O status é o resultado **real**: uma falha é
gravada como falha e quem reprova é o gerador/portão — o emissor não converte
falha em sucesso. Saída `0` grava; `1` entrada não sustenta a evidência;
`2` ambiente ilegível (matriz ausente ou malformada, diretório de artefatos
inexistente).

### Modalidades: jornada medida pelo próprio binário

`modalidades` não é digitada: `scripts/release/setup_modalidades.py` roda a
jornada com o binário do candidato (`garra ask --json`, envelope
`garra.ask.v1`) e grava o relatório pelo mesmo emissor. Sucesso exige código de
saída 0, `ok: true` e `answer` não vazio; qualquer outra coisa é gravada como
`status: failure`.

```bash
python3 scripts/release/setup_modalidades.py \
  --modo local --execucao real --garra ./garraia-linux-x86_64 \
  --modelo qwen2.5vl:7b --url http://127.0.0.1:11434/v1 \
  --commit <sha40> --saida relatorios-do-setup/v0.6.0/modalidades-local.json
```

Dois guardas impedem evidência inflada: `online` com `--execucao real` exige
endpoint remoto **e** `https` (stub em loopback é ensaio — use
`--execucao simulado`), e `local` com `--execucao real` exige runtime na
própria máquina. Rode uma vez por modo; cada relatório cobre a modalidade que
executou.

O endpoint não vai por `--url`: medido no binário 0.5.5, `garra ask --url` é
ignorado nos provedores `ollama` e `openai` (com porta morta a jornada
respondia pelo 11434 padrão; com `openai` ia para `api.openai.com`). O script
grava a entrada `llm:` num HOME isolado e roda `--provider setup-modalidade`,
então o endpoint medido é o que a jornada usou. Em `local` real o `--url`
precisa ser o padrão `http://127.0.0.1:11434/v1`, porque é ele que o provedor
`ollama` resolve.

A configuração do operador não entra na jornada: o script fixa
`GARRAIA_CONFIG_DIR` no diretório isolado, porque a CLI lê essa variável e o
diretório XDG antes do HOME. Em `online`, `--provider` escolhe o tipo dessa
entrada `llm:` e a chave vem da variável correspondente do ambiente:

```bash
OPENROUTER_API_KEY=... python3 scripts/release/setup_modalidades.py \
  --modo online --execucao real --garra ./garraia-linux-x86_64 \
  --provider openrouter --url https://openrouter.ai/api/v1 \
  --modelo <modelo> --commit <sha40> \
  --saida relatorios-do-setup/v0.6.0/modalidades-online.json
```

### Evidências que já têm suite automatizada (`idiomas`, `retomada`)

Duas evidências gerais não saem de VM limpa: `idiomas` (Playwright em
`crates/garraia-desktop/tests`) e `retomada` (suite do `garraia-desktop-core`
com a feature `setup`). Para elas, chamar o emissor com `--status success`
depois de rodar o suite deixa o relatório afirmando um resultado que o arquivo
não prova. `setup_evidencia_executada.py` fecha o vínculo: roda o comando, lê o
código de saída e grava o relatório pelo mesmo emissor.

```bash
cd crates/garraia-desktop/tests
python3 ../../../scripts/release/setup_evidencia_executada.py \
  --chave idiomas --commit <sha40> \
  --matriz ../../../release-setup/matriz-v0.6.0.json \
  --artefatos ../../../release-setup/artefatos \
  --saida ../../../relatorios-do-setup/v0.6.0/idiomas.json \
  --cobertura pt,en,es,fr \
  -- npx playwright test -g idioma --reporter=line
```

O comando vai depois de `--`. O `detalhe` grava o comando, o `rc` e a última
linha da saída (redigindo o que parece credencial — o relatório é público no
ref de evidências; a redação reconhece formatos comuns, então confira o arquivo
antes de publicar). Só o primeiro `--` é do script: `-- cargo test -- --nocapture`
chega inteiro ao suite. Commit, matriz e artefatos são conferidos antes de rodar. Saída `0` = suite passou e relatório `success`; `1` = suite
falhou e o relatório foi gravado como `failure` (o portão reprova, o script não
esconde); `2` = recusa antes de rodar (chave fora de `idiomas`/`retomada`,
cobertura vazia, `--saida` existente sem `--forcar`, comando ausente ou
estouro de `--timeout`), nada gravado.

Depois, `setup_evidence.py` compõe `evidencias-<versao>.json` a partir desses
relatórios medindo o sha256 dos pacotes no staging encenado.

Quando os formatos de um alvo são provados por **jobs distintos** (o MSI instala
num runner, o NSIS em outro), cada job grava a própria fonte citando só o pacote
que ele executou, e o gerador **soma** as fontes do mesmo run para aquele alvo:
`smoke-windows` grava `windows-msi.json` com o `.msi` e `smoke-windows-nsis`
grava os relatórios do `.exe`. Duas fontes com o mesmo `status` cujos
`artefatos_sha256` não colidem compõem um único alvo; duas fontes reivindicando
o **mesmo** pacote reprovam por ambiguidade (qual execução provou o formato?) e
a proveniência de **todas** as fontes é validada. Um único relatório citando
todos os pacotes continua válido para teste manual numa VM que instalou os dois
formatos.

### Canais: troca medida no registro durável do gateway

`canais` também não é digitada: `scripts/release/setup_canais.py` mede o
registro que o gateway grava em `persist_turn` (`sessions.db`,
`metadata.channel_id` de cada mensagem) e só grava o relatório quando existe
uma troca `user` (com conteúdo) seguida de `assistant` (com conteúdo), na mesma
sessão, atribuída ao canal. Mensagem isolada, par invertido, resposta vazia ou
troca de outro canal não viram sucesso — nada é gravado e a saída é `1`.

```bash
python3 scripts/release/setup_canais.py \
  --canal telegram --execucao real \
  --db <config-do-candidato>/data/sessions.db --desde 2026-12-30T12:00:00Z \
  --commit <sha40> --saida relatorios-do-setup/v0.6.0/canais-telegram.json
```

Fontes aceitas por canal da promessa: `telegram` → `telegram`; `whatsapp` →
`whatsapp` ou `whatsapp_linked`; `app` → `desktop` ou `web` (chat do app
desktop e chat embutido do gateway). `--execucao real` exige `--desde` (troca
antiga não prova a jornada do candidato) e é recusado antes de ler o banco.
Metadado de mensagem ilegível não atribui canal, e o `sessions.channel_id` da
sessão não é usado como fallback (ele guarda só o último turno). O detalhe
gravado não carrega id de sessão nem conteúdo — o `whatsapp-linked-<jid>`
contém telefone. Rode uma vez por canal; cada relatório cobre o canal medido.
A execução real ainda depende de mensagem enviada por uma pessoa pelo canal
(bot do Telegram, QR do WhatsApp) — o produtor mede, não simula transporte.

`--db` tem de apontar para o `sessions.db` da instância do **candidato**. O banco
não guarda a versão do gateway que respondeu, então o produtor não tem como
recusar o banco de outra instalação: o relatório sairia com o `--commit` errado.

Duas coisas que o registro não prova: o gateway grava a troca **antes** de
enviar a resposta, então confira no aparelho que ela chegou; e uma resposta de
voz interrompida é gravada como aviso, que o produtor não aceita como resposta.

### Onde os relatórios vivem

Um relatório carrega `commit`, que é o commit **testado** — e o checkout da
release roda exatamente nesse commit. Nenhum commit pode conter o seu próprio
SHA, então um diretório versionado no commit do tag nunca satisfaz
`--commit $SHA`: o gerador recusaria toda entrada. Por isso os relatórios
ficam no ref dedicado **`evidencias/setup`**, um diretório por versão
(`v0.6.0/`), e entram no run só como cópia de trabalho:

- o passo *Buscar relatorios do Setup (v0.6.0+)* faz
  `git fetch --depth=1 origin refs/heads/evidencias/setup` e
  `git restore --source=… --worktree -- relatorios-do-setup`, sem mover
  `github.sha` nem tocar no histórico da release;
- o gerador lê `--relatorios "relatorios-do-setup/v${VERSION}"`.

Ref ausente aborta o job no `git fetch` (rc 128); ref sem
`relatorios-do-setup/` aborta no `git restore` (rc 1). Ref com esse diretório
mas sem o da versão (`v<versao>/`) passa pelo `git restore` e reprova no passo
seguinte: o gerador sai com rc 2 ("diretorio de relatorios ... nao existe",
falta de ambiente). Nos três casos o corte reprova em vez de gerar conjunto
parcial. O
ref guarda apenas os relatórios do candidato corrente; relatório de outro
commit continua sendo recusado pelo gerador.

Quem monta esse diretório usa `scripts/release/montar_relatorios_setup.py`:
`--artefatos` recebe os relatórios baixados do run do `desktop.yml` no SHA
candidato (`gh run download <id> -D <dir>`, 9 chaves) e `--manuais` recebe as
evidências gerais regravadas no mesmo SHA (4 chaves). A lista exigida sai do
contrato versionado — 4 gerais de `release-setup/matriz-v0.6.0.json` mais 9 do
workflow, 13 no total — e o script recusa (nada escrito) relatório de outro
commit, chave duplicada, chave ausente ou execução que não foi `success`. As
evidências com promessa também podem vir num arquivo por item, como o
`setup_modalidades.py` grava (`modalidades-local.json` e
`modalidades-online.json`): o script leva os dois para o ref e cobra a promessa
sobre a soma. Item repetido, natureza de execução divergente ou duas execuções
no mesmo arquivo são recusados, como no gerador. Um
coletor de 11 chaves fixas, sem `modalidades` e `canais`, aceitava o conjunto
incompleto e o corte só reprovava no job `release`.

O `--destino` é recriado do zero a cada montagem. Por isso ele não pode ser, conter
ou ficar dentro de `--artefatos` ou `--manuais`, nem ter arquivo que o script não
grava: nesses casos sai com `2` sem apagar nada. Na prática, grave os
relatórios gerais num diretório próprio, e não no que vai para o ref.

**O ref `evidencias/setup` é raiz de confiança e precisa de proteção antes do
primeiro tag `>= 0.6.0`.** O relatório prova *qual commit* foi testado, não
*quem* testou de forma independente: `proveniencia_execucao` registra o
run/job declarado ou o operador/máquina, mas é dado do próprio relatório, não
uma consulta à API do GitHub. Quem consegue dar push direto nesse ref consegue
publicar um JSON citando o SHA do candidato e aprovar o portão. Enquanto o ref não existe
o corte falha fechado; ao criá-lo, o dono do repositório precisa aplicar um
ruleset (push restrito, ou PR com revisão obrigatória) — é configuração do
GitHub, fora do alcance deste repositório, e nenhum teste daqui a verifica.

## Estado da implementação

O portão, o gerador do manifesto, o staging, o dispatch de staging (input
`publish` desmarcado por padrão: constrói e roda o portão sem criar tag nem
Release) estão na `main` e cobertos por `scripts/release/tests`. A geração de
evidências (`setup_evidence.py`) e o emissor de relatórios
(`setup_evidence_report.py`) também estão entregues com testes.

Com esta PR, o `release.yml` executa, para versões `>= 0.6.0`, staging dos
pacotes → busca dos relatórios reais no ref `evidencias/setup` → geração de
`release-setup/evidencias-<versao>.json` a partir deles → verificação de
assinaturas (`setup_assinaturas.py`, abaixo) → manifesto → portão, nessa ordem
e antes da publicação. Um teste de fiação lê o próprio workflow e reprova passo
ausente, caminho divergente do consumido pelo manifesto, ordem trocada e falha
engolida.

A assinatura de cada pacote é **medida**, nunca presumida: o passo
*Verificar assinaturas do Setup* roda `scripts/release/setup_assinaturas.py`,
que confere Authenticode (`osslsigncode`) no `.exe`/`.msi` e o ticket de
notarização (`stapler validate`) no `.dmg` — este último medido no job macOS e
entregue como relatório da plataforma em
`release-setup/assinaturas-plataforma/` do ref `evidencias/setup`, restaurado
antes do laço `--extra`, que só vale para o `sha256` que declara (o nome do
pacote no staging não tem versão) —, escreve
`release-setup/assinaturas-<versao>.json` e recusa nomeando o formato quando não
existe verificação no repositório (`.deb`, `.rpm`, `.AppImage`). O runner da
release (ubuntu-latest) não traz `osslsigncode`: o passo instala a ferramenta
antes de medir; falha de instalação deixa a nota e o script recusa o pacote.

O laudo por plataforma (`release-setup/assinaturas-plataforma/<so>.json`) tem
produtor explícito: na máquina que notariza/assina, `scripts/release/setup_assinatura_plataforma.py
--artefatos <dir> --saida release-setup/assinaturas-plataforma/macos.json`
mede com a ferramenta local do formato (`stapler`/`osslsigncode`), escreve o
JSON com o `sha256` do pacote medido no mesmo contrato 0/1/2 do produtor da release e **recusa** quando a
ferramenta falta ou a verificação falha — nada é laudado por semelhança. Quem
testa entrega esse arquivo no ref de evidências, como já ocorre com
`relatorios-do-setup`.

Antes dele nada produzia esse arquivo: o manifesto o lia "se existir" e todo
corte 0.6.0 abortava com "assinatura não verificada" para todos os pacotes.

O produtor aceita `--aceite-risco s13-2026-12-25` (passado pelo `release.yml`
no passo do Setup): quando a assinatura de SO não existe ou não pode ser medida,
ele registra o tipo alternativo em vez de recusar o pacote. Assinatura presente
e inválida (digest divergente, certificado não confiável) ou saída desconhecida
da ferramenta não é ausência: o pacote é recusado mesmo com o aceite. Sem a opção, o
comportamento estrito continua: nada é marcado como verificado por semelhança.
O manifesto e o portão conferem o sha256, a proveniência do job e o `.sig` do
updater antes de aceitar esse tipo.

O que **não** está entregue é a evidência física (assinatura Windows/Apple,
instalação em máquina limpa e upgrade real em cada plataforma): sem esses
relatórios no ref `evidencias/setup` o gerador reprova e a 0.6.0 não publica —
por desenho. Nenhuma tag ou publicação é autorizada por este documento.
