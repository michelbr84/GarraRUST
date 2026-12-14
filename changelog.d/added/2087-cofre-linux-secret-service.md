- **Cofre de credenciais do garra setup no Linux usa o Secret Service (#2087).**
  O adaptador fala D-Bus (`org.freedesktop.secrets`) com OpenSession, ReadAlias,
  SearchItems, GetSecrets, Delete e Unlock+Prompt com prazo; reaproveita o item
  existente em vez de duplicar e apaga so o alvo. Windows e macOS devolvem
  cofre indisponivel em vez de fingir guardar segredo.
