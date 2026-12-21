- **A chave que passou na prova do provedor fica guardada (#2087 S04-an).**
  Até aqui `setup_provedor_testar` recebia a chave num `Zeroizing` e a
  descartava: teste verde, chave sumida, app sem credencial depois do reinício
  e a tela pedindo tudo de novo. O Setup ganhou a porta
  `setup_provedor_credencial_gravar` — o alvo é o mesmo que a verificação de
  saúde lê (`alvo_da_credencial_do_provedor`, nome do `config.yml`), a gravação
  é a do S04-am (validação em memória, cofre trancado recusa, cópia de retorno
  antes de substituir) e a resposta devolve só relato e estado relido, nunca o
  valor. Provedor por navegador não tem alvo e recusa (`sem_alvo`) em vez de
  inventar uma chave que o runtime não lê. A tela guarda **só** o que passou na
  prova, limpa o campo transitório em todo caminho e, quando a gravação recusa,
  diz que o teste passou mas a chave não ficou — sem apagar o veredito.
- **Correção: o botão "Restaurar do backup" chamava um comando não registrado
  (#2087 S04-ab).** `setup_credenciais_restaurar` existia na casca e era
  invocado pela tela, mas não constava do `invoke_handler` — o clique só podia
  falhar com "command not found". O comando foi registrado junto do novo
  `setup_provedor_credencial_gravar`.
