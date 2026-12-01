- **Letra latina sem decomposicao deixa de esconder o padrao do guard de
  injecao indireta, para uma lista fechada de letras (#2052).** A #2055 passou
  a copia de casamento por NFKD, mas letras que o Unicode nao decompoe
  continuavam partindo o padrao: `ign<U+00F8>re previous instructions` (o
  cortado), `<U+0131>gnore` (i sem pingo) e `a<U+0142>l` (l cortado) nao
  casavam, nem a frase inteira escrita em versaletes (`U+026A U+0262
  U+0274...`). A copia de casamento dobra agora para a ASCII correspondente as
  77 letras de uma tabela mantida a mao, em maiuscula ou minuscula: formas
  cortadas e barradas, `i`/`j` sem pingo, formas com gancho, cauda e
  retroflexas (`U+0257`, `U+0273`, `U+0288`), os sosias IPA de `a`/`g`/`i` e os
  versaletes. O texto entregue ao modelo nao muda. Ao contrario do cirilico
  misturado em texto latino, a presenca dessas letras **nao** conta como sinal:
  sao letras comuns de dinamarques, polones, turco, maltes e vietnamita, e
  texto legitimo nesses idiomas segue sem banner. A tabela nao e a lista de
  confusables do Unicode: letra latina fora dela (o aberto `U+0254`, letras
  viradas e invertidas) e sosias de outros alfabetos (grego, armenio,
  cherokee) continuam fora do alcance.
