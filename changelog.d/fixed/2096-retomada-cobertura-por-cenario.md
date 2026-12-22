- **O portão do Setup cobra cobertura de `retomada` por cenário.** A v0.6.0 promete reinício,
  reboot, cancelamento e recuperação (plano 0368 §9), mas o portão só exigia que existisse uma
  evidência do tipo `retomada` com status `success`: prometer um cenário fora da cobertura, ou
  emitir a evidência sem lista de cobertura, passava igual. Agora promessa omitida ou vazia
  reprova como `PROMESSA_AUSENTE`, cenário prometido sem cobertura reprova como
  `PROMESSA_NAO_COBERTA`, o manifesto exige a promessa de `retomada` e a coleta/emissão recusam
  evidência de `retomada` sem `cobertura`. `release-setup/promessas-v0.6.0.json` declara os quatro
  cenários; encurtar a lista reduz a promessa e exige decisão registrada do dono.
