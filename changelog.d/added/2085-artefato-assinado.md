- **O Setup so executa (e so eleva) um artefato cuja assinatura Minisign foi conferida (#2085).**
  `instalacao::aplicacao_autenticada` liga o download verificado ao plano de instalacao: a
  assinatura publicada e' verificada sobre o **arquivo em disco** (streaming BLAKE2b, sem carregar
  o artefato inteiro) antes de `comando_de_instalacao` decidir qualquer coisa. Artefato sem `.sig`,
  com assinatura de outro conteudo ou alterado depois de assinado e' recusado com erro nomeado
  (`AssinaturaAusente`/`Assinatura`), e nenhuma acao — elevada ou nao — e' produzida.
