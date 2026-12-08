- **Contrato dos provedores online no núcleo do Desktop (#2089).**
  Novo `garraia-desktop-core::instalacao::provedor_online` fixa quais métodos cada
  provedor pode oferecer — ChatGPT pelo login oficial, OpenAI e Claude por chave de API,
  OpenRouter por chave ou navegador com PKCE, e Claude **não** por navegador enquanto não
  houver integração oficial. `verificar_resposta` só valida resposta completa do provedor e
  do modelo escolhidos: status 401/403, 404 e 429 viram falhas distintas, `finish_reason:
  length` é stream interrompido, HTML com 200 não passa, e qualquer divergência de provedor
  ou modelo é `FallbackOculto` em vez de sucesso. `Validacao` separa credencial, acesso ao
  modelo e inferência, exige o mesmo modelo nas três etapas e zera o passo em troca de conta,
  expiração ou consentimento incompleto. 14 testes, dois mutantes mortos.
