# Disponibilidade de infraestrutura no CI (macOS gate)

Decisao permanente do proprietario, 2026-12-09 (#2158), completada em 2026-12-10. Vale para este
repositorio e e o padrao dos demais projetos do proprietario. Excecoes so por decisao do proprietario.

> **Estado em 2026-12-10: o macOS nao bloqueia merges comuns.** O proprietario decidiu que nenhum
> merge pode depender do computador local dele, e o gate obrigatorio nao tem gatilho nativo simples e
> seguro (secao 8). Os jobs macOS continuam rodando em todo PR e push; nenhum check macOS e
> obrigatorio em `main` ou `maint/**`; os demais 15 checks obrigatorios continuam. O `macOS gate`
> passa a ser **informativo**: classifica e registra o que aconteceu, mas nao e exigido.

## 1. O principio

- Falha real de codigo ou de seguranca bloqueia o merge e tem de ser corrigida.
- Indisponibilidade **comprovada** de infraestrutura (falta de runner do GitHub Actions)
  gera uma observacao, nao um bloqueio indefinido.
- Resultado nao executado nunca e apresentado como aprovado.
- CI cancelado porque o de um commit posterior da mesma branch o substituiu **comprovadamente**
  nao gera alarme falso de regressao.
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
| `SUPERSEDED` | push em `main`/`maint/**` cujo CI foi cancelado porque o de um commit posterior da mesma branch o substituiu (provas abaixo) | nao e alarme de regressao; nao e aprovacao |

**Prova de falta de runner** (as tres condicoes juntas): conclusao `cancelled`; o job nunca
rodou (sem runner, sem steps); e a anotacao do GitHub
`The job was not acquired by Runner of type hosted even after multiple attempts`.
Sem as tres, o cancelamento e `NOT_TESTED`, nao infraestrutura.

**Prova de substituicao** (`SUPERSEDED`, todas juntas). O `CI` de push em `main`/`maint/**` usa o grupo
de concorrencia `CI-refs/heads/<branch>` sem cancelar o run em andamento; o GitHub cancela o run
que espera na fila quando o de um commit posterior entra no grupo. Esse run cancelado nao tem
jobs nem anotacoes, entao a prova e:

1. o run e de `push` em `main`/`maint/**` e terminou `cancelled` (head de PR nunca e `SUPERSEDED`);
2. existe commit posterior na mesma branch: o commit nao e o topo dela, e o topo descende dele;
3. a execucao foi substituida de fato: o run de um commit posterior (mesmo workflow, `push`, mesma
   branch, isto e, o mesmo grupo) entrou ate 120 s antes do cancelamento e o run cancelado nao
   tinha jobs; ou os jobs cancelados tem a anotacao do GitHub `higher priority waiting request`;
4. esse commit posterior tem o proprio run do `CI` (o check registra o run e o commit);
5. nenhum job do run cancelado falhou de verdade, em nenhuma tentativa: com falha real o
   resultado continua `failure`.

Falta uma prova, o cancelamento e `NOT_TESTED` (por exemplo, cancelamento manual sem run novo no
momento). O topo da branch nunca e `SUPERSEDED`: o CI dele continua monitorado normalmente.

## 3. O gate

`.github/workflows/ci-infra-gate.yml` publica o check **`macOS gate`**, informativo desde
2026-12-10 (nao obrigatorio; secao 8). Na tabela abaixo, "bloqueia" vale para o proprio check, nao
para o merge. Ele avalia os jobs macOS do
workflow `CI` (`Unit tests`, `Test` e `Orphan-process guards`, todos `macos-latest`):

| Situacao dos jobs macOS | `macOS gate` |
|---|---|
| todos aprovados | `success` |
| algum falhou de verdade | `failure` (`CODE_FAILURE`) |
| algum cancelado sem prova de falta de runner | `failure` (`NOT_TESTED`) |
| `Unit tests (macos-latest)` ausente do run | `failure` (`CONFIGURATION_FAILURE`) |
| run de push cancelado na fila, com a prova de substituicao | **`cancelled`** (`SUPERSEDED`): macOS **nao validado** neste commit |
| run cancelado antes de criar os jobs, sem a prova | `failure` (`NOT_TESTED`) |
| ainda rodando ou na fila | em andamento (bloqueia ate decidir) |
| sem runner, tentativa 1 ou 2 | em andamento; o gate pede nova tentativa |
| sem runner depois da tentativa 3 | **`neutral`**: macOS **nao validado**; o PR recebe uma observacao |

A avaliacao e uma varredura a cada 10 minutos: PRs abertos para `main`/`maint/**` e os commits
recentes dessas branches (8 da `main`, 3 de cada `maint/*`) cujo gate ainda nao esta concluido, ou foi
concluido sobre outra execucao do CI (cada check guarda o run e a tentativa avaliados; um rerun reabre). Depois
que o CI termina, o check aparece em ate uns 10 minutos (o agendamento do GitHub pode atrasar).

`neutral` satisfaz o check obrigatorio, mas nao e `success`: o titulo diz "macOS NAO validado" e
o job cancelado continua `cancelled`. Os outros 15 checks obrigatorios continuam valendo.

`SUPERSEDED` fica `cancelled`, nunca `success` nem `neutral`: o macOS nao foi testado naquele
commit. O texto do check lista as provas (run cancelado, horarios, run e commit que o
substituiram). O vigia de regressao do `main` nao abre issue nem pausa o auto-merge por um
`SUPERSEDED`; ele segue avaliando o commit posterior, que tem o proprio CI.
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
- Antes de pedir, o gate confere de novo o head do PR. Se o PR recebeu push durante a varredura,
  nada e reexecutado: os runs de um PR dividem o grupo de concorrencia, e a nova tentativa do
  commit antigo cancelaria o CI do head atual (aconteceu na #2441, em 2026-12-29).
  Sem macOS validado, o check do commit antigo termina `cancelled`, nunca `success` nem `neutral`.
- Jobs Windows/Linux sem runner tambem ganham as novas tentativas. Eles **continuam
  obrigatorios**: a tentativa so evita que o PR fique parado esperando alguem reexecutar.
- Auditoria: cada decisao fica no log do run do `CI infra gate`, no resumo do run e no texto do
  proprio check `macOS gate` (job, classe, evidencia, tentativa, acao).

## 5. Por que um workflow, e nao a App dos agentes

A App `garrarust-dev-agents` continua com Actions **somente leitura**: ela nao reexecuta jobs,
nao desabilita workflows e nao apaga logs. Quem reexecuta e o `GITHUB_TOKEN` deste workflow, que:

- roda sempre a versao da branch padrao (`schedule` a cada 10 minutos, `workflow_dispatch` e
  `repository_dispatch` do tipo `macos-gate`, secao 5.1); um PR
  nao muda este codigo antes do merge, e a App nao tem permissao `workflows`. Nao usa `workflow_run`
  nem `pull_request_target`, que a politica dos secrets de assinatura proibe;
- tem a logica inline no YAML, e nao em `scripts/`, para que nenhum PR de agente mude o que roda
  com estas permissoes;
- nao faz checkout nem roda codigo de PR; dado do evento entra por `env:`;
- e de escopo do repositorio e expira com o job;
- so faz tres escritas: rerun de job, o check `macOS gate` e o comentario de observacao (um teste
  em `scripts/ci/tests/test_ci_infra_gate.py` garante que nao ha outra).

Assim nao foi preciso dar escrita em Actions ao emissor de tokens (`garra-tokend`) nem a App.

### 5.1 Disparo local da varredura

O GitHub nao executa o `schedule` deste repositorio (nenhuma execucao agendada do gate desde o
merge, 2026-12-09). A varredura passa a ser disparada por um timer local, sem ampliar permissao
nenhuma:

- Evento `repository_dispatch` do tipo `macos-gate`. Ele exige `Contents: write`, que a App ja
  tem; `workflow_dispatch` exigiria `Actions: write`, que a App nao tem e nao recebe (decisao do
  proprietario, 2026-12-10). `Actions: write` alcancaria tambem cancelar execucoes, apagar logs e
  desabilitar workflows; o `repository_dispatch` nao da nenhum desses poderes.
- O GitHub roda sempre o arquivo da branch padrao; o workflow ignora o `client_payload`, entao o
  evento nao leva parametro. Um teste garante que so o tipo `macos-gate` dispara o gate e que nada
  do evento chega ao script.
- Quem envia e o `garra-tokend`, numa operacao fixa (repositorio e tipo vem da politica do root;
  o token de escrita nao sai do processo do emissor). O timer roda como usuario Linux proprio, com
  teto de leitura; ele so pede a operacao, confere o run criado (workflow, branch `main`, SHA do
  topo da `main`) e registra auditoria. Uma varredura ativa adia o proximo disparo.
- Qualquer identidade com `Contents: write` tambem consegue enviar esse evento. Isso nao altera o
  resultado: o gate le os registros do GitHub com o codigo da `main`, e o grupo de concorrencia
  impede varreduras em paralelo.
- Limite: com a maquina local desligada, nada dispara a varredura (o `schedule` continua no arquivo
  para quando o GitHub voltar a executa-lo). O primeiro ciclo depois da volta varre todos os PRs
  abertos. O check obrigatorio `Unit tests (macos-latest)` so e trocado pelo `macOS gate` depois
  de varios ciclos automaticos reais comprovados.

## 6. Releases multiplataforma

**Merge e release tem criterios separados** (decisao do proprietario, 2026-12-10). A lista de checks
obrigatorios da branch rege o merge; a trava de release (`scripts/release/verify_commit.py`, job
`verify-release-commit` da `release.yml` e da `deploy.yml`) tem criterios proprios e confere o SHA
exato da tag:

- exige os checks obrigatorios da branch **e** a lista propria `RELEASE_CHECKS` (formato, clippy,
  testes Linux e Windows, Security Gate, gitleaks, cargo-deny, auditoria). Tirar um check da regra da
  branch nao o tira da release;
- classifica os jobs macOS do CI no proprio commit (`Unit tests`, `Test` e `Orphan-process guards`):

  | Classe | Release |
  |---|---|
  | `PASS` | publica |
  | `INFRASTRUCTURE_UNAVAILABLE` (cancelado, nunca rodou, anotacao "not acquired by Runner") | publica, com a observacao "macOS runtime validation is pending..." nas notas e no resumo do job |
  | `CODE_FAILURE` (`failure`, `timed_out`) | recusa: corrigir antes de publicar |
  | `SECURITY_FAILURE` (check de seguranca reprovado) | recusa |
  | `CONFIGURATION_FAILURE` (job ausente, conclusao inesperada) | recusa: investigar e corrigir |
  | `NOT_TESTED` (cancelado sem prova de falta de runner) | recusa: reexecutar o CI do commit |
  | `PENDING` (na fila ou rodando) | espera ate o prazo da trava; depois recusa |

  Vale o resultado mais recente de cada job: uma reexecucao aprovada depois da falta de runner e
  `PASS`. Teste nao executado nunca conta como aprovado;
- testes em `scripts/release/tests/test_verify_commit.py` rodam a trava de ponta a ponta com regras de
  branch **sem** nenhum job macOS e provam que uma falha macOS real, um cancelamento sem prova, um job
  ausente ou pendente e um check de seguranca reprovado nao viram release.

Demais travas, sem mudanca: environment `release`, assinatura, checksums, attestations, protecao de
tags, compatibilidade do atualizador e rollback.

- A release valida o SHA exato publicado. Um `macOS gate` `SUPERSEDED` e `cancelled` e a trava o
  recusa: um commit posterior aprovado nao substitui a validacao do commit distribuido. Para publicar
  esse SHA, o CI dele roda de novo (rerun).
- Builds macOS (CLI Intel e ARM, `.dmg`) sao best-effort desde 2026-12-10: sem runner macOS, as demais
  plataformas saem e o asset macOS falta (aviso no job), nunca um artefato antigo.
- Um artefato macOS so e publicado se foi compilado a partir do commit aprovado e passou pelas
  verificacoes de assinatura e integridade aplicaveis. Nenhum artefato antigo e publicado como da
  versao nova.

## 7. Como verificar

```bash
python3 -m pytest scripts/ci/tests/test_ci_infra_gate.py -q        # classes, tentativas, escritas
gh api repos/michelbr84/GarraRUST/commits/<sha>/check-runs \
  -f check_name='macOS gate' --method GET --jq '.check_runs[] | {status, conclusion, title: .output.title}'
gh run list -R michelbr84/GarraRUST --workflow ci-infra-gate.yml --limit 5
```

`workflow_dispatch` com `sha` (40 caracteres) reavalia um commit especifico, por exemplo o
commit de uma tag de release cujo CI terminou antes de o gate existir.

## 8. macOS nao bloqueante e reacao nativa a regressao (2026-12-10)

Decisao do proprietario: "Nao aceito que o auto-merge dos meus projetos dependa de meu computador
pessoal permanecer ligado" e, sem solucao simples, segura e confiavel para o gate obrigatorio,
"torne a validacao macOS nao bloqueante para merges comuns".

**Alternativas nativas investigadas** para manter um gate macOS obrigatorio:

| Opcao | Por que nao |
|---|---|
| `schedule` do proprio gate | o GitHub nao o executou nenhuma vez neste repositorio |
| `workflow_run`, `pull_request_target` | proibidos pela politica dos secrets de assinatura (contexto privilegiado) |
| job no `CI` que espera (`needs`) os jobs macOS | com o macOS na fila sem runner, ele espera junto: o PR fica bloqueado por horas |
| job no `CI` que consulta os jobs macOS ate um prazo | prende um runner Ubuntu por ate ~2 h em cada run (pior justamente com o Actions ocupado), nao consegue reexecutar job do proprio run em andamento e precisa de `checks: write` em evento de PR |
| timer local + `repository_dispatch` (secao 5.1) | funciona, mas depende da maquina local ligada: fica so como auxiliar |

**O que vale agora:**

- Rulesets de `main` e `maint/**`: `Unit tests (macos-latest)` saiu da lista obrigatoria (o `macOS
  gate` nunca entrou). Os outros 15 checks obrigatorios, fixados no GitHub Actions, continuam; zero
  aprovacoes humanas e auto-merge continuam.
- Os jobs macOS continuam rodando em todo PR e push; o resultado de cada um fica registrado no
  proprio run e, quando a varredura roda, no check `macOS gate` (classe, evidencia, observacao no PR
  quando o macOS nao foi validado). Teste nao executado continua `neutral`/`cancelled`, nunca
  `success`.
- **Limitacao, dita com todas as letras:** uma falha real de macOS num PR nao e bloqueada
  nativamente, porque um check opcional nao impede o merge. O PR mostra o check vermelho, mas o
  auto-merge segue.
- **Reacao nativa** (`regression-watch`, job do `CI`): roda so no push para `main`/`maint/**`, depois de
  todos os jobs. Falha real em qualquer job, macOS incluido, abre uma issue `regression` (ou comenta
  na aberta da branch, ou na do vigia local); o primeiro push com todos os jobs verdes a fecha.
  `cancelled` (falta de runner, substituicao) nao e regressao. Nao depende da maquina local. A
  correcao entra por PR, nunca por push direto.
- **Auxiliares locais** (com a maquina ligada): o timer `garra-gate-dispatch` dispara a varredura
  do gate a cada 10 minutos (reexecuta job sem runner ate 2 vezes, publica o `macOS gate` e as
  observacoes), e o vigia `main_guard` pausa o auto-merge quando um check obrigatorio quebra a `main`.
  Desligados, nada deixa de ser mesclado; so as observacoes e as novas tentativas esperam.
- Releases nao mudam (secao 6): a publicacao continua exigindo o CI do SHA exato e as demais travas.

