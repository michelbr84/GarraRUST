- Tela do Setup ganha a etapa "Provedor online": o catálogo de serviços e
  métodos sai do contrato do core (`provedor_online::catalogo`), e a prova do
  modelo escolhido é a mesma do core, executada pela casca com HTTP real.
- `OpcaoProvedor`/`catalogo()` no core: lista ChatGPT (só navegador), OpenAI,
  Claude (só API) e OpenRouter (chave e navegador), sempre pelos métodos que
  `garantir_metodo` aceita; teste garante que a tela não inventa provedor.
- `setup_provedor_opcoes` e `setup_provedor_testar` na casca Tauri: a chave
  viaja no cabeçalho montado pelo core, é zerada na memória e nunca volta para
  a webview; método por navegador é recusado explicitamente nesta tela.
- `setup.html`/`setup.js`: seleção de serviço e método, campo de chave visível
  só para `chave_api`, aviso no método por navegador; o resultado mostra
  credencial, acesso e inferência separados e só a resposta completa do modelo
  escolhido aparece como sucesso.
- Textos EN/PT/ES/FR no `idioma.js`; 4 testes Playwright novos (catálogo,
  sucesso, falha com motivo, modelo vazio) e 4 testes de core.

Pendências desta fatia: o fluxo OAuth/PKCE no navegador e a persistência da
escolha/credencial ficam para as próximas fatias; a issue #2089 segue aberta.
