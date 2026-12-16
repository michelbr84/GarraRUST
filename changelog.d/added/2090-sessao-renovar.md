- **Renovar a sessão Cloud estende o prazo no cofre junto (#2090).** `Sessao::renovar` renova a conexão
  conectada em memória e devolve `Expirada` quando o prazo já passou; `Sessao::renovar_no_cofre` exige
  o cofre disponível antes de mexer na memória, regrava o prazo novo pelo caminho único
  `nuvem_persistencia`, mas só estende a memória depois que o cofre confirma a gravação
  (escrita recusada ou cofre indisponível não deixa prazo novo sem persistência); recusa sessão
  não conectada ou vencida sem tocar no que estava gravado.
