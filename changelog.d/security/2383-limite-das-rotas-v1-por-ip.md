- **Limite das rotas autenticadas de `/v1` deixa de confiar em `X-Api-Key`
  (#2383, #2400).** Sem JWT valido, o balde dessas rotas (convites, membros,
  perfil e uploads) era escolhido pelo `X-Api-Key`, que nenhuma delas aceita
  como credencial: um valor inventado por pedido dava um balde novo por pedido,
  e o comeco da chave ia para o log no 429. Agora vale o IP da conexao. Chaves
  paradas ha mais de 2 horas saem da memoria, como ja acontecia nas rotas de
  login; antes esse mapa crescia sem fim.
