- **Eco residual entre frases nao rearma o barge-in (#2065).** O guarda de eco do
  chat de voz web era descartado assim que a reproducao parava. Num turno ainda em
  transmissao, a cauda do alto-falante podia disparar o onset historico de 120 ms e
  cortar a resposta antes da proxima frase. O guarda agora sobrevive 500 ms depois do
  ultimo sample e mede o piso de eco a cada nova reproducao; interromper de proposito
  continua exigindo fala sustentada acima do eco.
