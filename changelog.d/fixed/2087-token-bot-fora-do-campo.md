- **Token de bot recusado pelo Telegram deixa de ficar parado na tela (#2087).** A
  entrada do token e transitoria, mas o campo so era limpo quando o pareamento abria a
  espera: numa recusa (401 do Telegram) ou excecao o segredo continuava no campo, e a
  verificacao do bot nunca o limpava. Agora o pareamento limpa o token em todo caminho de
  saida e a verificacao recusada tambem descarta o valor. Na verificacao aceita o campo
  permanece de proposito, porque o pareamento le o mesmo token logo abaixo.
