- **Evidencias do Setup nascem do proprio CI por plataforma (#2096).** Os jobs de
  desktop (`smoke-windows-nsis`, `smoke-macos`, `update-macos`) passam a emitir o
  relatorio do Setup com `setup_evidence_report.py` depois do aceite real e amarrado
  ao SHA do run: `instalacao-limpa` e `atualizacao` no windows, `atualizacao` e
  `instalacao-limpa` no macOS. O emissor nunca engole falha e nunca roda antes do
  teste, que antes deixava o portao S13 reprovar por ausencia de evidencia.
