- **A revisao da configuracao do teste de conversa nao colapsa mais no hash do vazio.** A
  `revisao_das_escolhas` serializava as escolhas em JSON e, se a serializacao falhasse (destino
  fora de UTF-8, valido no Unix), toda configuracao virava o mesmo valor e a recusa
  `ConfiguracaoMovida` nunca disparava. A revisao agora e derivada campo a campo, com etiqueta e
  prefixo de tamanho, sem caminho de erro; um campo novo nas escolhas so compila depois de alguem
  decidir se ele entra na revisao. O contrato do idioma ficou explicito: ele nao reabre etapa do
  Setup, mas muda a revisao, porque vira `agent.persona_lang` (#2092).
