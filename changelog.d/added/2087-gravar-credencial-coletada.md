- **A credencial digitada no Garra Setup passa a ter uma porta de gravacao (#2087).** A tela prometia
  coleta transitoria (`coletar_valor`), mas nenhum comando aceitava o valor: a unica escrita vinha da
  migracao do legado. A nova porta valida o valor em memoria antes de tocar no cofre (vazio, caractere
  de controle ou acima do teto recusam sem escrita), trata o mesmo valor como "ja gravada" em vez de
  reescrever, e garante a copia de retorno da credencial que sai **antes** de substitui-la — copia que
  nao pode ser confirmada recusa a troca inteira, sem tocar no principal. O backup de credencial que
  ja existia no core deixa de ser codigo sem chamador de producao.
