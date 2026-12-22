- **O portão e o gerador recusam alvo do updater fora da matriz.** O gerador copiava os nomes de
  `latest.json` direto para `atualizador.entradas` e o portão conferia só a direção matriz →
  manifesto: um alvo a mais no `latest.json` (ex.: `linux-aarch64`, sem pacote, assinatura ou
  evidência) entrava no manifesto e o updater oferecia update para uma plataforma que a release
  não empacota. Agora o gerador lê a matriz versionada do contrato e recusa o alvo extra (sem
  matriz legível, recusa em vez de aceitar qualquer alvo) e o portão reprova com
  `UPDATER_ALVO_DESCONHECIDO` nomeando os alvos que a matriz não promete.
