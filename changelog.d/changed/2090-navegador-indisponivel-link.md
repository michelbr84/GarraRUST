- **Garra Setup: falha ao abrir o navegador no login Cloud agora entrega o link para
  abrir à mão (#2090).** Quando o navegador do sistema não abria, a mensagem pedia "abra o
  link da conexão você mesmo", mas a tela não tinha link nenhum e o login já tinha sido
  encerrado. Agora o login continua esperando pelo mesmo prazo, com a porta de retorno
  aberta, e a tela mostra o link num campo somente leitura: abri-lo à mão conclui a
  conexão. O link (state e desafio PKCE, nunca o verifier) some quando o login termina, é
  cancelado ou é substituído, e não aparece em log.
