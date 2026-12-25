- **Smoke do DMG deixa de provar só conteúdo: a cópia instalada executa o sidecar (#2095, S12).**
  Montar o disco somente-leitura e conferir `.app`, versão, arquitetura e presença de assinatura
  prova o pacote, não a instalação. O `smoke-dmg-macos.sh` agora copia o `.app` para um diretório
  gravável (o que o usuário faz ao arrastar do DMG), esconde todo Node global/npm/Homebrew do
  `PATH` e roda `garraia whatsapp self-test --json` da cópia instalada, exigindo
  `node_origin == privado` e `self_test == ok`, com teto de 300 s e sem deixar processo vivo.
  Os jobs `Build macOS .dmg` (Apple Silicon) e `Build macOS Intel .dmg` do Desktop Installer, e os
  correspondentes do Release, exercitam o caminho — o contrato de wiring
  (`test_smoke_dmg_macos_wiring.py`) reprova quando a comparação de `node_origin` some (mutante).
  A primeira abertura em tela continua declarada como não executada (decisão do dono de 22/12/2026,
  sem teste de execução em Mac físico); `atualizacao` no macOS segue sem prova de CI.
