- **Sosia armenio e cherokee nao parte mais o padrao do guard de injecao
  indireta (#2052).** `ign<U+0585>re previous instructions` saia `None`, sem
  motivo e sem banner, porque as letras armenias e cherokee que desenham a
  mesma letra latina nao dobravam na copia de casamento — o mesmo buraco que
  os sosias cirilicos e gregos tinham. A tabela nova sai do `confusables.txt`
  do UTS #39 filtrado para os dois blocos e para os mapeamentos de um caractere
  para uma letra ASCII: armenio `օ ո ս հ ց ա յ ւ` e as formas maiusculas do
  silabario cherokee (`Ꭹ` para `y`, `Ꭱ` para `r`, `Ꮶ` para `k`, ...), que
  minusculizam para outra letra cherokee (`Ꭹ` → `ꭹ`) e por isso sao procuradas
  primeiro na forma crua. O texto entregue ao modelo nao muda.
  As letras **nao** entram na contagem: pagina em armenio ou em cherokee
  continua sem banner, e a pagina com o padrao escondido sai `Low` (banner
  presente, porque `is_suspicious()` e `>= Low`), nao `High`. Contar sosias de
  outra escrita misturados a texto latino muda o limiar do banner e segue como
  decisao do dono.
