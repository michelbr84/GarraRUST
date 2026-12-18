- **A sessão do Garra Cloud sobrevive ao reinício do aplicativo (#2087, S04).** O Setup já
  gravava a sessão provada no cofre do sistema, mas nada a lia ao abrir: a tela mostrava
  "desconectado" e oferecia parear de novo. O novo `nuvem_restauracao::RestauracaoDoBoot`
  decide **quando** ler o cofre — uma vez por processo, só enquanto a sessão em memória não tem
  conexão nem pedido em andamento — e adota a conexão restaurada pela mesma guarda de
  conta/instância. Sessão vencida e contrato incompatível continuam sem conectar e a vista
  mantém `expirado`/`incompativel` nas consultas seguintes, em vez de voltar a "desconectado".
  Erro do cofre (chaveiro trancado/ausente) não marca a tentativa: desbloquear e consultar de
  novo restaura sem reiniciar o aplicativo. `setup_nuvem_estado` passa a entregar o cofre do
  sistema e o instante; nenhum segredo atravessa a IPC.
