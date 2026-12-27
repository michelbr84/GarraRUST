- **O pedido de confirmacao do `run_tests` mostra o comando sem ambiguidade (#2416).**
  O comando sai como lista JSON de argumentos, so em ASCII visivel: antes, `a b` e
  os dois argumentos `a` e `b` apareciam iguais, assim como `?` e uma crase. O que
  a aprovacao cobre nao mudou.
