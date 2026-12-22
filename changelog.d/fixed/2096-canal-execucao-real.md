- **Canal prometido exige comunicação real, não simulada.** O plano 0368 §9 promete "comunicação
  real pelos caminhos anunciados; fixtures da UI não substituem integração externa", mas o portão
  contava qualquer item presente numa lista `cobertura`: um ensaio simulado de WhatsApp cobria a
  promessa do mesmo jeito que uma conversa real. Agora a evidência de `canais` declara
  `"execucao": "real"|"simulado"`; evidência sem o campo reprova como
  `EVIDENCIA_NATUREZA_AUSENTE`, valor inventado reprova como `EVIDENCIA_NATUREZA_INVALIDA` e
  item coberto só por execução simulada reprova como `PROMESSA_SO_SIMULADA`, nomeando o canal.
  O gerador (`setup_evidence.py`) recusa relatório de `canais` sem a declaração e o emissor
  (`setup_evidence_report.py`) ganhou `--execucao` para gravar a natureza junto do teste.
