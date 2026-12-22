- **Portão do Setup confere os metadados reais do updater (#2096).** O portão
  aceitava a lista de alvos que o manifesto declarava sem olhar o `latest.json`
  que o app instalado consome: uma entrada sem `signature` (o updater baixa e
  recusa o pacote) ou com `url` vazia passava como alvo coberto. Agora a
  geração do manifesto recusa esse arquivo e o passo do portão no `release.yml`
  recebe `--latest-candidato release/latest.json`, reprovando com
  `UPDATER_METADADOS_INVALIDOS` quando um alvo prometido não tem `signature` e
  `url` verificáveis.
