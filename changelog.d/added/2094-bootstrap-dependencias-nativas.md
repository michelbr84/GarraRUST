- **O Setup confere as dependências nativas do pacote Linux antes de abrir a janela.** A lista de
  pacotes por formato já existia; faltava a decisão do que fazer quando uma obrigatória não está
  instalada. Agora `instalacao::pacotes_linux::preparo` devolve `Completo` (com as opcionais que só
  degradam recurso) ou `Bloqueado` com o que falta e o comando do gerenciador da distro
  (`apt-get` no `.deb`, `dnf` no `.rpm`), para a UI exibir — nunca executar `sudo`. Nome de pacote
  é comparado exato após normalizar caixa e espaço, então `libgtk-3-dev` não passa por `libgtk-3-0`.
  FUSE não bloqueia o `.AppImage` sozinho: a alternativa `--appimage-extract-and-run` abre o
  assistente sem montar o bundle (ver `docs/setup/matriz-plataformas.md`).
