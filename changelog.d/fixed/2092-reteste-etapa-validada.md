- **Reteste do teste de conversa deixa de cair em `EstadoInvalido` (#2092).** Com a etapa ja em
  `Validado`, refazer o teste recusava a prova nova com `EstadoInvalido { TesteConversa, Validado }`,
  entao quem precisasse refazer a conversa (troca de chat ou de canal) ficava travado sem sair do
  estado. `validar_teste_conversa` agora aceita a etapa `Validado`, substitui a prova anterior pela
  fresca e, se a nova conversa for recusada, mantem a validacao que ja existia em vez de derrubar o
  Setup.
