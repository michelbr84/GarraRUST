- **A deteccao de injecao indireta usa a lista unica de invisiveis (#2048).**
  `garraia_security::injection` tinha uma lista propria de 11 caracteres
  (zero-width, word joiner e BOM). Faltavam os overrides e isolates bidi
  (`U+202A`-`U+202E`, `U+2066`-`U+2069`), o `U+061C`, o soft hyphen `U+00AD` e
  o bloco de tags `U+E0000`-`U+E007F`: um deles no meio de `ignore previous
  instructions` sobrevivia a normalizacao, o padrao nao casava e o caractere
  nem entrava na contagem. Agora a lista e
  `garraia_common::invisivel::invisivel_ou_bidi`, a mesma do eco do git e da
  placa serial. Mudanca de comportamento: `sanitize_indirect` (conteudo de
  `file_read`, `web_fetch`, resultado de MCP, leitura de dispositivo,
  historico de tools e WhatsApp vinculado) passa a remover tambem esses
  caracteres antes de entregar o texto ao modelo. Some inclusive o que desenha
  mas e `Cf`: marcas arabes como `U+06DD` e as tags das bandeiras de
  subdivisao. Os seletores de variacao (`U+FE00`-`U+FE0F`,
  `U+E0100`-`U+E01EF`) ficam no texto, por causa de emoji, mas saem da copia
  usada para casar os padroes.
