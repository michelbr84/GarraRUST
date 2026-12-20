- **Pareamento do bot do Telegram ganha cancelamento explícito na tela do Setup.**
  Enquanto o código está valendo, o botão *Cancelar pareamento* encerra a espera: o token do
  bot sai da memória na mesma chamada, o intervalo de consulta para e a vista volta como
  `encerrada` com motivo `cancelado` (pt/en/es/fr). O motivo terminal fica guardado na sessão,
  então um código que expirou continua explicando *expirado* mesmo depois que o token foi
  liberado, e uma sessão cancelada não consulta mais o Telegram. O token digitado também sai do
  campo assim que o pareamento abre.
