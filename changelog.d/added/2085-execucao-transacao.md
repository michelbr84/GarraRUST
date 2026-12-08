- **Executor transacional da troca de versão no núcleo do Desktop (#2085).** Novo
  `garraia-desktop-core::instalacao::execucao` guarda a ordem que a casca precisa
  respeitar ao atualizar: `Transacao` só libera a troca depois de um
  `ManifestoBackup` verificável (arquivos > 0 e hash do índice) e, quando os dados
  são de versão anterior, de uma migração validada — migração que falhou mantém a
  versão anterior no lugar. `confirmar` só conclui com a versão **realmente
  executada** igual à alvo, e `decidir_rollback` nunca restaura o binário antigo
  sobre dados já migrados que ele não sabe ler: nesse caso a decisão é
  `RecusadoDadosMigrados`, não uma volta silenciosa. 14 testes, 3 mutantes mortos.
