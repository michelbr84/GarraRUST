- **O pedido de confirmacao do `device_execute` mostra os argumentos (#2409).**
  Ajustar um termostato a 10 ou a 90 graus saia com o mesmo texto, e o "sim"
  aprovava um valor que ninguem leu. Agora os `args` aparecem no pedido, sem
  quebra de linha nem caractere invisivel que esconda parte dele. Valor que
  parece segredo sai como `[REDACTED]`, e acima de 1000 caracteres o texto e
  cortado; nos dois casos o pedido avisa que o "sim" aprova o valor inteiro.
