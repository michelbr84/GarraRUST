- **TTS local com `data` de tamanho provisorio nao corta mais a resposta (#2065).**
  Um sintetizador local que transmite WAV pode gravar no cabecalho o tamanho do
  primeiro bloco (ou `0xFFFFFFFF`) em vez do total. O gateway repassava esses bytes
  como estavam, e o `decodeAudioData` do navegador decodificava so o prefixo
  declarado — a fala parava no meio com o texto ainda chegando. O caminho
  `provider == "local"` agora corrige os tamanhos de `RIFF` e `data` para os bytes
  realmente presentes. Arquivos corretos passam byte a byte sem alteracao; um
  `data` seguido de outro chunk real e reconhecido como valido; e bytes que nao
  sao `RIFF`/`WAVE` seguem o comportamento anterior, sem novo modo de falha.
