- **Garra Setup: falha ao abrir o navegador no login Cloud agora entrega o link para
  abrir à mão (#2090).** Quando o navegador do sistema não abre, o core devolve
  `navegador_indisponivel` com `acao: abrir_link` e a mensagem pede "abra o link da conexão
  você mesmo", mas a vista não carregava URL nenhuma: a tela não tinha o que mostrar e o
  usuário ficava preso no aviso. A vista ganha `url_abrir` (a mesma URL de autorização que
  iria ao navegador — state e desafio PKCE, nunca o verifier — e só na ação `abrir_link`); a
  tela mostra o link num campo somente leitura e mantém "Conectar ao Garra Cloud" para um
  novo fluxo. Coberto por testes no core (144 em `instalacao::nuvem`) e na tela (151).
