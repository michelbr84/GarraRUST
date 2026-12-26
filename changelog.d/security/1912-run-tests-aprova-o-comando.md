- **O "sim" dado ao `run_tests` vale para o comando mostrado, e nao para
  qualquer suite do diretorio (#1912).** A aprovacao so guardava o diretorio:
  depois de um "sim", o modelo podia trocar o runner (`cargo` por `npm`) ou o
  filtro, que no `pytest` pode ser o caminho de outro arquivo, sem perguntar.
  Agora o pedido mostra o comando, e runner, filtro e diretorio entram na
  aprovacao. **O que muda no uso:** com `agent.approval: session`, cada filtro
  diferente pergunta uma vez.
