- **Desbloqueio guiado do cofre de credenciais encadeado na tela (#2087, S04).** O Setup já
  dizia "desbloquear_grafico" quando o chaveiro estava trancado, mas nada executava essa ação
  nem refletia o resultado. `garraia-desktop-core::instalacao::credenciais_desbloqueio` agora
  pede o diálogo do SO **só** com o cofre bloqueado (ausente ou sem permissão continuam com a
  ação que a vista já indica), e só relata `Desbloqueado` quando a releitura do cofre confirma
  `Disponivel` — um OK do SO sem destrancar permanece `NaoConcluido`. A resposta carrega a vista
  pós-tentativa (código, mensagem, ação, `coletar_valor`), nunca o segredo.
