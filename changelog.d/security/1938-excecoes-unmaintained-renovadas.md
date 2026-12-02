- **Excecoes de `unmaintained` renovadas com prazo novo (#1938, #1667).** As
  seis excecoes temporarias do `deny.toml` venciam em 2026-12-31, e o
  `cargo-deny` passaria a reprovar toda PR em 2027-01-01. Nenhuma tem saida
  upstream hoje, conferido no crates.io em 2026-12-02. `chrono` e `chrono-tz`
  (RUSTSEC-2026-0543/0555) vao ate **2027-06-30**, com a evidencia da ADR 0028:
  `teloxide-core` 0.13.0 e `rrule` 0.14.0 exigem `chrono` sem feature que o
  desligue. `zvariant`, `zbus_names` e `zvariant_derive`
  (RUSTSEC-2026-0370/0371/0372) vao ate **2027-03-31**: o
  `tauri-plugin-notification` 2.8.1 segue a versao mais nova e declara
  `zbus ^5`. `astral-tokio-tar` (RUSTSEC-2026-0440, so em testes) vai ate
  **2027-03-31**: o `testcontainers` 0.28.0 ainda depende dele. Nenhuma e
  vulnerabilidade nem `unsound`, nenhuma excecao nova entrou, e o verificador
  de prazo continua reprovando o CI no vencimento.
