- **Um "sim" enviado antes de o pedido aparecer nao o aprova mais (#1912).** No chat web,
  no desktop, no Telegram e no WhatsApp vinculado, a mensagem que chega durante um turno
  espera na fila. Se o turno terminava pedindo confirmacao, um "ok" que ja estava na fila
  aprovava um comando que a pessoa ainda nao tinha lido. Agora ele encerra o pedido, e a
  ferramenta pergunta de novo. Vale tambem para mensagens entregues no mesmo webhook do
  LINE.
