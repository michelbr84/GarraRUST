- **O gateway avisa quando ha um proxy fora de `GARRAIA_TRUSTED_PROXIES`.** Desde
  a #2383 o limite de tentativas antes do login conta o IP da conexao. Atras de
  proxy reverso ou tunel nao declarado, todos os clientes dividem um balde so e a
  auditoria grava o IP do proxy, e nada dizia isso em execucao. Agora o primeiro
  pedido com `X-Forwarded-For` vindo da propria maquina ou de rede privada gera um
  aviso no log, uma vez por execucao, com o endereco a declarar. Proxy que conecta
  por endereco publico nao gera aviso, porque qualquer cliente pode mandar o
  cabecalho. Nada muda no limite nem no IP escolhido.
