- **Setup: backup medido no disco antes de registrar na atualização (#2085).**
  Novo módulo `instalacao::atualizacao_backup`: `registrar_backup_verificado`
  cria o backup protegido (`instalacao::backup::criar`), relê o que ficou no
  disco (`backup::verificar`) e só então registra o manifesto medido na
  `Atualizacao`. Manifesto medido diferente do criado é recusa explícita; a
  recusa em criar, verificar ou registrar não altera a transação e remove a
  cópia que esta chamada criou, sem tocar em um backup anterior. É o passo que
  une o ponto de retorno provado à transação que libera a troca.
- **Setup: backup registrado é reconferido antes do rollback (#2085).**
  `atualizacao_backup::conferir_backup_registrado` relê o diretório no momento
  do rollback e só devolve sucesso quando ele continua sendo o manifesto que
  esta atualização registrou — diretório presente sem registro, arquivo
  alterado, manifesto editado ou backup de outro conteúdo não preenchem
  `PedidoRollback.backup_dados_verificado`.
