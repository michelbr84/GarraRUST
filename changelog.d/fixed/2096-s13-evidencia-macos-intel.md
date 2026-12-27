- **Evidência do Setup para macOS Intel sai do próprio workflow (#2096/S13)**: a
  matriz promete `macos/x86_64` e o DMG arm64 provado em `smoke-macos` não prova o
  Intel — o gerador soma fontes distintas do mesmo alvo (#2424), e o portão reprova
  a arquitetura sem pacote testado (`EVIDENCIA_ARQUITETURA_AUSENTE`). O job
  `smoke-macos-intel`, que já monta e executa o DMG Intel num runner Intel, ganhou
  checkout e um emissor `macos-intel-instalacao-limpa.json` amarrado ao SHA do run,
  com sha256 medido do staging. Os testes de ligação reprovam se o emissor sair do
  job, vier antes do smoke real ou for tolerante a falha.
