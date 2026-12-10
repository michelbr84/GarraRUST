- **`garra_agent` deixa de dar timeout com o modelo ja tendo respondido (#2138).**
  Os eventos do turno iam para um canal limitado que so era drenado DEPOIS do
  turno, e o runtime espera cada envio: um turno que emitisse mais eventos do
  que a capacidade parava no `send` e nunca terminava. Agora o turno e o dreno
  correm juntos, e o que sobra sai num dreno com teto depois que o futuro do
  turno e largado.
- **Chamadas de ferramenta paralelas em streaming OpenAI-compativel sao montadas
  por indice e id (#2138).** O `/v1/chat/completions` nao delimita bloco: as
  chamadas chegam em sequencia com um unico `finish_reason`, e so a ultima era
  executada. A montagem passou para o proprio stream do provider, que entrega
  cada chamada ja fechada; servidor que repete o id a cada pedaco vira uma
  chamada so, e servidor que manda toda chamada com `index: 0` vira uma chamada
  por id. No runtime, comeco de chamada com outra aberta agora fecha a anterior
  em vez de sobrescreve-la.
