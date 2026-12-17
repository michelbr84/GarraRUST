- **Passo de instalação deriva formato e escopo do asset oficial (#2085).** O Setup agora decide
  a origem a partir da tabela fechada de assets (`.deb`/`.rpm`/`.msi` por máquina;
  AppImage/NSIS/binário direto por usuário) e só devolve a ação depois de verificar o `.sig`
  publicado — sem assinatura, nenhuma ação nem elevação é planejada. Nome fora da convenção é
  recusado antes de qualquer decisão.
