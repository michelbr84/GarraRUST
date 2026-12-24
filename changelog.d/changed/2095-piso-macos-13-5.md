- **DMG macOS: o piso do produto passa a ser macOS 13.5, medido no artefato publicado.** A matriz
  declarava macOS 11 "a confirmar com o `LSMinimumSystemVersion` do DMG". A conferência de
  24/12/2026 no `garraia-desktop_0.5.5_aarch64.dmg` (sha256 igual ao da release) mostrou o
  contrário: o `Info.plist` publicado dizia `10.13` — que é o default do Tauri, não uma decisão —
  e o Node v24.22.1 embutido carrega só a partir de `minos 13.5.0` (o `BUILDING.md` do Node 24
  fixa macOS ≥ 13.5). O `tauri.conf.json` agora declara `bundle.macOS.minimumSystemVersion = "13.5"`,
  então o macOS anterior recusa a instalação em vez de abrir um app cujo sidecar não roda, e o
  `check_plataformas.py` reprova se a matriz e o bundle divergirem de piso (S12/#2095).
