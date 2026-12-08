- **A espera do gateway de teste nao disputa mais a porta do servidor e falha com a causa (#2126).**
  Os tres binarios que sobem o `GatewayServer` inteiro (`auth_test`,
  `gateway_integration`, `voice_e2e_test`) sondavam a prontidao fazendo `bind` na
  porta do proprio servidor a cada 100 ms, descartavam o erro do `run()` e saiam
  calados no teto de 30 s. Foi assim que a `main` ficou vermelha em `6af2886a`
  com `ConnectionRefused` e nenhuma linha dizendo por que o servidor nao subiu. A
  espera agora e uma so (`tests/gateway_de_teste/`): sonda por `GET /health`
  esperando `ok`, e boot que falha ou teto estourado reprovam o teste com o
  motivo. So teste: nenhum codigo de producao muda, e a causa da falha de
  `6af2886a` segue desconhecida ate o proximo run trazer a mensagem.
