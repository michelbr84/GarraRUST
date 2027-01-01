- **Setup mede a jornada de canal no registro duravel do gateway (#2083).** O portao S13
  cobra evidencia de `canais` com `execucao: real` e cobertura de `telegram`, `whatsapp` e
  `app`, mas nao havia produtor: o relatorio saia de JSON escrito a mao, que nao prova que
  a mensagem entrou pelo canal e a resposta voltou. `scripts/release/setup_canais.py` mede
  o `sessions.db` gravado por `persist_turn` (`metadata.channel_id`) e so grava o relatorio
  quando existe troca `user` -> `assistant` com conteudo, na mesma sessao, atribuida ao
  canal (`whatsapp_linked` cobre `whatsapp`; `desktop`/`web` cobrem `app`).
  Guardas contra evidencia inflada: `--execucao real` exige `--desde` e e recusado antes de
  ler o banco; metadado ilegivel nao atribui canal; o `sessions.channel_id` da sessao nao
  serve de fallback (guarda so o ultimo turno); o detalhe nao vaza id de sessao (o jid do
  WhatsApp tem telefone) nem o conteudo das mensagens. Sem troca valida nada e gravado. Resposta de voz
  interrompida, que o gateway grava como aviso, nao conta como resposta.
