- **Identidade herdada nao se perde ao retomar o checkpoint (#2085).**
  A identidade (nome e prompt persistidos em `setup-escolhas.json`) passou a
  depender de `Destino` — a instalacao existente — e nao da `Preparacao` desta
  versao. Um checkpoint salvo logo apos herdar a atualizacao reabria `Identidade`
  como se estivesse corrompida (dependencia nao satisfeita), forcando o usuario a
  refazer nome e prompt e anulando o ganho da heranca. Com a dependencia correta,
  `retomar` preserva idioma, destino e identidade, enquanto preparacao,
  inteligencia, canal e teste de conversa continuam exigindo prova propria.
