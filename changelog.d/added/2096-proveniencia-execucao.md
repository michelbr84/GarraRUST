- **Proveniencia de execucao das evidencias do Garra Setup (#2096).** Toda
  evidencia do portao de release passa a carregar `proveniencia_execucao`, alem
  da proveniencia do artefato: `origem: actions` com `run_id`, `run_attempt`,
  `job`, `workflow_ref` e `runner` quando o relatorio e emitido no GitHub Actions
  (o emissor recusa se `GITHUB_SHA` difere do `--commit`), ou `origem: manual`
  com `operador` e `maquina` fora dele. O gerador (`setup_evidence.py`) e o
  portao (`setup_gate.py`) reprovam evidencia sem o bloco
  (`EVIDENCIA_SEM_PROVENIENCIA`) ou com bloco invalido
  (`EVIDENCIA_PROVENIENCIA_INVALIDA`), inclusive de outro commit. O campo e
  declarado pelo proprio relatorio; o ref `evidencias/setup` continua sendo a
  raiz de confianca.
