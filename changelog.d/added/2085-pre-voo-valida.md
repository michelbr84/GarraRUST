- **Pre-voo obrigatorio para validar a preparacao (#2085).** `Setup` ganhou
  `validar_preparacao`, que recebe o `instalacao::PreVoo` realmente coletado em vez de
  aceitar a etapa por si so. Falha obrigatoria (espaco insuficiente, arquitetura
  incompativel, programa em execucao) recusa a transicao com a lista de bloqueios, e um
  pre-voo vazio tambem e recusado: ausencia de verificacao nao e evidencia de que o
  sistema esta preparado. Verificacao opcional que apenas alerta (porta em uso) nao
  impede a validacao, e uma recusa nao altera o estado da etapa.
