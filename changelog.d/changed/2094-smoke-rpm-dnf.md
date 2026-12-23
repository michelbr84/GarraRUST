- **O `.rpm` grafico passa a ser instalado pelo `dnf` no CI (#2094).** O smoke do
  Linux so extraia o payload, o que nao resolve dependencias nem exercita a
  convivencia com o pacote da CLI. O job `smoke-rpm-dnf` instala o `.rpm` da PR em
  Fedora 44 e 45, confere arquivos (`rpm -V`), bibliotecas (`ldd`) e o self-test
  com o Node do pacote, repete por cima do `.rpm` da CLI ja publicado e remove,
  exigindo que `~/.garraia` sobreviva. Abrir a janela numa sessao grafica Fedora
  continua sem prova no CI.
