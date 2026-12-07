- **Download retomável e cancelável no núcleo do Desktop (#2085).** Novo módulo
  `garraia-desktop-core::instalacao::download` decide a requisição a partir do parcial
  em disco — retoma do byte existente, pula o download quando o arquivo já tem o tamanho
  esperado e recomeça quando o parcial é maior que o total (arquivo de outra release).
  Cancelar preserva os bytes já baixados para a próxima tentativa, falha de rede mantém
  o progresso, chunk que ultrapassa o total é recusado sem consumir bytes e conteúdo
  recebido depois do cancelamento (ou da conclusão) é rejeitado. "Completo" significa
  pronto para verificar, nunca verificado: integridade continua sendo provada pelo
  verificador de artefato.
