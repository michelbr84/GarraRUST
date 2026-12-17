- **Setup / login Cloud: verifier do PKCE em memoria zerada** (#2267). O `Fluxo`
  do login Garra Cloud guardava o `verifier` do PKCE como `String` comum; agora
  ele fica em `Zeroizing<String>`, zerado ao soltar o pedido, no mesmo padrao da
  chave do provedor. A casca embrulha o valor recebido pelo IPC na chegada. Os
  demais itens da #2267 (allowlist de host da base, guarda em `adotar*` e token
  de confirmacao) seguem abertos.
