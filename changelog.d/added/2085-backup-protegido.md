- **Setup: backup protegido dos dados antes da troca de versão (#2085).**
  Novo módulo `instalacao::backup`: copia dados/configuração para um diretório
  privado (0700/0600 no Unix) com manifesto JSON por arquivo (tamanho e
  SHA-256) e digest lateral do próprio manifesto; nunca sobrescreve um ponto de
  retorno existente, recusa origem vazia e recusa links simbólicos e arquivos
  especiais. `verificar` relê o manifesto, confere o digest lateral, cada
  arquivo declarado e a ausência de arquivos extras — é o que comprova
  `PedidoRollback.backup_dados_verificado` como fato medido. Falha no meio
  remove o diretório parcial.
