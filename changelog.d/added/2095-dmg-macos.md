- **DMG macOS para Intel e Apple Silicon (#2095).** Novo modulo
  `garraia-desktop-core::instalacao::macos_dmg` responde, so com fatos de entrada, se a
  matriz de DMGs cumpre a promessa do Setup: os dois alvos (arm64 e x86_64) precisam estar
  cobertos por artefatos proprios ou por um universal com as duas fatias de verdade — um DMG
  rotulado universal com uma fatia so passa no build e falha na maquina Intel. Versao minima
  difere por arquitetura (macOS 11 para Apple Silicon, 10.15 para Intel) e a comparacao e
  numerica, nao textual. Cada artefato precisa de assinatura Developer ID Application (nem
  Apple Development nem ad-hoc notarizam), notarizacao e stapling; a instalacao com
  `com.apple.quarantine` e recusada com motivo quando falta qualquer um dos tres, e textos
  que ensinam `spctl --master-disable`, `xattr` da quarentena ou `csrutil disable` sao
  reprovados antes de publicar. Ausencia de alvo obrigatorio bloqueia a entrega S13.
  A identidade classificada entra no artefato: assinado sem Developer ID Application sai como
  `IdentidadeNaoDistribuivel` e bloqueia entrega e instalacao. A busca por instrucao proibida
  ignora caixa e espaco repetido e cobre `xattr -c`/`-cr`, `spctl --global-disable` e as
  frases que mandam desativar, desabilitar ou contornar o Gatekeeper.
