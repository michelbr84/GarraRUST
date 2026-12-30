- **`zbus` 5.16.0 -> 5.19.2 na linha v0.5 (RUSTSEC-2026-0724, RUSTSEC-2026-0740 e
  RUSTSEC-2026-0741).** Outro programa no mesmo barramento D-Bus podia derrubar a conexao
  do aplicativo ou faze-lo consumir ate 3 GiB de memoria. Nesta linha so o aplicativo
  desktop no Linux usa o `zbus`, para as notificacoes; a CLI e o gateway nao o incluem.
  Muda so o `Cargo.lock`, na familia `zbus`/`zvariant`.
- **`tao` 0.37.1 -> 0.37.2 na linha v0.5 (RUSTSEC-2026-0717).** No Linux, o aplicativo
  desktop podia encerrar com ponteiro nulo quando o servidor X11 nao respondia ou estava
  sem conexoes livres. Muda so o `Cargo.lock`.
