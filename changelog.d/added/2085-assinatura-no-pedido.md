- **Pedido de download carrega a assinatura publicada (#2085).** O resolver do Setup passa a
  devolver, além do asset e do `.sha256`, a URL canônica do `.sig` Minisign irmão quando a
  release o publica. Ausência não é erro nesse passo — o download segue, e a recusa de executar
  sem prova de autoria continua no passo autenticado (`AssinaturaAusente`). Presença exige
  unicidade e URL exatamente canônica da release oficial: `.sig` duplicado ou apontando para
  outro host aborta a resolução em vez de escolher. Cobertura: `instalacao::artefato_tests` e
  `instalacao::resolver_tests` (mutante sem a checagem de URL morto).
