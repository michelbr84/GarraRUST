- **A tela do Setup ganhou o gesto que conclui a conexao Cloud.** O login voltava do navegador em
  "aguardando confirmacao da conta", esse estado nao oferecia acao e o vinculo ficava parado ali para
  sempre. Agora `AguardandoConta` pede `concluir_conexao`, o botao "Concluir conexao" prova a sessao e
  grava no cofre.
- **`setup_nuvem_concluir` nao pede mais modelo/instancia a webview.** A identidade sai da autorizacao
  que o servico devolveu (`Sessao::concluir_da_autorizacao`); a tela nao escolhe o que "prova" a sessao.
