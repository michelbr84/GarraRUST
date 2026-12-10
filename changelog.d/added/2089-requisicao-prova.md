- **Requisição de prova do modelo escolhido no núcleo do Desktop (#2089).**
  Novo `garraia-desktop-core::instalacao::provedor_requisicao` monta a chamada de prova de
  cada provedor com endpoint, cabeçalhos e corpo próprios: OpenAI em
  `api.openai.com/v1/chat/completions` com `Authorization: Bearer`, OpenRouter no endpoint
  dele, e Claude em `api.anthropic.com/v1/messages` com `x-api-key`, `anthropic-version` e
  `max_tokens` obrigatório. ChatGPT pelo login oficial recusa chave de API
  (`ExigeLoginNoNavegador`) e chave vazia recusa antes de gastar requisição. A chave vai só
  em cabeçalho (`Zeroizing`), nunca no corpo nem em `Debug`. `verificar_resposta_anthropic`
  classifica o envelope próprio da Anthropic com o mesmo rigor: 401/403, 404 e 429 distintos,
  `stop_reason: max_tokens` como stream interrompido, modelo divergente como `FallbackOculto`
  e 200 sem texto como `RespostaVazia`. 11 testes, dois mutantes mortos.
