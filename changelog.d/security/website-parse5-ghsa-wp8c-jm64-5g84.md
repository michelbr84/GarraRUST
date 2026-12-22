- **Site de docs: `parse5` 7.3.0 -> 8.1.1 por advisory de negacao de servico (GHSA-wp8c-jm64-5g84, alta).**
  Docusaurus e o plugin de busca ainda pedem `parse5@^7`, faixa sem versao
  corrigida, entao o Dependabot nao conseguia atualizar; a correcao entra como
  `override` em `website/package.json`. Como o `parse5` 8 e so ESM e o `cheerio`
  o carrega por `require`, o Node minimo do site sobe de 20.0 para 20.19.
  Afeta so o build da documentacao, nenhum binario do Garra.
