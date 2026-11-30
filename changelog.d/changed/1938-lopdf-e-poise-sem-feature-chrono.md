- **`lopdf` e `poise` deixam de ligar a feature `chrono` (#1938).** Segunda
  fatia do item 3 da ADR 0028: as duas arestas de `chrono` que so nos
  escolhiamos. No `lopdf` a feature so habilita conversoes de data que o
  `garraia-media` nunca chama (`CreationDate`/`ModDate` sao lidos como bytes).
  No `poise` ela so repassa para `serenity/chrono`, que troca o backend do
  `Timestamp` do serenity de `time` para `chrono`; o canal Discord nao le
  nenhum `Timestamp` do serenity. O `chrono` continua no `Cargo.lock` por
  `teloxide-core`, `rmcp` e `rrule`, e as excecoes dos advisories
  RUSTSEC-2026-0543/0555 seguem como estao.
