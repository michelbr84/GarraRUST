- **Contrato dos canais no nucleo do Desktop (#2091).**
  Novo `garraia-desktop-core::instalacao::canais` fixa o que a tela de canais do Setup pode
  afirmar. O picker sempre oferece chat do app, Telegram e WhatsApp, e outro canal so
  aparece com adaptador e teste. `validar_token_bot` recusa chave de provedor LLM no campo
  do token do bot, e `verificar_get_me` so aceita resposta de um bot com usuario: 401/404
  sao token invalido, 200 sem o envelope da API nao passa. `Associacao` vincula o dono por
  `/start <codigo>` em chat privado, uma unica vez; sem isso ninguem e autorizado. O canal
  pareado nasce restrito e abrir exige confirmacao. `Prova` so aprova a conversa de teste
  com recebimento, processamento e resposta na mesma correlacao e no mesmo chat, entao
  "conectado" e "conversa aprovada" sao estados distintos; canal pulado sai como nao
  configurado. Com o Garra Cloud como executor, o Setup nao sobe ponte local. So o
  contrato: a tela, a rede e a ligacao com o runtime ficam para as proximas fatias.
