- **Evidência S13 do Windows cita o `.msi` além do `.exe` (#2096)**: o job
  `smoke-windows` (MSI) não emitia relatório, então a matriz prometia
  `windows/x86_64 msi` e `exe-nsis` enquanto só o `smoke-windows-nsis` gravava
  evidência — o portão reprovava por formato ausente mesmo com o MSI instalado
  limpo. O job agora faz checkout, encena os pacotes e emite
  `windows-msi.json` (`tipo instalacao-limpa`, `--execucao real`, amarrado ao
  `github.sha`, citando só o `.msi` encenado). O gerador soma as fontes do
  mesmo run, como no #2424; a fonte que citasse também o `.exe` reprovaria por
  ambiguidade. Wiring tests novos cobrem presença, ordem e não-tolerância a
  falha.
