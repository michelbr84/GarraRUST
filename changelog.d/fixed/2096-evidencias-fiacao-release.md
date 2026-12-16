- **Evidências do Setup passam a ser geradas pelo próprio workflow de release (#2096).**
  O manifesto do Setup já recebia `--evidencias release-setup/evidencias-<versao>.json`,
  mas nenhum passo o produzia: o corte 0.6.0 abortaria sem apontar a causa. O release
  agora encena os pacotes, busca os relatórios reais de aceite e roda
  `setup_evidence.py` sobre eles antes de montar o manifesto. Os relatórios ficam no
  ref dedicado `evidencias/setup` (um diretório por versão), porque cada relatório
  carrega o commit testado e nenhum commit contém o próprio SHA — versioná-los no
  commit do tag faria o gerador recusar toda entrada. Ref ausente, relatório ausente,
  de outro commit ou citando artefato inexistente reprova o corte, por desenho; a
  série anterior a 0.6.0 segue sem esses passos.
