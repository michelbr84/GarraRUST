- **A conclusão do vínculo com o Garra Cloud agora prova a sessão e grava no cofre no mesmo gesto
  (#2090).** A casca expunha `vincular` (que por desenho nunca conecta) e o core tinha
  `gravar_no_cofre` sem chamador de produção: a conta ficava em `aguardando_conta` e nada era
  persistido, então reabrir o aplicativo perdia o vínculo mesmo com o serviço tendo autorizado.
  `Sessao::concluir_e_gravar` só persiste sessão provada — prova de outro modelo/instância não
  conecta nem escreve — e, com o cofre indisponível, mantém a conexão viva mas devolve
  `conectada_nao_persistida` com a ação de liberar o cofre, em vez de deixar a tela prometer que a
  sessão sobrevive ao reinício. Novo comando IPC `setup_nuvem_concluir` expõe a regra à tela.
