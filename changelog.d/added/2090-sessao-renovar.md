- **Renovar a sessão Cloud estende o prazo no cofre junto (#2090).** `Sessao::renovar` renova a conexão
  conectada em memória e devolve `Expirada` quando o prazo já passou; `Sessao::renovar_no_cofre` exige
  o cofre disponível antes de mexer na memória, regrava o prazo novo pelo caminho único
  `nuvem_persistencia` e recusa sessão não conectada ou vencida sem tocar no que estava gravado.
