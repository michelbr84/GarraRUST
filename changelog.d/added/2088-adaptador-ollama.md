- **Adaptador Ollama do Setup local: plano, progresso de download e prova de resposta (#2088).**
  Novo `garraia-desktop-core::instalacao::ollama` decide o caminho até uma resposta real a
  partir do estado observado: runtime ausente instala pelo método oficial de cada sistema
  (script no Linux, `winget` no Windows, aplicativo no macOS — sem instalação silenciosa),
  runtime parado apenas inicia, e modelo já presente **não** é baixado de novo, preservando
  downloads no upgrade. Servidor com esquema divergente é recusado antes de qualquer escrita.
  O progresso do `ollama pull` é lido do NDJSON com camadas somadas; só `success` conclui e um
  stream interrompido fica retomável. `verificar_resposta` só aceita `200` com o JSON do Ollama,
  o **mesmo modelo pedido** e conteúdo não vazio — HTML de host estático não passa — e classifica
  falha de memória, modelo ausente e troca de modelo com alternativas explícitas (modelo menor,
  CPU, online) oferecidas ao usuário, nunca aplicadas sozinhas. Camada anunciada só com `total`
  já entra no percentual, e `llama3` e `llama3:latest` são o mesmo modelo.
  Linha em branco do stream do pull e ignorada, e depois de `success` nenhuma linha tardia
  (erro ou pedaco truncado) desfaz o pull concluido.
