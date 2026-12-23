- **O smoke do `.deb` passa a abrir o app instalado pelo `.desktop` (#2094).** O
  script instalava via `apt`, conferia Depends e removia, mas nunca usava o
  launcher instalado. Agora confere o `.desktop` (`dpkg -S`, `Type`, `Exec`,
  `Icon`) e executa o `Exec` como usuario comum dentro de um Xvfb com D-Bus
  privado, exigindo `/api/health` na versao do pacote e nenhum processo vivo
  depois de encerrar.
