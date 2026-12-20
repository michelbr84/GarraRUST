- **Reinicio confere a credencial do provedor contra o cofre (#2087).** `Observacao`
  ganhou o estado observado da credencial do provedor escolhido (sem o valor) e
  `Setup::reconciliar` passou a usa-lo: credencial ausente, nao configurada ou expirada
  reabre a Inteligencia e o teste de conversa (a tela nao diz "pronto" sem credencial
  utilizavel); cofre trancado so relata `CredencialBloqueada`, porque valor bloqueado nao
  e valor perdido e o desbloqueio guiado resolve sem recadastrar a chave; cofre intocado e
  `Configurado` nao mexe em nada e o aceite do checkpoint sobrevive ao reinicio. O alvo do
  cofre (`provedor_api::<provedor>`) e decidido no core por
  `alvo_da_credencial_do_provedor`, e nao pela casca: Cloud, modelo local e navegador
  oficial nao tem chave nesse alvo e ficam sem observacao, que nunca vira evidencia de
  perda.
