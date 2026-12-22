- **O portão recusa manifesto que encurta a promessa do contrato.** O manifesto de release repete as
  listas de `release-setup/promessas-v0.6.0.json`, mas o portão só olhava a lista do próprio
  manifesto: declarar `"idiomas": ["en"]` (ou omitir `promessas` por inteiro) passava e a cobertura
  exigida encolhia junto, publicando 0.6.0 sem o escopo prometido pela via mais barata. Agora o
  portão lê a promessa versionada (`--promessas`, padrão `release-setup/promessas-v0.6.0.json`) e
  reprova com `PROMESSA_REDUZIDA` nomeando tipo e itens ausentes; arquivo ausente, ilegível, de
  outro contrato ou com lista vazia reprovam (`PROMESSAS_CONTRATO_AUSENTE`/`_INVALIDA`) em vez de
  desligar a comparação. Item **a mais** no manifesto continua permitido, mas exige a evidência de
  cobertura dele.
