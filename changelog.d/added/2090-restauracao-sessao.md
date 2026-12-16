- **Superficie de restauracao da sessao do Garra Cloud gravada no cofre (#2090).**
  `instalacao::nuvem_restauracao::restaurar` le a sessao do cofre: dentro do prazo e no
  contrato deste cliente volta conectada e autoriza so o modelo e a instancia gravados;
  vencida aparece expirada sem conectar; contrato diferente aparece incompativel com a acao de
  atualizar; conteudo corrompido ou cofre indisponivel propagam o erro em vez de virar
  "desconectado". A restauracao e somente leitura. Ainda nao ligada a abertura do aplicativo:
  a casca (`setup_nuvem_estado`) segue comecando desconectada ate a fatia que faz a fiacao.
