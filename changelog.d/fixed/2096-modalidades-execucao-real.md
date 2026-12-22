- **Modalidade local/online/cloud declara a natureza da execução e Cloud não fecha com mock.**
  O plano 0368 §4 é explícito: "link ou mock não fecha #2090". Até aqui a evidência de
  `modalidades` contava só por listar `cobertura`: um ensaio simulado cobria `cloud` do
  mesmo jeito que uma conexão real. Agora a evidência de `modalidades` declara
  `"execucao": "real"|"simulado"` (sem o campo reprova como `EVIDENCIA_NATUREZA_AUSENTE`),
  valor fora do vocabulário reprova (`EVIDENCIA_NATUREZA_INVALIDA`) e `cloud` coberto
  apenas por execução simulada reprova como `PROMESSA_SO_SIMULADA`, nomeando o item.
  `local` e `online` seguem cobertos pela execução simulada declarada. O gerador
  (`setup_evidence.py`) e o emissor (`setup_evidence_report.py --execucao`) recusam a
  ausência antes de gravar, como já faziam para `canais`.
