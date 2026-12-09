- **Duas chamadas de ferramenta no mesmo turno de streaming rodam as duas (#2138).**
  Um stream OpenAI-compatible (llama-server, vLLM) entrega a chamada 0, depois a
  chamada 1, e um unico fim no `finish_reason`. O inicio da segunda apagava a
  primeira: so a ultima rodava e o modelo nunca recebia o outro resultado. A
  chamada pendente agora e fechada quando a seguinte comeca (`runtime.rs`).
