- **Cofre de credenciais do garra setup no Linux usa o Secret Service (#2087).**
  O adaptador fala D-Bus (`org.freedesktop.secrets`) com OpenSession, ReadAlias,
  SearchItems, GetSecrets, Delete e Unlock+Prompt com prazo; reaproveita o item
  existente em vez de duplicar e apaga so o alvo. macOS devolve cofre
  indisponivel em vez de fingir guardar segredo; no Windows o cofre usa o
  Credential Manager.
  A sessao com o servico e `plain`: o valor nao e cifrado no barramento de
  sessao do usuario (limite declarado no modulo; nada vai para disco em texto
  aberto). So conta item da colecao padrao, item sem valor aparece como
  ausente, e acesso negado vira "sem permissao" em vez de "sem cofre".
  No desbloqueio, cancelar o dialogo do SO e recusa (o `Completed` traz
  `dismissed`), e estourado o prazo o prompt e dispensado com `Dismiss`.
