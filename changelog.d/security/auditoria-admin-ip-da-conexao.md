- **A auditoria do painel admin nao aceita mais um IP escolhido pelo cliente.**
  Login, recuperacao de senha, 2FA, usuarios, segredos e as demais acoes de
  `/admin/api/*` gravavam o primeiro valor do `X-Forwarded-For`, sem conferir
  quem o enviou; sem o cabecalho, gravavam nenhum IP. Agora vale o IP da conexao,
  e o cabecalho so conta quando ela vem de um proxy listado em
  `GARRAIA_TRUSTED_PROXIES`. **Atras de proxy reverso ou tunel, declare-o ali**;
  sem isso a auditoria registra o IP do proxy. Linhas antigas nao mudam.
