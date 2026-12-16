- **A sessao do Garra Cloud sobrevive ao reinicio de verdade (#2090).** A sessao gravada no
  cofre agora e lida na abertura (`instalacao::nuvem_restauracao::restaurar`): dentro do prazo
  e no contrato deste cliente volta conectada e autoriza so o modelo e a instancia gravados;
  vencida aparece expirada sem conectar; contrato diferente aparece incompativel com a acao de
  atualizar; conteudo corrompido ou cofre indisponivel propagam o erro em vez de virar
  "desconectado". A restauracao e somente leitura.
