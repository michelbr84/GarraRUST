- **Setup: a trava de instalação passa a ser adquirida pelo fluxo real (#2085).**
  Preparar a instalação abre o portão no diretório de configuração (recupera
  trava órfã só quando o PID dono não existe mais) e mantém a trava até a
  execução ou o passo aprovado de elevação terminar; recusa de preparo libera.
  Duas janelas do Setup ou o updater não instalam mais ao mesmo tempo.
