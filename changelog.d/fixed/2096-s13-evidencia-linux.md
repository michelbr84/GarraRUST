- **Evidência do Setup para linux sai do próprio workflow (#2096/S13)**: `smoke-linux`
  executa `.deb`, AppImage e `.rpm` num runner virgem e agora emite
  `linux-instalacao-limpa.json` citando **os três** pacotes encenados; `update-linux`
  (que não tinha checkout) emite `linux-atualizacao.json` do upgrade real v0.4.9 →
  pacote do run. Antes disso o portão reprovava `linux/x86_64` por
  `EVIDENCIA_FORMATO_AUSENTE` — a evidência citava só deb+rpm e o AppImage nunca era
  provado. Os testes de ligação reprovam se o emissor sair do job, vier antes do teste
  real ou for tolerante a falha.
  Os dois relatórios sobem como artefato do run (`garraia-setup-evidencias-linux*`): sem o
  upload eles sumiam com o runner.
