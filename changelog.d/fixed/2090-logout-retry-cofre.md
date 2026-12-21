- **O logout que não apagou a cópia do cofre agora oferece sair de novo.** Quando o cofre recusava a
  remoção, a tela dizia "resolva o cofre e saia de novo" e escondia o próprio botão de sair — o
  usuário resolvia o cofre e ficava sem como concluir o pedido, com a sessão ainda restaurável ao
  reabrir o app. O botão volta nesse estado (o core já é idempotente: repetir o logout apaga a cópia
  quando o cofre abre e devolve `desconectado`; se continuar travado, continua `logout_nao_persistido`).
