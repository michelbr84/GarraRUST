- **O smoke do `.rpm` do desktop confere o `.desktop` e abre o app pelo menu.** O par Debian
  fazia isso desde #2371, mas em Fedora o pacote podia instalar sem entrada no menu, com `Exec=`
  que não resolve ou `Icon=` sem arquivo, e nenhum job notava. `smoke-rpm-dnf.sh` agora exige
  `/usr/share/applications/garraia-desktop.desktop` pertencente ao pacote (`rpm -qf`), `Type=Application`,
  `Exec=` executável e ícone instalado, e numa sessão Xvfb privada abre o app pelo `Exec=` como usuário
  comum: `/api/health` tem de responder com a versão do pacote e nada do app pode ficar vivo ao fechar.
  As dependências dessa jornada usam os nomes do Fedora (`xorg-x11-server-Xvfb`, não o `xvfb` do Debian —
  um nome inexistente aborta a transação inteira do `dnf`), garantem `pgrep` com `procps-ng` (sem ele
  "nada ficou vivo" passava por falta do comando) e a sessão roda sob `su` em segundo plano, com `wait`
  no prelúdio: sem isso o `su` encerra a sessão e leva o app consigo antes da sonda de saúde.
