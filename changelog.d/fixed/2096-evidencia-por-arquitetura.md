- **O portao do Setup exige pacote testado em cada arquitetura prometida e cobra o chat do app.** A
  evidencia de instalacao/atualizacao era conferida so por plataforma: um relatorio `macos` citando
  apenas o DMG Apple Silicon aprovava tambem o DMG Intel, sem teste nenhum. Agora a arquitetura sem
  pacote testado reprova com `EVIDENCIA_ARQUITETURA_AUSENTE`. E `promessas-v0.6.0.json` passa a
  declarar o canal `app`, prometido no epico #2083 e ausente do contrato, entao nunca cobrado (#2096).
