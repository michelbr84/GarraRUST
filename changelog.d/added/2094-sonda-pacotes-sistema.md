- **A conferência de dependências nativas do Setup distingue "não medido" de "faltando"
  (#2094, S11).** `instalacao::pacotes_sonda` lê `/etc/os-release` e executa o comando de
  listagem declarado no core (sem shell, sem `sudo`, prazo de 10 s) e devolve `Medido` ou
  `NaoMedido` com motivo. `/etc/os-release` ilegível, listagem em branco ou comando que não
  rodou não viram "faltam pacotes" — mandariam o usuário instalar o que já tem. Sonda
  `#[ignore]` executa a consulta no host real e reprova coleta vazia.
- **A tela recebe o preparo como contrato estável (#2094, S11).**
  `instalacao::pacotes_vista` converte a leitura em `completo`/`bloqueado`/`nao_medido`
  com código de motivo próprio, e o comando IPC `setup_pacotes_preparo` mede o formato
  escolhido (`deb`/`rpm`/`appimage`) fora da thread da interface, com prazo; formato
  desconhecido é recusado em vez de cair em `deb`, e leitura que não concluiu nunca
  devolve lista de pacotes faltando nem comando de instalação.
  A saida e lida enquanto o comando roda, entao listagem maior que o buffer do pipe (64 KiB,
  desktop com muitos pacotes) nao estoura o prazo; e `libgtk-3-0t64`, nome do GTK 3 no Ubuntu
  24.04 e no Debian 13, conta como `libgtk-3-0` presente.
