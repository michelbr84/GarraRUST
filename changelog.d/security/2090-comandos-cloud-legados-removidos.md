- **Comandos Cloud do fluxo antigo saem do `invoke_handler` (#2090).** `setup_nuvem_iniciar`,
  `setup_nuvem_retorno`, `setup_nuvem_vincular` e `setup_nuvem_cancelar` eram o protocolo manual
  anterior a `setup_nuvem_login/estado/confirmar/concluir/renovar/desconectar`; nenhuma tela os
  chamava, mas a webview podia invoca-los — inclusive `setup_nuvem_vincular` com conta, instancia
  e modelos escolhidos pela propria pagina. Removidos como o `setup_nuvem_vincular_confirmada` da
  #2267; o gate `check_ipc_contract.py` segue verde e novo teste em `test_ipc_contract.py` le o
  handler real do repositorio e reprova se algum voltar. A logica do core (`Sessao::iniciar`,
  `retorno`, `vincular`, `cancelar`) fica onde estava para os testes e chamadas internas.
