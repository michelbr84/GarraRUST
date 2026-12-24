- **O `.deb` e o `.rpm` do desktop publicados passam a ser instalados de verdade
  no release (#2094).** Os scripts `smoke-deb-dpkg.sh` e `smoke-rpm-dnf.sh` só
  rodavam no `desktop.yml`, sobre os bundles da PR: o `release.yml` conferia que
  o arquivo existia e o publicava. Agora os jobs `smoke-deb-dpkg-release` (Ubuntu
  22.04 e 24.04 com `apt`) e `smoke-rpm-dnf-release` (Fedora 44 e 45 com `dnf`)
  instalam o artefato `garraia-desktop-linux` do release num conteiner
  descartável, com o pacote da CLI publicado na v0.5.5 como insumo da troca. Pacote
  gerado e reprovado bloqueia a publicação; se o build do desktop falhar, a release
  continua saindo sem ele, como antes (best-effort).
