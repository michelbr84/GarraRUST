# Disponibilidade de infraestrutura no CI (macOS gate)

Decisao permanente do proprietario, 2026-12-09 (#2158). Vale para este repositorio e e o
padrao dos demais projetos do proprietario. Excecoes so por decisao do proprietario.

## 1. O principio

- Falha real de codigo ou de seguranca bloqueia o merge e tem de ser corrigida.
- Indisponibilidade **comprovada** de infraestrutura (falta de runner do GitHub Actions)
  gera uma observacao, nao um bloqueio indefinido.
- Resultado nao executado nunca e apresentado como aprovado.
- Merge nao e release: a publicacao continua com as proprias travas (secao 6).

## 2. Classes de resultado

| Classe | Quando | Efeito no merge |
|---|---|---|
| `PASS` | o job rodou e passou | libera |
| `CODE_FAILURE` | o job rodou e falhou (`failure`, `timed_out`) | bloqueia |
| `SECURITY_FAILURE` | falha de check de seguranca (gitleaks, cargo-deny, CodeQL, auditoria) | bloqueia (checks obrigatorios proprios) |
| `INFRASTRUCTURE_UNAVAILABLE` | o job nunca rodou e o GitHub registrou que nenhum runner o aceitou | ate 2 novas tentativas; depois, observacao |
| `NOT_TESTED` | o job nao rodou e a causa nao e falta de runner comprovada (cancelamento manual, concorrencia) | bloqueia no macOS gate |
| `CONFIGURATION_FAILURE` | o job esperado nao existe no run, ou o gate nao conseguiu agir | bloqueia |

**Prova de falta de runner** (as tres condicoes juntas): conclusao `cancelled`; o job nunca
rodou (sem runner, sem steps); e a anotacao do GitHub
`The job was not acquired by Runner of type hosted even after multiple attempts`.
Sem as tres, o cancelamento e `NOT_TESTED`, nao infraestrutura.

## 3. O gate

`.github/workflows/ci-infra-gate.yml` publica o check obrigatorio **`macOS gate`**, que substitui
`Unit tests (macos-latest)` nas rulesets de `main` e `maint/**`. Ele avalia os jobs macOS do
workflow `CI` (`Unit tests`, `Test` e `Orphan-process guards`, todos `macos-latest`):

| Situacao dos jobs macOS | `macOS gate` |
|---|---|
| todos aprovados | `success` |
| algum falhou de verdade | `failure` (`CODE_FAILURE`) |
| algum cancelado sem prova de falta de runner | `failure` (`NOT_TESTED`) |
| `Unit tests (macos-latest)` ausente do run | `failure` (`CONFIGURATION_FAILURE`) |
| ainda rodando ou na fila | em andamento (bloqueia ate decidir) |
| sem runner, tentativa 1 ou 2 | em andamento; o gate pede nova tentativa |
| sem runner depois da tentativa 3 | **`neutral`**: macOS **nao validado**; o PR recebe uma observacao |

A avaliacao e uma varredura a cada 10 minutos: PRs abertos para `main`/`maint/**` e os commits
recentes dessas branches (8 da `main`, 3 de cada `maint/*`) cujo gate ainda nao esta concluido, ou foi
concluido sobre outra execucao do CI (cada check guarda o run e a tentativa avaliados; um rerun reabre). Depois
que o CI termina, o check aparece em ate uns 10 minutos (o agendamento do GitHub pode atrasar).

`neutral` satisfaz o check obrigatorio, mas nao e `success`: o titulo diz "macOS NAO validado" e
o job cancelado continua `cancelled`. Os outros 15 checks obrigatorios continuam valendo.
Os testes macOS seguem rodando sempre que houver capacidade: no proximo push do PR e no CI da
branch depois do merge (o vigia de regressao do `main` olha esse resultado).

Os jobs macOS de outros workflows (`Desktop Installer`, `Node runtime bundle`) nunca foram
obrigatorios e continuam informativos.

## 4. Novas tentativas

- So para job cancelado com a prova da secao 2. Falha real nunca e reexecutada.
- No maximo 2 novas tentativas por run (o run vai ate a tentativa 3) e 5 pedidos por execucao
  do gate.
- Se todos os jobs com problema no run sao falta de runner, o gate pede
  `rerun-failed-jobs`. Se o run tem tambem falha real, so um job sem runner volta para a fila
  (o macOS obrigatorio primeiro) e a falha real fica como esta.
- Jobs Windows/Linux sem runner tambem ganham as novas tentativas. Eles **continuam
  obrigatorios**: a tentativa so evita que o PR fique parado esperando alguem reexecutar.
- Auditoria: cada decisao fica no log do run do `CI infra gate`, no resumo do run e no texto do
  proprio check `macOS gate` (job, classe, evidencia, tentativa, acao).

## 5. Por que um workflow, e nao a App dos agentes

A App `garrarust-dev-agents` continua com Actions **somente leitura**: ela nao reexecuta jobs,
nao desabilita workflows e nao apaga logs. Quem reexecuta e o `GITHUB_TOKEN` deste workflow, que:

- roda sempre a versao da branch padrao (`schedule` a cada 10 minutos e `workflow_dispatch`); um PR
  nao muda este codigo antes do merge, e a App nao tem permissao `workflows`. Nao usa `workflow_run`
  nem `pull_request_target`, que a politica dos secrets de assinatura proibe;
- tem a logica inline no YAML, e nao em `scripts/`, para que nenhum PR de agente mude o que roda
  com estas permissoes;
- nao faz checkout nem roda codigo de PR; dado do evento entra por `env:`;
- e de escopo do repositorio e expira com o job;
- so faz tres escritas: rerun de job, o check `macOS gate` e o comentario de observacao (um teste
  em `scripts/ci/tests/test_ci_infra_gate.py` garante que nao ha outra).

Assim nao foi preciso dar escrita em Actions ao emissor de tokens (`garra-tokend`) nem a App, e o
mecanismo nao depende da maquina local estar ligada.

## 6. Releases multiplataforma

- A `release.yml` mantem todas as travas: `verify-release-commit` (que aceita `success`,
  `neutral` e `skipped` dos checks obrigatorios, entao um `macOS gate` `neutral` nao impede a
  release), environment `release`, assinatura, checksums, protecao de tags, compatibilidade do
  atualizador e rollback.
- Limite atual, registrado em #2158: o job `Create Release` ainda exige `build-macos-x86_64`
  (runner `macos-15-intel`) com sucesso. Os builds macOS ARM64 e o `.dmg` ja sao opcionais.
  Uma falta prolongada de runner Intel atrasa a publicacao. A saida e uma mudanca na
  `release.yml`, feita por PR pelo fluxo de workflows do proprietario, sem tocar nas travas
  acima.
- Um artefato macOS so e publicado se foi compilado a partir do commit aprovado e passou pelas
  verificacoes de assinatura e integridade aplicaveis. Nenhum artefato antigo e publicado como da
  versao nova.
- Sem teste de execucao no macOS, as notas da release dizem isso com todas as letras; nunca que
  os testes macOS passaram.

## 7. Como verificar

```bash
python3 -m pytest scripts/ci/tests/test_ci_infra_gate.py -q        # classes, tentativas, escritas
gh api repos/michelbr84/GarraRUST/commits/<sha>/check-runs \
  -f check_name='macOS gate' --method GET --jq '.check_runs[] | {status, conclusion, title: .output.title}'
gh run list -R michelbr84/GarraRUST --workflow ci-infra-gate.yml --limit 5
```

`workflow_dispatch` com `sha` (40 caracteres) reavalia um commit especifico, por exemplo o
commit de uma tag de release cujo CI terminou antes de o gate existir.
