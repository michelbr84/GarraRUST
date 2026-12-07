- **Pré-voo de instalação e atualização no núcleo do Desktop (#2085).** Novo módulo
  `garraia-desktop-core::instalacao` classifica de onde veio a instalação encontrada
  (`.deb`, `.rpm`, AppImage, `.dmg`, MSI, NSIS ou binário copiado à mão) a partir de
  observações injetadas, decide a estratégia de atualização por origem — arquivos de
  gerenciador nativo nunca são sobrescritos pelo updater Tauri — e recusa a
  classificação quando dpkg e rpm reivindicam o mesmo arquivo. Uma troca de formato
  (deb → AppImage, rpm → deb) passa a exigir remoção prévia explícita, e o pré-voo
  separa bloqueios obrigatórios (espaço com limite inclusivo, arquitetura com
  `x86`/`x86_64` distintos, processo em execução) de avisos opcionais (porta ocupada).
