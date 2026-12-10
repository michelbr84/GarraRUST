- **Caminho generico nao valida mais a preparacao (#2085).** `Setup::validar` recusa
  `Etapa::Preparacao` com `ErroTransicao::PreparacaoExigePreVoo`: a etapa so fecha pelo
  `validar_preparacao`, que exige o pre-voo coletado. Antes, quem chamasse `validar` direto
  pulava o pre-voo sem deixar rastro; as demais etapas seguem usando o caminho generico, e a
  recusa nao altera o estado da etapa.
