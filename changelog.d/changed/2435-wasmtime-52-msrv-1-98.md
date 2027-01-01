- **MSRV sobe para 1.98 com o wasmtime 52 (#2435).** `wasmtime` e
  `wasmtime-wasi` vao de 51.0.2 para 52.0.1, que declara rustc 1.98.0. Quem
  compila do codigo-fonte precisa de Rust 1.98+; quem usa os binarios nao muda
  nada. As falhas corrigidas na 52.0.1 ja estavam corrigidas na 51.0.2
  (RUSTSEC-2026-0691/0692/0693).
