- **O preparo da atualizacao e uma operacao so, com recusa sem efeito (#2085).**
  `preparar_atualizacao` retoma o checkpoint, herda o que a instalacao anterior
  prova e reconcilia com o disco — devolvendo etapas herdadas e divergencias
  para a interface explicar o que aproveitou e o que mudou. A versao observada e
  registrada depois da reconciliacao, para o aviso de binario novo nao ser
  apagado pelo proprio registro. Checkpoint de outra intencao, escolhas
  invalidas e instalacao ausente recusam sem tocar no disco: quem grava o
  checkpoint devolvido e a casca, com troca atomica.
