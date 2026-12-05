- **wasmtime sobe para 51.0.1 e sai da leva de advisories de 2026-12-04 (#2068).**
  A `main` ficou vermelha em `cargo-deny` e `Security Audit` quando o RustSec
  publicou treze entradas novas para a linha 51.0.0 (RUSTSEC-2026-0633/0634/
  0636/0637/0638/0639/0640/0641/0642/0643/0645/0646/0648), duas de severidade
  9.8 no Cranelift e uma (RUSTSEC-2026-0645) cuja única correção é 51.0.1. O
  bump é de lockfile apenas: a exigência `"51"` já admitia 51.0.1, nenhuma
  migração em `runtime.rs` e a árvore 51.0.1 (cranelift 0.138.1, pulley/wiggle
  51.0.1) continua declarando rustc 1.97.0, então o `MSRV check (1.97)` não
  muda. `cargo deny check advisories` volta a `advisories ok` e `cargo audit`
  sai 0; o critério de fechamento da issue é o par de jobs verde na `main`.
