- **DMG macOS Intel e Apple Silicon no Setup (#2095, S12).** O alvo `macos/x86_64`
  da matriz já era exigido pelo `setup_gate.py`, mas nenhum build o produzia: o
  runtime Node privado só aceitava `darwin-arm64`, `build-desktop-macos.sh`
  abortava em host Intel e a release publicava apenas o DMG arm64. Agora o
  runtime aceita `darwin-x64`, o script do desktop resolve host → alvo/arquitetura
  por um mapa testável (`scripts/desktop/macos-arch-map.sh`) e o DMG sai com o
  nome estável `garraia-desktop-macos-<arch>.dmg` (o mesmo que o manifesto da
  release classifica). O PR ganhou o job `build-macos-intel-bundles` mais o
  `smoke-macos-intel` (monta o DMG e roda o self-test sem Node global em runner
  Intel) e a release, `build-macos-intel-desktop`, publicando DMG e artefatos de
  updater (`darwin-x86_64`). O build real exige os runners macOS; a validação
  aqui é a suíte que fixa o comportamento e o CI deste PR.
