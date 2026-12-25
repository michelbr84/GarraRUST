- **O laudo de assinatura por plataforma tem emissor explícito (#2096).** O
  passo da release restaura `release-setup/assinaturas-plataforma/*.json` do ref
  `evidencias/setup`, mas nada no repositório escrevia essa pasta:
  `scripts/release/setup_assinatura_plataforma.py` mede com a ferramenta da
  própria máquina (`stapler` no DMG, `osslsigncode` no `.exe`/`.msi`), escreve o
  laudo no contrato 0/1/2 e recusa quando a ferramenta falta ou a verificação
  falha — nunca marca verificado por semelhança.
