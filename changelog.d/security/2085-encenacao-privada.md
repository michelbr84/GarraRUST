- **A instalacao executa uma copia encenada, nao o arquivo do diretorio da tela (#2085, revisao do #2191).**
  A reverificacao da assinatura estreitava a janela TOCTOU, mas o arquivo executado continuava
  sendo o do diretorio escolhido pela tela: um escritor concorrente podia troca-lo entre a
  verificacao e a execucao. Agora `liberar` copia os bytes para um diretorio privado (`0700`,
  arquivo `0600`, nome imprevisivel, teto de 512 MiB) e verifica a assinatura **sobre essa copia**;
  a acao devolvida aponta para ela, entao verificacao e execucao olham o mesmo arquivo que nenhum
  outro escritor sabe nomear. A casca descarta a copia depois de executar.
