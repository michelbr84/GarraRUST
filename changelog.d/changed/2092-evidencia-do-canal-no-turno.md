- **O canal grava a evidência do teste de conversa no turno real (#2092).** O
  produtor existia, mas nada o chamava: o arquivo só nasceria se alguém o
  escrevesse à mão. Agora `setup::observar_resposta_do_canal` (núcleo puro)
  recebe o que o turno viu — canal, chat, texto recebido e resposta —, acha o
  identificador do convite no texto (`setup::id_no_texto`, mesma regra de
  formato), monta a prova de transporte na ordem recebida → processada →
  respondida e grava o desfecho real: só é `Entregue` quando o identificador
  volta **na resposta**. Sem identificador a mensagem comum não toca no disco;
  sem escolhas, vínculo ou selo a observação é ignorada com motivo; chat
  diferente do vínculo é recusa tipada, não escrita. O chat do WhatsApp chega
  como `numero[:aparelho]@dominio` e é comparado — e gravado — na forma do
  vínculo (o número), então o aceite relê a mesma string. No runtime do
  gateway (`setup_observa::observar_resposta`) o turno do WhatsApp chama o
  observador depois de persistir a resposta: o Setup deixa de depender de
  alguém produzir a evidência e passa a receber a que o próprio canal viu.
