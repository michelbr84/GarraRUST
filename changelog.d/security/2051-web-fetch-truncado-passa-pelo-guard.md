- **`web_fetch` passa o corpo truncado pelo guard de injecao indireta (#2051).**
  Quando a resposta passava de 1 MiB, a tool devolvia o primeiro 1 MiB num
  `return` que vinha antes do `sanitize_indirect` e do banner de dado nao
  confiavel. Quem serve a pagina escolhe o tamanho dela, entao bastava um corpo
  grande para o trecho chegar cru ao modelo: sem remocao de invisiveis e bidi,
  sem deteccao de padrao de instrucao e sem banner. Agora o corte so decide
  quanto do corpo o guard recebe; o guard roda sempre, e o aviso de truncamento
  continua no fim da saida.
