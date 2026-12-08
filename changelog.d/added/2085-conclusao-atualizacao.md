- **Conclusão da atualização com as duas provas (#2085).** Novo módulo
  `garraia-desktop-core::instalacao::atualizacao` junta o executor transacional
  (`execucao`) e a verificação de preservação (`preservacao`) numa única porta de
  sucesso: `Atualizacao::concluir` só devolve `Ok` quando a versão relida é a alvo
  **e** os fingerprints de nome, prompt, idioma, credenciais, canais, dados, modelos
  e permissões continuam os mesmos (ou mudaram só nos itens declarados). Antes,
  `Transacao::confirmar("0.6.0")` sozinho aprovava a atualização com a chave do
  provedor perdida, e `verificar(..)` sozinho aprovava com a versão antiga no ar.
  As duas provas são sempre medidas: quando apenas uma falha o erro é o dela, quando
  as duas falham o resultado traz a divergência de versão e a lista completa de itens
  perdidos/alterados juntas. O estado da transação continua refletindo o fato da
  confirmação, que é o que decide o rollback. A atualização não abre com retrato
  incompleto (item não lido antes da troca é falha, não omissão) nem com versão alvo
  em branco.
