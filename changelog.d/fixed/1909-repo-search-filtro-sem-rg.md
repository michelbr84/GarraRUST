- **`repo_search` respeita o `file_pattern` quando o `rg` nao esta instalado
  (#1909).** O fallback (`grep`, ou `findstr` no Windows) ignorava o filtro em
  silencio e devolvia arquivos que o pedido excluia. Agora aplica filtro por nome
  (`*.rs`, `**/*.rs`) e recusa com erro o que so o `rg` entende, como
  `src/*.rs`. Busca vazia com filtro avisa que houve filtro, e
  `max_results: 0` nao vira mais "No matches found".
