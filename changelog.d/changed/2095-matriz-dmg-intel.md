- A matriz de plataformas passa a declarar o DMG Intel que o CI já produz e executa
  (`build-macos-intel-bundles` em `macos-15-intel` + `smoke-macos-intel`), em vez de
  marcá-lo como pendente "sem job Intel". O `check_plataformas.py` ganha as âncoras
  desses jobs e do nome estável do artefato; o teste do gate reprova a linha que
  nega o job. `docs/installation.md` explica que releases até `v0.5.4` subiram o nome
  cru do bundler e que o DMG Intel ainda não está em release publicada (#2095).
