- **Falta de runner macOS deixa de travar merge por tempo indefinido; falha real no macOS continua bloqueando (#2158).**
  O check obrigatorio `Unit tests (macos-latest)` da lugar ao `macOS gate`
  (`.github/workflows/ci-infra-gate.yml`): `success` com os jobs macOS do CI aprovados,
  `failure` com falha real ou cancelamento sem prova, e `neutral` (macOS nao validado, com
  observacao no PR) so quando o GitHub registra que nenhum runner aceitou o job, depois de
  2 novas tentativas automaticas. O gate roda por varredura agendada, disparada tambem por um
  timer local via `repository_dispatch` do tipo `macos-gate` (sem ampliar permissao da App e sem
  `workflow_run`, que a politica dos secrets de assinatura proibe) e reavalia o commit quando o CI e reexecutado. Nada nao
  executado aparece como aprovado. Commit de `main`/`maint/**` cujo CI na fila foi
  substituido pelo de um commit posterior fica `SUPERSEDED` (`cancelled`, com as provas no check), e
  nao alarme falso de regressao; a release continua exigindo o CI do SHA exato. Politica:
  `docs/ci/disponibilidade-de-infraestrutura.md`.
