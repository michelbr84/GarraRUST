- **`docs/setup-gate.md` volta a descrever o portão que está na `main` (#2096).** O documento
  ainda dizia que o manifesto do candidato é versionado em `release-setup/setup-<versao>.json`,
  que o portão roda com `--artefatos release` e que ligar o portão ao `release.yml` era trabalho
  pendente — o inverso do que a `main` faz desde o staging dedicado (#2226): o manifesto é gerado
  no run sobre `release-setup/artefatos`, o portão lê `release-setup/setup-${VERSION#v}.json` e o
  passo já está ligado antes da publicação. O docstring de `setup_gate.py` tinha o exemplo antigo.
  Registrado também o bloqueio conhecido: o run exige `release-setup/evidencias-<versao>.json` com
  `commit` igual ao SHA do próprio commit do tag e nenhum passo o produz (comentário na #2096).
- **As duas verificações de fiação do portão deixam de passar por acidente.** `test_release_wiring`
  e `test_manifest_wiring` procuravam `--artefatos release`, que continua sendo prefixo de
  `--artefatos release-setup/artefatos`; agora afirmam o diretório encenado. Mutante conferido:
  com `--artefatos release` no workflow, os dois casos falham na asserção alvo.
