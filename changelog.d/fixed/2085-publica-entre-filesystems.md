- **Download verificado publica entre volumes diferentes (#2085).** Terminar o
  download com o parcial num volume e o destino em outro (cache em tmpfs com a
  instalação no disco, disco externo, partição separada) falhava com
  `Invalid cross-device link` depois do checksum: o artefato conferido nunca
  chegava ao destino. O transporte agora copia para um temporário no diretório
  do destino, sincroniza e só então renomeia; falha no meio remove o temporário,
  mantém o parcial para retomar e volume cheio vira `sem_espaco` com o tamanho
  exigido.
