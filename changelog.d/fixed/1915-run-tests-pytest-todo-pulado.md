- **`run_tests` nao chama de sucesso uma suite `pytest` toda pulada (#1915).** O
  `pytest` sai com codigo 0 quando todo teste selecionado esta em `skip`, e a
  ferramenta devolvia isso como sucesso. Agora e erro, como ja era no `cargo`, e
  a suite `pytest` tambem traz no topo a linha `Tests executed: N`. Quando a
  contagem nao e legivel (saida colorida, plugin que troca o relatorio), vale o
  codigo de saida, como antes.
