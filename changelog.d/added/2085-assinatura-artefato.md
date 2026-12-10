- **Autenticidade do artefato baixado no núcleo do Desktop (#2085, S02).** Novo
  módulo `garraia-desktop-core::instalacao::assinatura` verifica a assinatura
  Minisign do artefato oficial antes de executá-lo, com a mesma chave que o
  updater Tauri já usa. O `.sha256` irmão provava só integridade: quem controla a
  rede e o manifesto da release podia publicar o hash do próprio payload e o
  Setup rodaria um binário de terceiro com o nome do produto. `verificar` recebe
  os bytes e o `.sig` e aceita apenas assinatura pré-hasheada (`ED`) — o formato
  legado, que assina o conteúdo inteiro sem hash, é recusado como downgrade; um
  `.sig` que não tenha exatamente as quatro linhas publicadas é recusado em vez
  de ter o resto ignorado; e assinatura de outra chave devolve `ChaveDiferente`,
  não uma falha genérica. A chave oficial fica como constante (`ChavePublica`),
  fora de qualquer entrada de rede, e um teste fixa que ela é a mesma do
  `tauri.conf.json` (key id `7d6d5962482883e7`). Nada aqui assina, baixa ou grava:
  só verifica.
