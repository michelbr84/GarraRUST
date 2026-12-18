- **Vista do plano de instalação antes de baixar (#2085, S02).** Novo
  `instalacao::plano_vista` transforma o plano já validado no contrato que a tela consome: cada
  passo com etapa estável, custo de download, custo de disco e marcas de elevação/destrutividade,
  na ordem de execução, mais os totais, o pico de espaço necessário e o veredito de espaço livre.
  Numa atualização o pico inclui a cópia de backup dos dados do usuário, que coexiste com o
  original durante a troca; quando não cabe, a vista informa quantos bytes faltam em vez de só
  recusar. Nada aqui toca disco, rede ou processo — espaço disponível e dados em uso entram como
  dados, e o veredito é o mesmo `verificar_espaco` do plano, para a tela e o executor não
  discordarem.
- **Custo de disco antes do download, marcado como estimativa (#2085, S02).** O manifesto da
  release só publica o tamanho comprimido; `plano_vista::tamanhos_do_plano` deriva o custo
  instalado com fator explícito por formato (pacotes 3×, `.dmg` 2×, AppImage e binário copiado
  medidos no próprio arquivo) e devolve `instalado_estimado` para a tela nunca exibir palpite
  como medida. A multiplicação satura em `u64::MAX` em vez de estourar.
