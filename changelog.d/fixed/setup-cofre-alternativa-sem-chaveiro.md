- **O Garra Setup escolhe o cofre criptografado próprio quando o barramento do SO
  abre mas não há chaveiro na sessão.** O conector só provava que o D-Bus/barramento
  abriu; a fábrica do cofre então fixava o alvo no chaveiro do sistema, cujo estado
  vinha `ausente`. A tela prometia "alternativa criptografada com desbloqueio guiado"
  e oferecia a ação, mas o alvo em cache nunca virava a alternativa: a senha do cofre
  próprio respondia `nao_se_aplica` para sempre — um beco sem saída em Linux sem
  keyring. Agora, com o cofre do serviço em `ausente`, a fábrica entrega o
  `CofreArquivo` bloqueado no caminho da alternativa (nada é criado antes da senha);
  chaveiro trancado e sem permissão continuam no SO, porque ali a recuperação é o
  diálogo gráfico e a correção da ACL (#2087).
