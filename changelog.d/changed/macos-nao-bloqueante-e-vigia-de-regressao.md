- **O macOS deixa de bloquear merges comuns, e regressao na `main` abre issue sozinha.**
  Nenhum merge pode depender do computador local do proprietario, e nao ha gatilho nativo simples e
  seguro para um gate macOS obrigatorio (o GitHub nao executa o `schedule` deste repositorio;
  `workflow_run` e `pull_request_target` sao proibidos). `Unit tests (macos-latest)` saiu dos checks
  obrigatorios de `main` e `maint/**`; os jobs macOS continuam rodando e o `macOS gate` fica
  informativo. Novo job `regression-watch` no CI: no push para `main`/`maint/**`, falha real em
  qualquer job abre (ou atualiza) uma issue `regression`, e o primeiro push todo verde a fecha;
  cancelamento por falta de runner ou por substituicao nao e regressao. Limite: falha real de macOS
  num PR nao e bloqueada, so reportada. Politica:
  `docs/ci/disponibilidade-de-infraestrutura.md`, secao 8.
