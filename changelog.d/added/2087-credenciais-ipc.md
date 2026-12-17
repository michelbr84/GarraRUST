- **Estado da credencial protegida exposto ao Setup (#2087, S04).** A casca ganha o comando
  de leitura `setup_credenciais_estado`, que entrega o cofre do sistema ao core e devolve a
  vista que a tela pode desenhar. A decisao fica em
  `instalacao::credenciais_vista::vista_da_sessao(cofre, agora)`: cofre trancado, ausente ou
  sem permissao manda sobre o estado da credencial; com o cofre disponivel a leitura da
  sessao Cloud distingue ausente, ativa e vencida (vencimento inclusivo). Conteudo gravado
  que esta versao nao entende aparece como `credencial_ilegivel` com acao de reautenticar —
  nunca como "nao configurada". Nenhum segredo atravessa a IPC: a vista tem codigo, mensagem,
  estado, acao e `coletar_valor`, sem campo para o valor. Somente leitura; a tela ainda nao
  chama o comando (fatia seguinte).
