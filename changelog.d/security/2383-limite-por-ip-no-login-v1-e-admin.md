- **Login e cadastro do `/v1/auth` e login do admin ganham o limite estrito por IP
  (sequencia da #2383).** `/v1/auth/login`, `/v1/auth/signup` e `/admin/api/login`
  conferiam senha so com o limite geral por IP (por padrao 1 pedido por segundo,
  rajada de 60). Agora aceitam 10 pedidos por minuto e 50 por hora por IP, como
  `/auth/*` ja fazia, e o excesso recebe 429 antes do calculo do hash.
  `/v1/auth/refresh` e `/v1/auth/logout` ficam fora, para quem ja entrou nao
  perder a sessao. **Na atualizacao:** atras de proxy reverso ou tunel, declare o
  proxy em `GARRAIA_TRUSTED_PROXIES`; sem isso todos os clientes dividem o mesmo
  limite.
