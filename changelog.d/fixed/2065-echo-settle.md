- **Piso de eco calibrado pela pausa inicial do TTS (#2065).** O guarda de eco media
  o piso só nos primeiros 400 ms de cada reprodução. Quando o áudio sintetizado
  começa numa pausa, essa janela via apenas o ruído da sala: o piso ficava baixo
  demais e o eco do alto-falante, que chega junto com a fala, era contado como fala
  do usuário, cortando a resposta. A calibração agora acompanha a pausa inicial
  medida no próprio buffer tocado (teto de 1,2 s); silêncio do usuário não adia a
  janela e o onset deliberado de 350 ms acima do eco continua valendo.
