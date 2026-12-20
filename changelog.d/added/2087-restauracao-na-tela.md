- **Restaurar a credencial pela tela do Setup (#2087, S04-ab).** A vista de credenciais já sabia
  apontar `restaurar_backup`, mas a casca ainda consultava a variante sem backup e a tela não
  tinha botão: a cópia confirmada existia e o usuário continuava sem caminho de volta pela
  interface. A casca passa a montar a vista recuperável e expõe
  `setup_credenciais_restaurar`, que promove a cópia pelo caminho único do core
  (`credenciais_recuperacao::recuperar` — recusa cofre indisponível, nunca substitui credencial
  viva, confirma por releitura) e devolve a vista repintada, sem segredo. O botão só aparece
  quando o core devolve `acao_codigo: restaurar_backup`; recusa mantém a vista e a nova
  tentativa ao alcance, com o motivo do core na tela (×4 idiomas, Playwright).
