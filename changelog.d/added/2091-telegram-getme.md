- **Token do bot do Telegram validado por `getMe` real (#2091, S08).** O contrato de canais do
  Setup já decidia o que a resposta prova; faltava a chamada. O core ganhou `pedido_get_me`
  (recusa token malformado antes de qualquer rede), o trait `TransporteTelegram` e
  `verificar_bot`, que só aceita a resposta do **mesmo** bot que o token declara. A casca
  implementa o transporte com `reqwest` (timeout de 15 s) atrás do comando
  `setup_canais_verificar_telegram`, e a mensagem de falha é fixa por classe (timeout, conexão,
  resto) para nunca carregar a URL — que contém o token. `PedidoGetMe` redige o `Debug`.
