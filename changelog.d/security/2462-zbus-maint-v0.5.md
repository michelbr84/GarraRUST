- **`zbus` 5.19.2 -> 5.19.3 na linha v0.5 (RUSTSEC-2026-0752).** Um servico D-Bus podia
  parar de responder para sempre quando um metodo registrava ou removia um objeto durante
  o atendimento. Nesta linha so o aplicativo desktop no Linux usa o `zbus`, para as
  notificacoes; a CLI e o gateway nao o incluem. Muda so o `Cargo.lock` (`zbus` e
  `zbus_macros`).
