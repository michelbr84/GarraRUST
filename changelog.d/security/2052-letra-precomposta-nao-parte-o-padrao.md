- **Letra acentuada precomposta ou em forma de compatibilidade nao esconde
  mais o padrao do guard de injecao indireta (#2052).** A #2054 tirou as marcas
  combinantes da copia de casamento, mas uma letra ja composta (`U+00ED` no
  lugar de `i`) nao tem marca solta para tirar, e `<U+00ED>gnore previous
  instructions` nao casava. A copia de casamento passa agora por decomposicao
  NFKD antes de perder as marcas. O mesmo passo cobre as formas de
  compatibilidade das letras latinas: largura cheia (`U+FF49`), alfanumericos
  matematicos (`U+1D422`), letras circuladas e ligaduras (`U+FB01`). O texto
  entregue ao modelo nao muda. Letra sem decomposicao (`ø`, `ł`, `ı` sem pingo)
  continua fora do alcance, e decomposicao com mais de 4 caracteres (`U+FDFA`,
  18) nao e aplicada, para a copia nao crescer com a pagina. `unicode-normalization` vira dependencia direta do
  `garraia-security`; ja estava no `Cargo.lock`, entao nenhum pacote novo entra
  no grafo.
