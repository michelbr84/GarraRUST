- **Sosia cirilico com diacritico passa a contar como sosia no guard de
  injecao indireta (#2052).** Uma letra cirilica pre-composta cuja base e um
  sosia da tabela (`U+04E6`, `U+04E7`, `U+0451`, `U+0457`) ja dobrava no
  padrao, porque a copia de casamento decompoe antes de dobrar, mas a contagem
  de sosias so olhava a letra nua. Com isso `IGN<U+04E6>RE PREVIOUS
  INSTRUCTIONS` saia `Low`, enquanto a mesma letra escrita decomposta
  (`U+041E` + `U+0308`) saia `High`. A contagem agora olha a letra base da
  decomposicao canonica, e as duas grafias saem `High`. Texto puramente
  cirilico (`всё`, `її`) segue sem banner, e letra latina acentuada nao conta.
  Uma palavra cirilica cujo unico sosia tem diacritico, citada em texto latino
  (`Tolstoy (Ёж)`), passa a ganhar banner `Low`, como a mesma palavra escrita
  decomposta ja ganhava. O texto entregue ao modelo nao muda.
