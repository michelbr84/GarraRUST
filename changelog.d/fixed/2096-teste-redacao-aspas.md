- **Teste da redacao entre aspas deixa de reprovar sem vazamento (#2096).** O
  `test_valor_entre_aspas_com_espaco_e_redigido_inteiro` procurava a cauda do
  segredo (`cd`, `y z`, `dois`) no JSON inteiro do relatorio de execucao; como
  o relatorio carrega o caminho do interpretador que rodou o comando, um
  `venv` cujo caminho contenha `cd` (ex.: `.../aacd9a.../venv/bin/python3`)
  reprovava o teste sem que nada tivesse vazado. Os valores passam a ser
  longos e unicos e cada fragmento (inicio e cauda) e procurado em separado: o
  teste continua reprovando quando a redacao deixa a cauda do valor no
  relatorio — reprovado pelo mutante que quebra a aspa no primeiro espaco.
