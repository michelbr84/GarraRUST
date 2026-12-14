- **Evidências do Setup passam a ser geradas pelo próprio workflow de release (#2096).**
  O manifesto do Setup já recebia `--evidencias release-setup/evidencias-<versao>.json`,
  mas nenhum passo o produzia: o corte 0.6.0 abortaria sem apontar a causa. O release
  agora encena os pacotes, roda `setup_evidence.py` sobre os relatórios reais de
  `evidencias-brutos/` e só então monta o manifesto. Relatório ausente, de outro commit
  ou citando artefato inexistente reprova o corte, por desenho; a série anterior a 0.6.0
  segue sem esses passos.
