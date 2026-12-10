- **Garra Setup (#2088, S05):** o núcleo passou a interpretar a sondagem do host que a
  casca lê — `ram_de_meminfo` (só `kB`, valor ilegível não vira zero), `vram_de_sysfs`
  (`0` do driver é ausência de leitura, não zero byte), `gpu_de_vendor` (vendor
  desconhecido continua `desconhecido`, não `sem GPU`), `arquitetura_do_alvo` e
  `compor`, que monta o `SistemaObservado` sem inventar dimensão que a sonda não leu.
  Seis testes novos, com mutantes provando o recorte de unidade e o tratamento de VRAM 0.
