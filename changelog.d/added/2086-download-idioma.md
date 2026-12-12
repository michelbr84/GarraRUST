- **A seção de download do Setup fala os quatro idiomas da tela (#2086, #2085).**
  Faltava traduzir o bloco que o #2085 acrescentou: o título, a introdução, o rótulo do
  artefato, os botões e — o que de fato aparece para quem baixa — o progresso e as
  mensagens de cancelamento, conclusão e falha. Agora todas as cadeias passam pelo
  `GarraIdioma` (`dl_titulo`, `dl_intro`, `dl_artefato`, `dl_rotulo`, `btn_dl_resolver`,
  `btn_dl_cancelar`, `dl_status`, `dl_progresso`, `dl_cancelando`, `dl_interrompido`,
  `dl_ok_verificado`, `dl_ok_concluido`, `dl_retomado`, `erro_download`,
  `erro_cancelar_download`, `dl_acao_reabrir`), com paridade de chaves travada pelo teste
  existente. O texto em PT não mudou. Cobertura: teste Playwright novo dirigindo o
  download em ES (rótulos, progresso `500 B de 2.0 kB (25%)` e status final), que falha
  no código anterior e passa neste.
