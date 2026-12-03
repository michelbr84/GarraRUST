- **O `rmcp` deixa de puxar o `chrono` (#1938).** O `rmcp` sobe de 3.9.0 para
  3.12.0, a primeira versao em que o `chrono` e opcional, e passa a ser
  declarado com `default-features = false` mais as features `base64`, `macros`
  e `server`: o mesmo conjunto de antes, menos o `chrono`. O `schemars` perde
  junto a feature `chrono04`. O `chrono` continua no `Cargo.lock` por
  `teloxide-core`, `rrule`, `sqlx` e pelo nosso proprio codigo, entao a excecao
  de RUSTSEC-2026-0543 segue necessaria; o que sai sao duas arestas do grafo
  (terceira fatia do item 3 da ADR 0028). O bump tambem traz as correcoes do
  `rmcp` 3.10 a 3.12 no cliente e no servidor MCP, entre elas o teto de
  paginacao em `list_all_*`, o limite no corpo de respostas Streamable HTTP e
  a recusa de metodos de capacidade nao anunciada.
