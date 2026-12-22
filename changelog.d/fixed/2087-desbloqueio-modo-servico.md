- **Desbloqueio gráfico do cofre não é pedido por processo do serviço do sistema (#2087, S04).**
  A leitura da credencial já sabia distinguir serviço do sistema e sessão do usuário, mas o
  comando de ação (`setup_credenciais_desbloquear_so`) ainda pedia o diálogo do chaveiro do SO
  a partir de um processo sem sessão gráfica e devolvia a vista sem o modo de início — a tela
  voltava a oferecer o mesmo diálogo que não abre nessa sessão. O comando agora recebe o modo de
  início: rodando como serviço do sistema e com o chaveiro trancado não solicita nada ao SO e
  responde com a vista que encaminha para a sessão do usuário; na sessão do usuário e com cofre
  já disponível o caminho continua o mesmo. A alternativa criptografada própria não muda.
