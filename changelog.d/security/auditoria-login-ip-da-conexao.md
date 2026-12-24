- **A auditoria do login em `/v1/auth/login` nao aceita mais um IP escolhido
  pelo cliente.** O IP gravado em `audit_events` saia do primeiro valor do
  `X-Forwarded-For`, sem conferir quem o enviou: quem tentava senhas assinava
  cada tentativa com o IP que quisesse. Agora vale o IP da conexao, e o
  cabecalho so conta quando ela vem de um proxy listado em
  `GARRAIA_TRUSTED_PROXIES`. **Atras de proxy reverso ou tunel, declare-o ali**;
  sem isso a auditoria registra o IP do proxy.
