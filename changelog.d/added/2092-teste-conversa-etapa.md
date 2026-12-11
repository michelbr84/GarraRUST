- **A etapa de teste de conversa do Setup não valida mais pelo caminho genérico (#2092).**
  `Setup::validar(Etapa::TesteConversa)` é recusado com `ConversaExigeEvidencia`; a etapa só é
  gravada como validada por `Setup::validar_teste_conversa`, que confere a evidência da conversa
  real contra a configuração atual (canal/chat autorizados, backend/modelo, versão, instalação,
  revisão da configuração, validade de 15 minutos e eco do id do teste). Como `concluir` já exige
  o teste validado, QR lido, `getMe` ok ou canal "online" deixam de poder gravar o aceite final.
