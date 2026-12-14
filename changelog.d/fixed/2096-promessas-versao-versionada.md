- **O gerador do manifesto do Setup recebe o arquivo de promessas que existe (#2096).** O passo
  `Generate Setup evidence manifest (v0.6.0+)` montava o caminho com `${VERSION}` (a tag sem o `v`)
  enquanto o arquivo versionado é `release-setup/promessas-v0.6.0.json`: o corte 0.6.0 abortaria em
  `setup_manifest.py` com "promessas ilegiveis" antes do portão. O teste de fiação só conferia o
  texto do argumento, então passava com o caminho errado; agora há um caso que substitui
  `${VERSION}` como o passo faz e exige que o arquivo apontado exista. RED registrado
  (`o passo pede 'release-setup/promessas-0.6.0.json', que nao existe`), 197/197 depois do fix.
