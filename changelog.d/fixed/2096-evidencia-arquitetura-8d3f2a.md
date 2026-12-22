- **Evidência de plataforma cobre cada arquitetura prometida.** A matriz promete alvos
  `plataforma/arquitetura` (macOS arm64 **e** Intel), mas o portão aceitava qualquer pacote da
  plataforma: `instalacao-limpa (macos)` citando só o `.dmg` arm64 passava e o alvo Intel ficava
  sem prova de execução. Agora cada arquitetura prometida para a plataforma precisa de ao menos
  um `sha256` citado na evidência; faltando, o portão reprova com
  `EVIDENCIA_ARQUITETURA_AUSENTE` nomeando `tipo (plataforma/arquitetura)`. Citar os dois DMGs
  (ou citar pacotes de outras plataformas junto) continua válido.
