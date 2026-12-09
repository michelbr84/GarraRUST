- **Falta de runner macOS deixa de travar merge por tempo indefinido; falha real no macOS continua bloqueando (#2158).**
  O check obrigatorio `Unit tests (macos-latest)` da lugar ao `macOS gate`
  (`.github/workflows/ci-infra-gate.yml`): `success` com os jobs macOS do CI aprovados,
  `failure` com falha real ou cancelamento sem prova, e `neutral` (macOS nao validado, com
  observacao no PR) so quando o GitHub registra que nenhum runner aceitou o job, depois de
  2 novas tentativas automaticas. Nada nao executado aparece como aprovado. Politica:
  `docs/ci/disponibilidade-de-infraestrutura.md`.
