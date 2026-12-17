- **Setup: restauração dos dados verificados antes do binário no rollback (#2085).**
  Novo módulo `instalacao::restauracao`: `restaurar(backup, alvo)` verifica o
  backup agora, monta a cópia num diretório irmão privado (`<alvo>.restaurando`,
  `0700`/`0600` no Unix), confere cada arquivo contra tamanho/SHA-256 do
  manifesto e só então troca pelo diretório de dados. O estado atual do alvo é
  renomeado para `<alvo>.antes-do-rollback` e devolvido em
  `Restauracao::anterior_preservado` — a casca o remove apenas depois de
  validar a versão restaurada. Backup alterado, incompleto ou com arquivo fora
  do manifesto, resto de tentativa anterior, alvo que é link simbólico ou
  arquivo, e backup dentro do alvo recusam sem tocar no diretório de dados.
  É o passo `RestaurarDados` da decisão de rollback, na ordem que a issue
  exige: dados primeiro, binário depois.
