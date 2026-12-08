- **Rollback decidido por compatibilidade de dados no Setup (#2085).** Novo módulo
  `garraia-desktop-core::instalacao::recuperacao` decide se dá para voltar de uma
  instalação/atualização já executada sem quebrar a instalação. Dados no mesmo esquema
  trocam apenas o binário; dados migrados para um esquema mais novo só voltam com um
  backup verificado (digest conferido no manifesto) e a restauração dos dados acontece
  **antes** do binário; sem binário anterior, sem backup verificado ou com esquema
  inesperado a resposta é recusar o rollback e seguir com correção em vez de restaurar
  um binário incompatível. A decisão é uma função pura, sem I/O nem elevação, e devolve
  os passos na ordem executável para a casca.
