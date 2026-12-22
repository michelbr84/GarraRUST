- **O portão do Setup recusa chave de artefato duplicada.** O índice do gate guardava só a última
  entrada de cada `plataforma/arquitetura/formato`; dois nomes na mesma chave (nome estável do
  staging + nome versionado do bundler no mesmo diretório) publicavam um pacote que nunca era
  conferido por hash/assinatura. Agora o gate reprova com `ARTEFATO_DUPLICADO` nomeando os dois
  arquivos, e o gerador do manifesto recusa o diretório antes de escrever o arquivo.
