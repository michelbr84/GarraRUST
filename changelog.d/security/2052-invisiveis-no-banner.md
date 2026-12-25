- **Instrucao escondida em caracteres invisiveis agora gera aviso ao modelo
  (#2052).** O detector de injecao indireta contava os invisiveis depois de
  remove-los, entao o aviso nunca saia por causa deles. Passam a contar os
  controles bidi que reordenam o texto e as tags invisiveis fora das bandeiras da
  Inglaterra, Escocia e Pais de Gales. Hifen opcional, `ZWJ` de emoji, `ZWNJ` de
  persa e as marcas `LRM`/`RLM`/`ALM` continuam sendo removidos sem aviso.
