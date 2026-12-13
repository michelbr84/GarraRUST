- **Download do Setup nao segue redirect para rede interna e so aceita URL da release oficial (#2085, revisao do #2191).**
  O transporte checava o esquema so na URL inicial e seguia qualquer redirect: `302` para
  `http://169.254.169.254/...` era baixado para o parcial. Agora cada salto precisa ser `https` para
  host publico (no maximo 5 saltos; origem em loopback so continua no loopback) e a recusa vira o
  erro `redirect_recusado`. A URL do download e a do `.sig` que chegam pela tela precisam ser um
  asset de `github.com/michelbr84/GarraRUST/releases/download/<tag>/<asset>`, recusadas antes do
  socket quando nao sao.
