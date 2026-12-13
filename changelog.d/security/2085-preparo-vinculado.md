- **A tela do Setup deixa de escolher o que a instalacao executa (#2085, revisao do #2191).**
  `setup_instalacao_executar` recebia a `Acao` (programa + argumentos) de volta da webview, entao
  qualquer script no contexto da pagina podia rodar `/bin/sh -c ...`. Agora o
  `setup_instalacao_preparar` guarda no Rust o que provou (asset, caminho e `.sig`) e devolve so um
  identificador; executar aceita apenas esse identificador, de uso unico, e reverifica a assinatura
  sobre os bytes em disco antes de rodar — um arquivo trocado entre preparar e executar e recusado.
