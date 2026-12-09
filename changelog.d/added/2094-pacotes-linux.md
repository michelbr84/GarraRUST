- **Pacotes Linux gráficos do Setup (#2094).** Novo módulo
  `garraia-desktop-core::instalacao::pacotes_linux` separa o que a release publica hoje do
  que o Setup promete: `.deb` e AppImage do Desktop, mais um `.rpm` que empacota **a CLI** —
  e um `.rpm` de CLI não é Setup gráfico. O módulo responde, só com dados de entrada, quem
  possui os arquivos de cada formato (`dpkg`, `rpm`, ou nenhum no AppImage), quais caminhos
  pertencem ao pacote de CLI e fazem a instalação ser recusada em vez de sobrescrever
  `/usr/bin/garraia`, quando trocar de formato exige remover a instalação anterior, e as
  dependências nativas que a interface precisa declarar antes de abrir (WebKitGTK/GTK no
  deb e no rpm; FUSE e WebKitGTK no AppImage, com a limitação de integração explicada em
  vez de prometida como atalho automático). Arquitetura anunciada continua só x86_64:
  `aarch64` só entra depois de build e teste próprios.
  Os caminhos da CLI sao comparados por componente e incluem o alias `/usr/bin/garra`:
  `/usr/bin/garraia-setup` e livre, `/usr/lib//garraia/app` e da CLI, e caminho relativo ou
  com `.`/`..` e recusado (`CaminhoNaoNormalizado`) em vez de dado como livre.
