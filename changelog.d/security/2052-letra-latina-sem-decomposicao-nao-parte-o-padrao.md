- **Letra latina sem decomposicao nao esconde mais o padrao do guard de
  injecao indireta (#2052).** A #2055 passou a copia de casamento por NFKD, mas
  letras que o Unicode nao decompoe continuavam partindo o padrao:
  `ign<U+00F8>re previous instructions` (o cortado), `<U+0131>gnore` (i sem
  pingo) e `a<U+0142>l` (l cortado) nao casavam, nem a frase inteira escrita em
  versaletes (`U+026A U+0262 U+0274...`). A copia de casamento dobra agora
  essas letras para a ASCII correspondente por uma tabela fechada de 68
  entradas: formas cortadas e barradas, `i`/`j` sem pingo, os sosias IPA de
  `a`/`g`/`i` e os versaletes. O texto entregue ao modelo nao muda. Ao
  contrario do cirilico misturado em texto latino, a presenca dessas letras
  **nao** conta como sinal: sao letras comuns de dinamarques, polones, turco,
  maltes e vietnamita, e texto legitimo nesses idiomas segue sem banner.
  Sosias de outros alfabetos (grego, armenio, cherokee) continuam fora do
  alcance.
