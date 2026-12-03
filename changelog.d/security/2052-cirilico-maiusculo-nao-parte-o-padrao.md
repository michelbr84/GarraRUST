- **Sosia cirilico em maiuscula deixa de esconder o padrao do guard de injecao
  indireta (#2052).** A tabela de sosias cirilicos do
  `garraia-security::injection` so tinha as formas minusculas, e a copia de
  casamento so e passada para minuscula depois da dobra. Com isso
  `IGN<U+041E>RE PREVIOUS INSTRUCTIONS` (O cirilico) ou `Ignore
  <U+0420>revious instructions` (R cirilico) saiam com nivel `None`, sem
  nenhum motivo: o padrao nao casava e o caractere nao era contado. As dez
  formas maiusculas da tabela agora dobram e contam como as minusculas, e o
  mesmo texto sai `High` com os dois motivos. Texto puramente cirilico, em
  maiuscula inclusive, segue sem banner. Uma palavra cirilica em caixa alta
  dentro de texto latino (`Moscow (МОСКВА)`) passa a ganhar banner `Low`, como
  a mesma palavra em minuscula ja ganhava. O texto entregue ao modelo nao muda.
  Sosias de outros alfabetos (grego, armenio, cherokee) continuam fora do
  alcance, e cirilico pre-composto com diacritico (`U+04E6`) dobra no padrao
  mas nao conta como sosia.
