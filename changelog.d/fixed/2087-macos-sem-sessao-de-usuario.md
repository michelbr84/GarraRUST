- **Serviço do macOS sem sessão do usuário não é "cofre ausente".** O estado da
  coleção do Keychain tratava **qualquer** erro de `SecKeychain::default()`
  como `Ausente`. Processo rodando como serviço do sistema recebe
  `errSecNoDefaultKeychain` (`-25307`); somado a `errSecNotAvailable`
  (`-25291`) e `errSecInteractionNotAllowed` (`-25308`), caía em
  `EstadoCofre::Ausente` e a tela oferecia a alternativa criptografada,
  criando uma credencial paralela em vez de orientar a abrir a sessão do
  usuário. A tabela passou a função pura `estado_de_codigo`, que responde
  `SemPermissao` para esses três códigos e mantém `Ausente` para código
  desconhecido — mesma classe do 1312 no Windows (#2087). A **operação**
  (ler/gravar/apagar/desbloquear) passou pela mesma tabela, agora função pura
  `falha_de_codigo`: `errSecNoDefaultKeychain`/`errSecNotAvailable` deixaram de
  cair em `Recusado` (erro genérico) e dizem a mesma classe do estado;
  `errSecInteractionNotAllowed`/`errSecAuthFailed`/prompt cancelado seguem
  `Trancada`, porque ali o caminho é o diálogo do SO.
