- **CI:** o job do DMG macOS agora **monta** o disco e confere o conteúdo
  (`.app`, sidecar `garraia`, runtime Node privado, bridge do WhatsApp,
  `CFBundleShortVersionString` contra o workspace, arquitetura arm64/x86_64 e
  presença de assinatura) nos quatro jobs de macOS — PR e release, Intel e
  Apple Silicon. Antes só o tamanho do arquivo era verificado, então um `.dmg`
  com bundle errado ou sem sidecar passava verde (#2095).
