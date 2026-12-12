### Setup: tela do QR do WhatsApp (#2091)

- O contrato do vínculo agora expõe um snapshot serializável para a tela do Setup
  (`fase`, `estado`, `codigo_falha`, `numero`, `ativo`, `qr`) com códigos estáveis;
  a matriz do QR sai da vista ao concluir, falhar ou cancelar.
- Casca: `setup_canais_whatsapp_iniciar/cancelar/estado` lançam o mesmo sidecar do
  assistente (`garra whatsapp link --machine`), emitem `setup://wa-ndjson`,
  `setup://wa-estado` e `setup://wa-fim`, e só rodam na janela do Setup.
