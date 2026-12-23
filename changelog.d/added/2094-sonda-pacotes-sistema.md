- **A conferência de dependências nativas do Setup distingue "não medido" de "faltando"
  (#2094, S11).** `instalacao::pacotes_sonda` lê `/etc/os-release` e executa o comando de
  listagem declarado no core (sem shell, sem `sudo`, prazo de 10 s) e devolve `Medido` ou
  `NaoMedido` com motivo. `/etc/os-release` ilegível, listagem em branco ou comando que não
  rodou não viram "faltam pacotes" — mandariam o usuário instalar o que já tem. Sonda
  `#[ignore]` executa a consulta no host real e reprova coleta vazia.
