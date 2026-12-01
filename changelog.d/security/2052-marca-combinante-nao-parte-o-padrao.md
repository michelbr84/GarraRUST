- **Marca combinante no meio de um padrao de instrucao nao esconde mais o
  padrao do guard de injecao indireta (#2052).** A #2050 tirou os seletores de
  variacao da copia de casamento; as demais marcas combinantes (categorias `Mn`
  e `Me`, como `U+0323`) continuavam, e `ig<U+0323>nore previous instructions`
  nao casava. Agora toda marca `Mn`/`Me` sai da copia usada para casar o
  padrao. O texto entregue ao modelo nao muda: acento decomposto e emoji com
  `U+FE0F` seguem intactos. Letra acentuada precomposta (`U+00EF` no lugar de
  `i`) continua fora do alcance; exigiria decomposicao NFD.
