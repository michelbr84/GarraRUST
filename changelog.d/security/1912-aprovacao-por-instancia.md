- **O "sim" dito a um bot nao aprova mais o pedido de outro bot do mesmo canal
  (#1912).** Com duas entradas do mesmo tipo em `channels` (dois bots do
  Telegram, dois numeros do WhatsApp), a mesma pessoa cai na mesma sessao nas
  duas, e o registro de pedidos pendentes so olhava canal, sessao e remetente:
  um "ok" respondendo ao bot B executava o comando que o bot A tinha pausado. O
  escopo de aprovacao passa a levar o nome da entrada que recebeu a mensagem,
  tanto no pedido pendente quanto no que `agent.approval: session` lembra. Quem
  tem uma entrada por canal nao ve diferenca.
