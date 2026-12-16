- **Login Cloud do Setup fixa o host da base e a adocao respeita a guarda de
  conta/instancia (#2267).** `base_segura` validava esquema e forma mas aceitava
  qualquer host: um script na webview podia mandar `setup_nuvem_login` abrir o
  navegador do sistema num host de terceiro carregando o `state`/`challenge` e o
  `redirect_uri` loopback. Agora o host tem de estar numa allowlist fechada
  declarada no core (`HOST_NUVEM`): exatamente `garra.cloud` ou um subdominio
  `*.garra.cloud` (ASCII, sem distincao de caixa); porta explicita, IP, falso
  subdominio e sufixo enganoso ficam de fora. Alem disso, `Sessao::adotar` e
  `adotar_reservado` deixam de substituir a conexao viva quando a conexao adotada
  ja traz conta vinculada: elas rodam a mesma decisao de
  `nuvem_persistencia::decidir` (intencao padrao), entao outra conta ou outra
  instancia sem gesto e recusa — a conexao atual permanece. Restaurar a sessao do
  cofre no boot segue funcionando e passa a fixar a conta/instancia restauradas.
  Nenhum dos dois era alcancavel pelos comandos Tauri de hoje; os guards entram
  antes de o login Cloud ser ligado ao servico real.
