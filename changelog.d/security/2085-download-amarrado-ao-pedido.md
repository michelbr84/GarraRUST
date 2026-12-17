- **O download, o preparo e a copia do Setup deixam de aceitar caminho e parametros da tela (#2085, revisao do #2191, achado 5).**
  `setup_download_iniciar` montava o pedido de transporte com `url`/`parcial`/`destino`/`total`/`sha256`
  vindos da webview: a URL ja tinha de ser da release oficial, mas um script da tela ainda escolhia a
  tag, omitia o checksum (o transporte publicava sem conferir) e apontava destino e parcial para
  qualquer caminho gravavel pelo usuario, com o nome que quisesse. Agora o pedido sai do que
  `setup_download_resolver` guardou no Rust e da raiz do programa lida das escolhas gravadas no disco:
  URL, total e checksum sao os do pedido resolvido (o checksum nunca fica ausente), o destino e
  sempre `<programa>/<asset>` e o parcial e o irmao `.part`. Os valores da tela servem so de
  conferencia, por igualdade; divergencia recusa com `pedido_divergente`, sem oferecer "tentar de
  novo". A mesma regra vale para o artefato de `setup_instalacao_preparar` e para o destino da copia
  em `setup_instalacao_executar`. A tela continua escolhendo a raiz da instalacao, pelo comando
  validado das escolhas.
