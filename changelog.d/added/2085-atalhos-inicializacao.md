- **Garra Setup decide onde nascem o atalho e a inicializacao automatica (#2085).**
  `instalacao::atalhos` e decisao pura por plataforma e escopo: `.desktop` em
  XDG no Linux, `.lnk` no Menu Iniciar e valor `Run` no Windows, `LaunchAgent`
  ou `LaunchDaemon` no macOS (onde o `.app` ja e o atalho). Elevacao so no
  escopo de sistema; area de trabalho e recusada por ser diretorio localizado.
  "Caminho absoluto" segue a regra do sistema alvo, nao a do host. Todo arquivo
  de texto gerado leva o marcador `X-Garra-Setup=1` (o `.plist` inclusive), e
  um destino sem ele e de outro dono: a escrita e recusada, nunca sobrescrita.
  Rotulo ou caminho com caractere de controle e recusado, e `Exec=` e o XML do
  `.plist` escapam o que cada formato reserva.
  O marcador so vale como linha inteira (arquivo alheio que apenas cite a literal e recusado),
  a inicializacao passa `--autostart` nas tres plataformas, `home`/base do sistema relativos
  sao recusados e o Windows recusa aspas no executavel do valor `Run`.
