- **Matriz de plataformas: o `.rpm` do desktop passa a declarar a abertura pelo menu no CI.** A linha do
  `.rpm` dizia "execução gráfica em máquina rpm real pendente" mesmo depois de o `Smoke RPM (fedora 44/45)`
  instalar num Fedora limpo e abrir o app pelo `Exec=` do `.desktop` numa sessão Xvfb, exigindo
  `/api/health` com a versão do pacote. A célula agora separa o que está provado no CI do que continua
  pendente — a janela numa máquina rpm real com sessão gráfica de pessoa — e cita o
  `smoke-rpm-dnf-release`, que bloqueia a publicação do pacote.
