- **O limite de tentativas antes do login nao se contorna mais trocando um
  cabecalho.** Em `/auth/*` (login e cadastro do app, 2FA, OAuth) o balde saia
  de `X-Api-Key`, do prefixo do `Authorization` ou do `X-Forwarded-For`, e em
  `/admin/api/recovery/*` do `X-Forwarded-For`: um valor inventado por pedido
  dava um balde novo e o teto de 10/min nunca chegava. Sem cabecalho nenhum,
  todos dividiam o mesmo balde, e um cliente sozinho trancava o login dos
  outros. Agora conta so o IP da conexao. **Atras de proxy reverso ou tunel,
  declare-o em `GARRAIA_TRUSTED_PROXIES`**; sem isso todos os clientes dividem o
  balde do proxy. Com proxy declarado, o `X-Forwarded-For` passa a ser lido da
  direita para a esquerda, porque o que esta a esquerda foi escrito pelo cliente;
  isso vale tambem para o IP gravado no token de sessao de `/api/sessions` e para
  o limite por IP das rotas de membros em `/v1`.
