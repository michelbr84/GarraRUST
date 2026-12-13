- **Contrato do Setup aceita os provedores online da S06 (#2089).** O backend `online` das
  escolhas agora carrega serviço (`chatgpt`, `openai`, `claude`, `openrouter`) e método de
  autenticação (`chave_api`/`navegador_oficial`), validados pela mesma matriz de
  `instalacao::provedor_online` que a casca usa — Claude por navegador e ChatGPT por chave são
  recusados antes de abrir qualquer tela, inclusive quando o arquivo em disco foi editado. A
  escolha alimenta o mesmo `garraia config set-routing`: `openai` e `anthropic` viram
  `llm.openai`/`llm.anthropic`, iguais aos rótulos de `provider_keys`; ChatGPT por login, como
  Garra Cloud, não grava rota (`provedor = None`) e não sobrescreve a rota do login. Documentos
  gravados antes da S06 (sem `provedor`/`autenticacao`) continuam válidos como OpenRouter por
  chave. A revisão de configuração que sela a evidência passa a incluir serviço e método, então
  trocar OpenAI por Claude — ou chave por navegador — invalida o teste de conversa ligado à
  configuração anterior.
