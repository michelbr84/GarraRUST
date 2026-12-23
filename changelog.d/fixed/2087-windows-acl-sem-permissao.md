- **No Windows, acesso negado ao cofre vira "sem permissao" e nao "cofre ausente" (#2087).** O
  transporte sobre o Credential Manager tratava `ERROR_ACCESS_DENIED` como recusa comum, que o
  contrato classificava como `EstadoCofre::Ausente` — a tela entao oferecia o cofre criptografado
  alternativo em vez de orientar a correcao de permissao/ACL do usuario. A classificacao do
  codigo Win32 passou a ser uma funcao pura (`falha_de_codigo`), testada em todas as plataformas:
  `ERROR_NOT_FOUND` continua ausente, `ERROR_ACCESS_DENIED` vira `SemPermissao` e o resto segue
  recusa comum.
