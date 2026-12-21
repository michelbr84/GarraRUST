- **A etapa Cloud mostra até quando a sessão vale e oferece renovar antes de vencer.** A vista não
  carregava prazo nenhum, então a tela só descobria o vencimento quando tudo já tinha expirado; a
  vista conectada passou a trazer `expira_em`, e o botão "Renovar sessão" chama o novo comando
  `setup_nuvem_renovar`, que estende o prazo e o regrava no cofre pelo core
  (`Sessao::renovar_no_cofre`). Sem prazo informado, nem o texto nem o botão aparecem — a tela não
  inventa validade que o core não deu.
