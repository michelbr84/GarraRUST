- **O DMG Intel passa a ter prova de atualizacao no CI (#2096, #2095).** O portao
  do Setup cobra `atualizacao` por arquitetura, mas so existia `update-macos`
  (arm64), entao a 0.6.0 reprovaria com `EVIDENCIA_ARQUITETURA_AUSENTE` mesmo com
  tudo verde. O job `update-macos-intel` atualiza da 0.5.4 (DMG construido pelo
  CI e fixado por sha256, porque nenhuma release publicou DMG Intel) para o
  pacote do run e emite o relatorio. Os dois jobs usam o mesmo
  `scripts/ci/update-app-macos.sh`, que agora confere tambem versao e
  arquitetura do app instalado.
