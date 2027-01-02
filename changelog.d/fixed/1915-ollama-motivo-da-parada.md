- **Resposta cortada do Ollama deixa de sair como completa (#1915).** O provider
  ignorava o `done_reason` e dizia sempre `stop`. Com isso, `POST /v1/messages`
  respondia `end_turn` a uma resposta que tinha parado em `max_tokens`. O motivo
  `length` agora chega a quem chamou. Servidor antigo, sem o campo, continua
  como `stop`.
