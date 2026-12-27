- **O pedido de confirmacao do `bash` mostra o comando sem disfarce (#1912).** O
  comando saia cru: um caractere invisivel ou que inverte a ordem do texto escondia
  parte dele, e tres crases fechavam o bloco e deixavam o resto passar por fala da
  ferramenta. Agora isso aparece como `\uXXXX`, com um aviso. Comando comum continua
  igual, e o que a aprovacao cobre nao mudou. A linha do diretorio no pedido do
  `run_tests` recebe o mesmo tratamento: antes, dois diretorios podiam aparecer iguais.
