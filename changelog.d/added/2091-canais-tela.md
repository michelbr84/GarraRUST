- **Garra Setup: etapa de canais com picker e resumo na tela (#2091).** A tela
  do Setup agora lista os canais que o contrato oferece — chat do aplicativo,
  Telegram e WhatsApp — e mostra o resumo da etapa. O chat do aplicativo sempre
  vem marcado; canal externo marcado aparece como **Pendente** até uma conversa
  real aprovar a etapa, porque escolher não é aprovar.
- **Dois comandos IPC novos, sem rede.** `setup_canais_opcoes` e
  `setup_canais_resumo` expõem `canais_vista::resumo_da_selecao` do
  `garraia-desktop-core`; id desconhecido devolve `None` em vez de inventar
  etapa. Validação de token (`getMe`), associação do dono e prova de conversa
  entram na fatia seguinte, sobre o mesmo contrato do core.
