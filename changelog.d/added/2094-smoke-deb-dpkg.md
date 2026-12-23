- **O `.deb` gráfico passa a ser instalado pelo `apt` num Ubuntu descartável no CI (#2094).** O
  `Smoke Linux` só extraía o pacote com `dpkg-deb -x`, o que prova o layout mas não que o
  gerenciador resolve o `Depends`, que os arquivos passam a pertencer ao pacote, que o pacote
  gráfico substitui o `.deb` da CLI já publicado sem deixar dois donos de `/usr/bin/garraia`, nem
  que a remoção preserva `~/.garraia`. O trabalho agora roda em `ubuntu:22.04` e `ubuntu:24.04`
  via `scripts/ci/smoke-deb-dpkg.sh`, com teste de ligação que reprova o CI se o job sumir ou
  voltar a extrair em vez de instalar.
