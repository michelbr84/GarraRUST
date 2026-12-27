- **`zbus` 6.9.0 corrige a RUSTSEC-2026-0724 (#1667).** Uma mensagem com campo de
  cabecalho desconhecido cortava o programa do D-Bus. A linha 5 nao tem correcao e
  vinha presa pelo `tauri-plugin-notification`; o desktop passa a notificar direto
  pelo `notify-rust`. Saem tambem as excecoes RUSTSEC-2026-0370/0371/0372.
- **O cofre do Linux nao le mais resposta malformada do D-Bus como item ausente
  (#1667).** Apagar uma credencial podia parecer concluido sem ter apagado.
