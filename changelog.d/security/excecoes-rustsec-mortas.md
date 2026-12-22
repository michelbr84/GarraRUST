- **Doze excecoes de advisory que nao casavam com mais nada saem do `deny.toml` e do `.cargo/audit.toml`.**
  As dez do gtk-rs (RUSTSEC-2024-0411 a -0420) foram retiradas pelo RustSec em
  2026-08-14, o `proc-macro-error` (RUSTSEC-2024-0370) saiu do `Cargo.lock` e o
  `glib` (RUSTSEC-2024-0429) esta em 0.22.11, acima da versao corrigida. Ficam as
  de zbus, chrono e `proc-macro-error2`, cujos advisories seguem ativos.
