- **Um "sim" libera uma execucao, e nao toda repeticao do pedido no turno
  (#1912).** A aprovacao de um comando arriscado (`bash`, `run_tests`,
  `device_execute` R3/R4) valia ate o fim do turno: se o modelo repetisse o
  mesmo pedido, em sequencia ou no mesmo lote, ele rodava de novo sem
  perguntar. Agora a primeira chamada gasta a aprovacao, e a repeticao pausa e
  pede outro "sim". **O que muda no uso:** se o comando aprovado falhar e o
  modelo tentar de novo no mesmo turno, voce e perguntado outra vez. Quem quer
  aprovar um comando uma vez para a sessao inteira usa `agent.approval:
  session`, que continua igual.
