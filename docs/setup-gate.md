# Portao de release do Garra Setup (v0.6.0)

`scripts/release/setup_gate.py` é o gate verificável da etapa **S13** do Garra
Setup ([#2096](https://github.com/michelbr84/GarraRUST/issues/2096)). Ele
existe porque o processo atual publica mesmo quando um pacote Desktop falta:
fechar issues ou ter testes Rust verdes não prova o compromisso de produto.

A série **0.5.x continua com o processo atual** — o gate só se aplica a versões
`>= 0.6.0`. Renomear o título da release, desligar uma flag ou omitir o
manifesto **não** libera a 0.6.0: sem manifesto, o gate reprova.

## Contrato

O manifesto é um JSON versionado cujo campo `contrato` deve ser exatamente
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

O manifesto do candidato fica versionado em `release-setup/setup-<versao>.json`
(sem o `v` da tag: `release-setup/setup-0.6.0.json`). Ele **nao** entra no
diretorio `release/`, que e o que vai anexado a Release: o manifesto descreve
os pacotes, nao e um deles.

O job `release` do `.github/workflows/release.yml` executa o portao antes do
`softprops/action-gh-release`, com `--artefatos release` (os arquivos que
serao publicados). O passo nao tem `if:` de versao: o proprio script devolve OK
para a serie 0.5.x, e um `if:` que erre o formato da tag sumiria com o gate em
silencio. Versao com `-` (pré-release) e avaliada como canal `rc`; o resto,
como `stable`.

A ligacao e verificada por `scripts/release/tests/test_release_wiring.py`, que
le o workflow e reprova se o passo sumir, perder a versao/manifesto ou for
movido para depois da publicacao.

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

```bash
python3 scripts/release/setup_gate.py \
  --versao 0.6.0 \
  --manifesto release/setup-0.6.0.json \
  --canal stable \
  --artefatos release \
  --latest-json release/latest.json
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
  --saida evidencias-brutos/windows-instalacao.json \
  --tipo instalacao-limpa --plataforma windows --status success \
  --artefato Garra_0.6.0_x64-setup.exe \
  --detalhe "VM limpa Windows 11 23H2; wizard completo"
```

O emissor recusa, **antes de gravar**: SHA que não é o inteiro de 40 hex,
tipo fora da matriz para aquela plataforma (ou tipo de plataforma sem
`--plataforma`), artefato citado que não existe no diretório encenado,
`idiomas`/`modalidades`/`canais` sem `--cobertura`, e `--status` fora de
`success`/`failure`/`skipped`. O status é o resultado **real**: uma falha é
gravada como falha e quem reprova é o gerador/portão — o emissor não converte
falha em sucesso. Saída `0` grava; `1` entrada não sustenta a evidência;
`2` ambiente (matriz/diretório) ilegível.

Depois, `setup_evidence.py` compõe `evidencias-<versao>.json` a partir desses
relatórios medindo o sha256 dos pacotes no staging encenado.

## Estado da implementação

O módulo do gate, o `setup_manifest.py`, o `stage_setup_artifacts.py`, a
geração de evidências (`setup_evidence.py`) e o emissor de relatórios
(`setup_evidence_report.py`) estão entregues com testes. O `release.yml`
executa, para versões `>= 0.6.0`, staging dos pacotes → geração de
`release-setup/evidencias-<versao>.json` a partir de `evidencias-brutos/` →
manifesto → gate, nessa ordem, antes da publicação. Um teste de fiação lê o
próprio workflow e reprova passo ausente, caminho divergente do consumido pelo
manifesto, ordem trocada e falha engolida.
O que **não** está entregue é a evidência física (assinatura Windows/Apple,
instalação em máquina limpa e upgrade real em cada plataforma): sem esses
relatórios o gerador reprova e a 0.6.0 não publica — por desenho. Nenhuma tag
ou publicação é autorizada por este documento.
