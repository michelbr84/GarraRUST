- **Conferencia pos-restart le o health do processo vivo (#2085).** `conferencia_health`
  traduz o corpo do `/api/health` em `Observado` sem aceitar default: sem `gateway_url`
  nao e o health de um gateway GarraIA, versao fora do alfabeto nao vira fato e
  `instalacao_id` fora de `id_valido` e tratado como nao relatado. `vista_do_health`
  monta a retomada com a mesma decisao da casca, entao health sem identidade pede
  reler o processo em vez de declarar sucesso.
