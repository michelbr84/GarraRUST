- O vínculo do WhatsApp no Setup passa a carregar o **modo** escolhido na tela
  (próprio/dedicado) e a expor a marca de QR expirado, para a tela explicar a
  diferença e pedir um novo QR sem inventar texto.
- `Vinculo::novo(numero, modo)` registra a escolha; `Vista` traz `modo`
  (`proprio`/`dedicado`) e `qr_expirou`, ambos por código estável.
- `qr_expirou` é a marca `previous_expired` do evento `qr`: um QR novo limpa a
  marca, e ela não sobrevive a cancelamento, falha, `done` ou desconexão.
- `Vinculo::trocar_modo` refaz o vínculo quando o modo muda com o mesmo número
  (a política de acesso que acompanha o número é outra); repetir o mesmo modo
  não desfaz nada.
- O comando `setup_canais_whatsapp_iniciar` passa a exigir o `modo` da tela e
  recusa valor desconhecido em vez de escolher em silêncio.
