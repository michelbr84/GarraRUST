- **`git_diff`, `code_review` e `repo_search` trocam bidi e invisiveis por `?`
  no que ecoam do modelo (#1909).** O nome de revisao na linha `Intervalo:` e o
  stderr recuado ja perdiam quebras de linha e controle, mas caracteres de
  formatacao como `U+202E` (que reordena na tela o resto da linha, SHA
  inclusive), `U+200B` (que faz um ramo parecer `main` sem ser) e as tags
  `U+E0000`-`U+E007F` (texto invisivel para o humano, legivel para o LLM)
  passavam crus. O git aceita esses caracteres em nome de ramo, entao o modelo
  os alcanca. Agora saem como `?`, tambem na linha `Branch:` do `git_status`
  (o git nao cita esse cabecalho). E a recusa de revisao comecando com `-`,
  nas duas tools, deixou de ecoar o valor do modelo cru: antes uma quebra de
  linha nele escrevia uma linha `Intervalo:` forjada na coluna zero do erro.
