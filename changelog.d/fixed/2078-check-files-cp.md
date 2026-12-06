- **Gate de assets da release deixa de dar verde falso com `cp` entre aspas ou
  destino renomeado (#2078).** O `check_files.py` so reconhecia
  `cp <caminho>/<nome> release/`; um asset publicado por `cp "…/bin" release/`
  ou `cp …/bin release/nome-publicado` passava sem estar na lista `files:` do
  upload, que e exatamente o defeito da v0.4.4. O `cp` agora e lido como
  comando (aspas, flags e renomeio contam o nome que aparece em `release/`), e
  passos sem nome estatico (variavel, array, glob) sao listados como nao
  verificaveis em vez de parecerem cobertos.
