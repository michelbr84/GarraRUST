- **`setup_checkpoint_gravar` sai do `invoke_handler` do Setup (#2084).** O comando
  deixava a webview gravar `setup-checkpoint.json` inteiro (a guarda bloqueava so
  promocao a `validado`/`concluido`), mas nenhuma tela o chamava: o checkpoint e
  gravado pela casca nos comandos que conferem evidencia (`conversa_validar`,
  `preparar_atualizacao`, `escolhas_gravar`). Removido como os comandos Cloud
  legados sem chamador; `setup_checkpoint_ler` continua registrado para a retomada.
