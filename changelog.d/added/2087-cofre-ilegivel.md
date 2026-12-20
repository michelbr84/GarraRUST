- **Cofre que recusa a leitura deixa de virar silencio no reinicio (#2087).** `Observacao`
  ganhou `cofre_ilegivel`, preenchido pela casca quando `observar` devolve erro
  (cofre indisponivel ou sem permissao), e `Setup::reconciliar` relata
  `Divergencia::CofreIlegivel` nesse caso. Antes, a recusa caia no mesmo `None` de
  "nao observado", o preparo ficava sem divergencia e o checkpoint dizia "pronto" com a
  credencial fora do alcance do processo. A evidencia **nao** e reaberta: recusa de
  leitura nao prova perda, e recadastrar a chave destruiria um valor que talvez esteja
  intacto; a tela mostra texto proprio (pt/en/es/fr) que encaminha para permissao ou
  desbloqueio, e instalacao nova (Inteligencia nao iniciada) segue sem aviso.
