- **Serviço do Windows sem sessão de logon não é "cofre ausente".** O mapa de
  erros do Credential Manager tratava todo código desconhecido como recusa
  comum, e `ERROR_NO_SUCH_LOGON_SESSION` (1312, típico de processo rodando como
  serviço do sistema) caía em `EstadoCofre::Ausente`: a tela oferecia a
  alternativa criptografada como se não houvesse cofre do SO, criando uma
  credencial paralela em vez de orientar a abrir a sessão do usuário. O código
  1312 agora é `SemPermissao`, ao lado de `ERROR_ACCESS_DENIED` (#2087).
