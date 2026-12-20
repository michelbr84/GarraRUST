- **Setup (#2087, S04-y):** quando o chaveiro do sistema está trancado, a tela
  de credenciais passa a oferecer o desbloqueio gráfico do SO. O trait `Cofre`
  ganha `desbloquear_grafico` (padrão recusa com `SemDesbloqueioGrafico`) e só o
  adaptador do chaveiro pede o diálogo; `CofreDoAlvo::desbloquear_grafico` relê
  o estado vivo antes de dizer "desbloqueado", então um diálogo cancelado pelo
  próprio SO aparece como *não concluído* e não promete credencial guardada. A
  alternativa criptografada própria continua no campo de senha, e nenhum
  segredo atravessa a IPC — a resposta é a vista, como nas demais fatias.
