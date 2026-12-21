- **Cofre do serviço do sistema encaminha para a sessão do usuário (#2087, S04-ai).**
  A vista de credenciais do core já sabia distinguir serviço do sistema de sessão do
  usuário (`vista_com_modo`, S04-af), mas a casca consultava só a variante sem modo:
  com o chaveiro trancado num processo de serviço, a tela continuava oferecendo o
  diálogo gráfico do SO que não existe naquela sessão. Nova
  `credenciais_vista::vista_da_sessao_recuperavel_com_modo` aplica o modo sobre a
  vista recuperável e a casca passa `setup::modo_de_inicio()` nas consultas de
  estado e de restauração. A troca vale apenas para o caminho gráfico do chaveiro do
  sistema: a alternativa criptografada abre por senha e a cópia confirmada só é lida
  com o cofre disponível, então nenhum dos dois muda. A tela ganhou o rótulo
  "Sessão do usuário" nos quatro idiomas e esconde o botão do diálogo do SO.
