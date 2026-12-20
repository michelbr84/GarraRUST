- **Reinicio do Sistema Operacional deixa de se confundir com reinicio do app (#2087).**
  O checkpoint ganhou `id_boot` (identidade do boot, rotulo opaco derivado do instante do
  boot arredondado ao minuto) e `modo_inicio` (servico do sistema ou sessao do usuario),
  ambos opcionais para ler checkpoints anteriores. `Setup::reconciliar` relata
  `Divergencia::ReinicioDoSistema` **somente** quando as duas leituras de identidade existem
  e diferem; sem identidade de um dos lados nada e afirmado. Nao reabre etapa alguma nem
  derruba o aceite: reiniciar o computador nao invalida o que foi validado. A casca le a
  identidade por SO (`/proc/uptime` no Linux, `kern.boottime` no macOS, ultimo boot no
  Windows) e o modo por `system.slice`/`user.slice`, `launchctl managername` ou
  `SESSIONNAME`; leitura indisponivel vira `None`, nunca palpite. A tela mostra texto
  proprio (pt/en/es/fr) com aviso extra quando o Garra subiu como servico do sistema, caso
  em que o cofre do usuario pode chegar trancado.
