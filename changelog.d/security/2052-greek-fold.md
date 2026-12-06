- **Sosia grego nao parte mais o padrao do guard de injecao indireta (#2052).**
  `ign<U+03BF>re previous instructions` saia `None`, sem motivo e sem banner, porque
  as letras gregas que desenham a mesma letra latina (`ο`, `ι`, `ρ`, `ν`, `α`, `κ`,
  `τ`, `υ`, `χ`, `ε` e o sigma lunar) nao dobravam na copia de casamento — o mesmo
  buraco que os sosias cirilicos tinham. A copia de casamento passa a dobrar essa
  lista curta depois da decomposicao NFKD, e o texto entregue ao modelo nao muda.
  As letras gregas **nao** entram na contagem: pagina em grego continua sem banner,
  e por isso a pagina com o padrao escondido sai `Low` (banner presente, porque
  `is_suspicious()` e `>= Low`), nao `High` — contar sosias gregos misturados a
  texto latino muda o limiar do banner e segue como decisao do dono.
