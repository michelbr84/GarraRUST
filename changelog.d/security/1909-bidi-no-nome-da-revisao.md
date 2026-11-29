- **`git_diff`, `code_review` e `repo_search` trocam bidi e zero-width por `?`
  no que ecoam do modelo (#1909).** O nome de revisao na linha `Intervalo:` e o
  stderr recuado ja perdiam quebras de linha e controle, mas caracteres de
  formatacao como `U+202E` (que reordena na tela o resto da linha, SHA
  inclusive) e `U+200B` (que faz um ramo parecer `main` sem ser) passavam crus.
  O git aceita esses caracteres em nome de ramo, entao o modelo os alcanca.
  Agora saem como `?`, com a mesma lista de faixas do saneamento da placa
  serial do `garraia-hardware`.
