- **Garra Setup: sessão Cloud conectada mas não salva deixa de aparecer como "estado
  desconhecido" e ganha o gesto de concluir de novo (#2090).** Quando o cofre não grava a sessão,
  o core devolve `conectada_nao_persistida` com `acao: desbloquear_cofre`; a tela mostrava
  "Estado desconhecido" e escondia o botão de concluir, então o pedido da mensagem ("libere o
  cofre e conecte de novo") não tinha como ser atendido. Agora o rótulo nomeia o estado
  ("Conectado, mas não salvo", nos quatro idiomas) e o botão "Concluir conexão" repete a prova e
  grava no cofre assim que ele abrir. Só a tela (`ui/setup.js`, `ui/idioma.js`) e um teste.
