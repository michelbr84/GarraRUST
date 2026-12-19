- **Setup (#2087, S04-j):** a tela abre o cofre criptografado próprio com a
  senha do usuário quando o SO não oferece chaveiro. A casca escolhe o cofre com
  `cofre_servico::cofre_do_alvo`, guarda a origem e expõe
  `setup_credenciais_desbloquear`; a senha é transitória (zerada da memória antes
  do retorno) e cada recusa (`senha_incorreta`, `arquivo_ilegivel`,
  `nao_se_aplica`) volta com código estável, sem escrita e sem descartar o cofre.
- **Setup (#2087, S04-j):** a vista de credenciais ganha `alternativa`, e a tela
  pede a senha só onde ela abre alguma coisa — no chaveiro do SO o desbloqueio
  continua sendo o diálogo do sistema. O campo é limpo em todo caminho (sucesso,
  erro, senha vazia), e nenhum segredo volta pela IPC.
