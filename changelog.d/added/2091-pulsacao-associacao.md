- **Pulsação da associação do Telegram no Garra Setup (#2091).** Depois de cada consulta ao lote
  `getUpdates`, o contrato de canais decide o que a tela mostra: `/start` certo associa uma única vez
  (repetir o lote não troca de dono), código errado mantém a espera, prazo e tentativas encerram o
  código para a tela pedir outro, e o cursor do lote avança um além do maior `update_id` do lote
  inteiro — updates que não são `/start` também são confirmados, senão voltariam em toda consulta e
  esconderiam o `/start` do dono. O pedido do lote nunca expõe o token e prende espera/offset na
  faixa aceita pelo Telegram.
