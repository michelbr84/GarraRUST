- **`/v1/chat/completions` diz quando a resposta foi cortada (#1915).** O
  `finish_reason` era sempre `stop`, e uma resposta interrompida pelo limite de
  tokens chegava igual a uma completa. Agora sai `length` ou `content_filter`
  quando o provider informa.
- **`/v1/chat/completions` usa os nomes de campo da OpenAI (#1915).** A resposta
  trazia `finishReason`, `promptTokens`, `completionTokens` e `totalTokens`, que
  os SDKs nao leem. Agora sai `finish_reason`, `prompt_tokens`,
  `completion_tokens` e `total_tokens`; quem lia os nomes antigos precisa trocar.
