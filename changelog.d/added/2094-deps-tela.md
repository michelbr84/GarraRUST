- **A tela do Setup mostra as dependências do pacote e não instala nada (#2094, S11).**
  O bloco "Dependências do pacote" em `ui/setup.html` pede o formato ao plano
  (`formato_pacote`, derivado do asset resolvido no core por `pacotes_vista::alvo_do_asset`)
  e desenha a vista `completo`/`bloqueado`/`nao_medido` do comando `setup_pacotes_preparo`.
  Asset que este preparo não mede (DMG, MSI, NSIS, binário por cópia) sai como "não se
  aplica" em vez de herdar `deb`. A tela exibe o comando como texto e não executa nada —
  instalar pacote do sistema continua decisão da pessoa, no terminal. `nao_medido` nunca
  vira lista nem comando, mesmo que a casca mande os campos preenchidos.
