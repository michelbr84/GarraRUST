- **O QR do pareamento do WhatsApp não fica legível no canvas depois de sair da
  tela.** O canvas guarda o bitmap desenhado mesmo escondido: depois de o
  pareamento concluir, ser cancelado ou falhar, a matriz do QR continuava
  recuperável por `getImageData` no DOM da tela do Setup — material transitório
  que o critério manda descartar após uso ou cancelamento. Agora, quando a vista
  deixa de trazer `qr`, o canvas é apagado (e no caminho sem vista também); um QR
  novo continua redesenhando por cima normalmente (#2087).
