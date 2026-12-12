O passo de instalação do Setup agora deriva formato e escopo do asset oficial
(`.deb`/`.rpm`/`.msi` por máquina; AppImage/NSIS/binário direto por usuário) e só
devolve a ação depois de verificar o `.sig` publicado — sem assinatura, nenhuma
ação (nem elevação) é planejada. Formato fora da convenção é recusado antes de
qualquer decisão.
