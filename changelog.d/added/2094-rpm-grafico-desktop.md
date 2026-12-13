- **O Garra Setup ganha o pacote grafico `.rpm` do Linux (#2094, S11).** O script
  `scripts/build-desktop-linux.sh` pedia ao bundler do Tauri so `deb` e
  `appimage`; o `.rpm` publicado ate hoje era o da CLI (`garraia-linux-<arch>.rpm`,
  nfpm), outro produto. Com `--bundles deb appimage rpm` e o `rpmbuild` (pacote
  `rpm`) instalado nos dois jobs Linux (`desktop.yml` e `release.yml`), a release
  passa a produzir `garraia-desktop-linux-x86_64.rpm` com o nome estavel do
  staging, e o `release.yml` o lista nos assets — sem essa entrada o
  `softprops/action-gh-release` omitia o arquivo em silencio. O pacote grafico
  declara `Provides/Conflicts/Obsoletes: garraia` para nao deixar dois donos de
  `/usr/bin/garraia` depois de um upgrade do pacote da CLI, e o job de PR
  verifica com `rpm -qlp` que o `.rpm` carrega o app, o sidecar e o runtime Node
  no mesmo layout do `.deb`. O `setup_gate.py` ja exigia `rpm` para
  `linux/x86_64`; sem o arquivo, o portao da v0.6.0 reprovava por um pacote que
  o build nao gerava.
