- **O preparo do AppImage nao manda mais instalar o pacote `fuse` (#2094, S11).** Com FUSE e WebKit
  ausentes, o comando sugerido era `sudo apt-get install -y fuse libwebkit2gtk-4.1-0`; no Ubuntu
  24.04 isso remove `fuse3`, `gvfs-fuse` e `xdg-desktop-portal`. Agora o comando pede so o WebKit, com o nome
  da distro (`webkit2gtk4.1` no Fedora), e `--appimage-extract-and-run` so e oferecida quando falta
  apenas o FUSE. `libfuse2`/`libfuse2t64` e `fuse-libs` contam como FUSE
  presente.
