- `testcontainers` 0.27 -> 0.29.2 e `testcontainers-modules` 0.15 -> 0.16.0
  nas dev-dependencies de `garraia-auth`, `garraia-workspace`,
  `garraia-storage`, `garraia-gateway` e `garraia-cli`. A 0.29 troca o
  `astral-tokio-tar` (sem mantenedor, RUSTSEC-2026-0440) pela crate `tar`, e a
  excecao com prazo sai de `deny.toml` e `.cargo/audit.toml` no mesmo commit.
  So afeta testes de integracao; nada muda no binario de release (#1667).
