- feat(setup): plano de rollback montado da transação viva (#2085)

  `instalacao::rollback_plano::preparar` monta o plano de rollback a partir da
  transação de atualização e do que a casca mediu no disco. Sem troca executada
  o preparo devolve `NadaARestaurar` sem tocar no backup; medidas de esquema que
  contradigam a migração registrada recusam com `MedidaDivergente`; e o backup
  só é consultado quando a decisão é restaurar dados, devolvendo a medição
  fresca que a execução deve usar. Backup ausente, alterado ou não registrado
  nesta jornada recusa com `DadosNovosSemBackup` em vez de restaurar uma cópia
  desconhecida.
