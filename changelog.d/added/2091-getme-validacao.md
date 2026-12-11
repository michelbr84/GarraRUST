- **Garra Setup: resultado do `getMe` chega à tela como código, não como corpo
  do Telegram (#2091).** `canais_vista::validacao_de_telegram` traduz status e
  corpo já lidos pelo transporte para `{ok, bot?, falha?}`, reaproveitando
  `verificar_get_me` — o id do token continua amarrando a resposta ao bot
  digitado. Token recusado, resposta de outro bot, `200` com HTML e servidor
  viram `token_invalido`, `outro_bot`, `resposta_invalida` e `servidor`; a
  descrição do Telegram nunca entra no payload da webview.
