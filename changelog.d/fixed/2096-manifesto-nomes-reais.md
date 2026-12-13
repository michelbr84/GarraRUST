- **O manifesto do Setup volta a reconhecer os pacotes que a release realmente publica.** O
  classificador de `scripts/release/setup_manifest.py` só aceitava nomes do bundle Tauri
  (`Garra_<versao>_amd64.deb`), mas o `release.yml` copia para `release/` os nomes estáveis do
  staging (`garraia-desktop-linux-x86_64.deb`, `.AppImage`, `garraia-desktop-windows-x86_64.msi`,
  `-setup.exe`). Todo pacote real levantava `ErroManifesto` e a geração do manifesto do Setup
  abortava antes do portão — o corte 0.6.0 não chegava a ser avaliado. Os nomes estáveis do desktop
  agora são classificados, e os pacotes da CLI (`garraia-linux-*`, `garraia-windows-*`,
  `garraia-macos-*`) são recusados explicitamente: um `.rpm` da CLI não é o Setup gráfico (#2094).
