- **Argumentos de chamadas de tool intercaladas no streaming vao para a chamada certa; o prompt
  do modo leitura so descreve o que o nivel tem (#2138).** As chamadas sao montadas por
  `index` e id; um servidor que manda toda chamada com `index: 0` e ids diferentes tambem e
  tratado como chamadas distintas.
