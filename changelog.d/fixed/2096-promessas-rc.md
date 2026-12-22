- **O corte de RC da v0.6.0 le o contrato de promessas que existe.** O `release.yml` montava o nome
  com a versao do run, entao uma tag `v0.6.0-rc1` pedia `promessas-v0.6.0-rc1.json` e o gerador do
  manifesto abortava antes do portao. O passo passa a apontar para `promessas-v0.6.0.json`, o mesmo
  contrato que o portao compara e o mesmo criterio ja usado na matriz (#2096).
