- **A tela de credenciais sabe quando há cópia confirmada (#2087, S04-aa).** A recuperação da
  credencial a partir do backup existia no núcleo desde o S04-z, mas a vista que a tela desenha
  continuava mandando digitar o segredo de novo: ela só olhava o estado da sessão. A nova
  `credenciais_vista::vista_da_sessao_recuperavel` reaproveita a decisão de
  `credenciais_recuperacao::acao_com_backup` e, quando a sessão sumiu **e** existe cópia
  confirmada do mesmo alvo, devolve `acao: restaurar_backup` com código próprio
  (`credencial_restauravel`) e a mensagem de apoio. Cofre trancado, ausente ou sem permissão
  continua sem leitura de backup — sem prova da cópia, nada de prometer um clique que falharia.
  Nenhum segredo atravessa a vista.
