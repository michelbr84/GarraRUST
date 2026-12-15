- **Teste de conversa na tela do Setup (#2092, S09).** A janela do Setup
  ganhou a etapa do teste de conversa: `setup_conversa_convidar` emite o
  identificador, a tela mostra a mensagem exata a enviar ao Garra (o id aparece
  uma única vez), e `setup_conversa_validar` só fecha quando a etapa
  `teste_conversa` do checkpoint está `validado` — a tela não declara canal nem
  desfecho, e um checkpoint sem a etapa validada aparece como erro, nunca como
  aprovação. O botão de validar nasce desabilitado e só habilita depois de um
  convite emitido nesta sessão; falha dos comandos vira mensagem acionável e
  reabilita os botões. Coberto por seis testes Playwright com `window.__TAURI__`
  falso (suite completa 48 passed) e mutante da guarda da etapa morto.
