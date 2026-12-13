- **Instalador NSIS do Windows deixa de ser opcional (#2093, S10).** O aceite da
  S10 promete `.exe` NSIS **e** `.msi`, e o portão da v0.6.0
  (`scripts/release/setup_gate.py`) já exige `exe-nsis` para `windows/x86_64` —
  mas `scripts/build-installer.ps1` tratava o NSIS como opcional: um
  `cargo tauri build` que saísse 0 sem `-setup.exe` deixava o script verde,
  publicava um pacote que o portão reprova para sempre e nada no log dizia por
  quê. Agora o script falha alto sem o NSIS, o job de PR `build-installer`
  verifica tamanho dos dois bundles antes do upload, e a publicação anota
  `::error::` quando o `.exe` não foi construído (a série 0.5.x segue
  best-effort; a exigência dura vale a partir da v0.6.0). Docs de instalação e
  release atualizados; testes em `scripts/release/tests/test_desktop_windows_nsis.py`.
