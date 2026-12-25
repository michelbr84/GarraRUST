- **Portão do Setup aceita a cadeia alternativa de integridade da S13 quando não há assinatura de SO.**
  Por decisão do dono (opção 2, 25/12/2026), `setup_assinaturas.py` emite
  `tipo: sha256-proveniencia-updater` somente com `--aceite-risco s13-2026-12-25`; o portão só
  aceita esse tipo com sha256 válido, proveniência do job verificada no digest medido e `.sig` do
  updater no `latest.json` para todos os alvos. O comportamento estrito sem a opção continua, e
  Authenticode/Developer ID seguem sendo o caminho quando existirem.
