- **A instalacao que exige administrador ganhou o gesto que faltava na tela do Setup.** O Rust ja
  recusava `Rodar { eleva: true }` no executor comum (`ElevacaoNecessaria`) e ja tinha o passo
  aprovado `setup_instalacao_elevar`, mas nenhum lugar da UI chamava esse comando: ao preparar um
  `.msi`/instalador que eleva, a tela so dizia "precisa de administrador" e escondia o botao de
  executar — instalacao em pasta do sistema (Windows/macOS) ficava sem saida pelo Setup. Agora a
  acao com elevacao ganha o botao "Elevar e instalar", que manda **so** o identificador do preparo
  (uso unico) para `setup_instalacao_elevar`; recusa do sistema vira erro visivel, nunca sucesso
  silencioso. Testes Playwright cobrem o caminho elevado, a recusa e a acao sem elevacao (que
  continua indo para `setup_instalacao_executar`), nos quatro idiomas.
