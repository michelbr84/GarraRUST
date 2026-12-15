- **O pareamento do WhatsApp no Setup nao confunde mais o processo antigo com o novo (#2091).**
  Clicar em "Iniciar" com um pareamento rodando sobe o sidecar novo antes de o antigo sair, e as
  linhas e o fim do antigo eram aplicados ao pareamento novo: um `done` ainda no buffer vinculava o
  numero, e o `setup://wa-fim` do antigo chegava como se fosse o do corrente. O vinculo agora so
  aceita a geracao do processo corrente (`Vinculo::iniciar_geracao` / `aplicar_da_geracao`), e um
  sidecar que morre sem `done` nem `error` para o pareamento (`Vinculo::encerrar`) em vez de deixar
  `setup_canais_whatsapp_estado` respondendo `ativo` para um processo que nao existe.
