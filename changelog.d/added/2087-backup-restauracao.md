- **Backup e restauracao da credencial protegida no garra setup (#2087).** A
  copia mora no **mesmo cofre do SO**, num alvo derivado (`backup::<conta>`,
  mesmo campo) — nunca em arquivo, `.env` ou texto aberto: quem tem o cofre tem
  o backup, e cofre trancado recebe o desbloqueio grafico. O backup nunca
  sobrescreve um backup existente diferente (depois de uma troca interrompida
  ele pode ser a unica copia boa) e nunca substitui a credencial viva; valor
  vazio e recusado. A restauracao nunca passa por cima de credencial presente
  (aparece como `JaPresente`), exige backup existente e confirmado por
  releitura, e preserva o backup depois de promover o alvo principal. Releitura
  que falha reverte ao estado anterior; reversao que falha declara estado
  incerto, sem prometer o valor antigo.
