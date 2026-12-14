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
      "assinatura": {"tipo": "authenticode", "verificada": true, "identidade": "..."}
    }
  ],
  "atualizador": {
    "nome": "latest.json",
    "entradas": ["windows-x86_64", "linux-x86_64", "darwin-aarch64", "darwin-x86_64"]
  },
  "promessas": {
    "idiomas": ["en", "pt", "es", "fr"],
    "modalidades": ["local", "online", "cloud"],
    "canais": ["telegram", "whatsapp", "app"]
  },
  "evidencias": [
    {
      "id": "instalacao-limpa-windows",
      "tipo": "instalacao-limpa",
      "plataforma": "windows",
      "commit": "<mesmo SHA do manifesto>",
      "status": "success",
      "artefatos_sha256": ["<hash do pacote realmente instalado>"],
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
- **Assinatura verificada** por artefato (`ASSINATURA_NAO_VERIFICADA`):
  Authenticode no Windows; Developer ID **e** notarização/stapling no macOS;
  checksum de pacote publicado no Linux.
- **Updater completo** para todos os alvos da matriz (`UPDATER_INCOMPLETO`).
- **Evidências** de instalação limpa e atualização por plataforma, mais
  idiomas, modalidades, canais e retomada (`EVIDENCIA_AUSENTE`), com status
  `success` — `skipped`, `cancelled`, `missing` e erro de API não valem
  (`EVIDENCIA_NAO_EXECUTADA`).
- **Vínculo ao SHA inteiro** do candidato: commit de 40 hex no manifesto
  (`COMMIT_INVALIDO`) e evidência do mesmo commit (`EVIDENCIA_SHA_DIVERGENTE`).
- **Evidência não envelhece em silêncio**: se o hash de um pacote citado pela
  evidência não é mais o atual, a evidência é invalidada (`EVIDENCIA_ANTIGA`).
- **Canal coerente**: versão pré-release ou `latest.json` estável divergente
  não passam como `stable` (`CANAL_INCOMPATIVEL`).
- **Promessa coberta**: idioma/modalidade/canal anunciado sem evidência de
  cobertura reprova (`PROMESSA_NAO_COBERTA`).
- **Versão legível e a mesma do manifesto**: `--versao` aceita a tag como o
  `release.yml` a entrega (`v0.6.0`) e o número puro (`0.6.0`). Versão que o
  gate não consegue ler reprova (`VERSAO_INVALIDA`) em vez de ser tratada como
  série antiga, e manifesto de outra versão não vale (`VERSAO_DIVERGENTE`).
- **`latest.json` pedido tem de ser lido**: `--latest-json` apontando para
  arquivo ausente ou ilegível reprova (`LATEST_JSON_ILEGIVEL`).

## Uso

No workflow, o portão recebe o manifesto gerado e o staging do mesmo run:

```bash
python3 scripts/release/setup_gate.py \
  --versao "${VERSION#v}" \
  --manifesto "release-setup/setup-${VERSION#v}.json" \
  --canal "${CANAL}" \
  --artefatos release-setup/artefatos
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
  --latest-json release/latest.json
```

Saída `0` quando passa; `1` listando um bloqueio por linha, no formato
`CODIGO: detalhe`. O relatório imprime códigos e alvos — nunca identidade de
assinatura, token ou caminho privado.

## Estado da implementação

O portão, o gerador do manifesto, o staging, o dispatch de staging (input
`publish` desmarcado por padrão: constrói e roda o portão sem criar tag nem
Release) e o gerador de evidências (`setup_evidence.py`, #2231) estão na `main`
e cobertos por `scripts/release/tests`.

Com esta PR, o `release.yml` executa, para versões `>= 0.6.0`, staging dos
pacotes → geração de `release-setup/evidencias-<versao>.json` a partir de
`evidencias-brutos/` → manifesto → portão, nessa ordem e antes da publicação.
Um teste de fiação lê o próprio workflow e reprova passo ausente, caminho
divergente do consumido pelo manifesto, ordem trocada e falha engolida.

O que **não** está entregue é a evidência física (assinatura Windows/Apple,
instalação em máquina limpa e upgrade real em cada plataforma): os relatórios
por plataforma são escritos pelo emissor (`setup_evidence_report.py`, PR #2232)
a partir de execuções reais; sem eles em `evidencias-brutos/` o gerador reprova
e a 0.6.0 não publica — por desenho. Nenhuma tag ou publicação é autorizada por
este documento.
