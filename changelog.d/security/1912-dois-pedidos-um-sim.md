- **Se duas mensagens processadas ao mesmo tempo deixam dois pedidos de
  aprovacao diferentes na conversa, um "sim" nao aprova nenhum (#1912).** Duas mensagens processadas ao mesmo tempo podiam
  pausar em comandos diferentes, e o segundo pedido trocava o primeiro em
  silencio: o "sim" dado a um executava o outro. Agora esse "sim" nao libera
  nada e encerra os dois; a ferramenta so roda depois de perguntar de novo. O mesmo pedido
  repetido continua aprovavel com um "sim".
