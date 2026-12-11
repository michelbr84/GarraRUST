- **Portão verificável de release do Garra Setup (#2096).** Novo `scripts/release/setup_gate.py`
  lê um manifesto versionado (`contrato` `garra-setup/v0.6.0`) e reprova a publicação da 0.6.0
  quando falta pacote gráfico da matriz (`.exe`/`.msi` Windows, `.AppImage`/`.deb`/`.rpm` Linux,
  `.dmg` Apple Silicon e Intel), quando o hash medido difere do manifesto, quando a assinatura
  (Authenticode, Developer ID com notarização/stapling, checksum Linux) não foi verificada,
  quando o `latest.json` não cobre todos os alvos, quando a evidência é de outro commit, veio de
  job `skipped`/`cancelled`/`missing` ou cita artefato cujo hash mudou, quando pré-release aparece
  no canal `stable` e quando idioma/modalidade/canal prometido não tem cobertura. Manifesto
  ausente, ilegível ou de outro contrato bloqueia em vez de liberar; a série 0.5.x mantém o
  processo atual. `--versao` aceita a tag com `v` (`v0.6.0`); versão ilegível, manifesto de outra
  versão e `latest.json` informado mas ilegível também bloqueiam. A chamada no `release.yml`
  antes da publicação foi ligada em seguida (o passo roda sempre; 0.5.x continua liberada).
