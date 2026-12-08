- **Contrato dos canais no nucleo do Desktop (#2091).**
  Novo `garraia-desktop-core::instalacao::canais` fixa o que a tela de canais do Setup pode
  afirmar. O picker sempre oferece chat do app, Telegram e WhatsApp, e outro canal so
  aparece com adaptador e teste. `validar_token_bot` recusa chave de provedor LLM no campo
  do token do bot e devolve o id que o token declara; `verificar_get_me` so aceita a
  resposta desse mesmo bot, com usuario valido: 401/404 sao token invalido, 200 sem o
  envelope da API nao passa, e a resposta de outro bot e `OutroBot`. `Associacao` vincula o
  dono por `/start <codigo>` em chat privado, uma unica vez, com prazo de 10 minutos e
  cinco codigos errados no maximo; sem dono ninguem e autorizado, e o codigo nao aparece
  no `Debug`. `Prova` so fecha com recebimento, processamento e resposta na mesma
  correlacao, e `Situacao` so aceita a prova do proprio canal e do chat vinculado, entao
  "conectado" e "conversa aprovada" sao estados distintos; canal pulado sai como nao
  configurado, e o `Resumo` conta tambem os canais extras. Com o Garra Cloud como
  executor, o Setup nao sobe ponte local. So o contrato: a tela, a rede e a ligacao com o
  runtime ficam para as proximas fatias.
