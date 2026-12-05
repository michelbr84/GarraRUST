- **Modo de conversa por voz no app Android (#2066).** Um botao novo na barra
  do chat liga o modo: o usuario segura o microfone, a fala e transcrita
  (`POST /api/stt`) e enviada direto ao agente, e a resposta aparece em texto
  como antes e tambem e falada (`POST /api/tts?fallback=false`). A resposta e
  dividida em trechos de ate 400 caracteres nas fronteiras de frase, sem
  markdown nem blocos de codigo; o trecho seguinte e sintetizado enquanto o
  atual toca, e so comeca a tocar quando o atual termina, entao uma resposta
  de varias frases toca ate o fim. Parar a fala (botao "Parar"), apertar o
  microfone de novo ou desligar o modo interrompem a reproducao. Se o runtime
  nao tem TTS (503) ou o audio falha, um aviso diz isso e o texto continua no
  chat; microfone negado mostra o erro de permissao e o campo de texto segue
  disponivel. Nova dependencia: `audioplayers` 6.8.
