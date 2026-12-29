- `scripts/release/montar_relatorios_setup.py` monta o diretório de relatórios do Setup a partir de duas
  fontes (artifacts do `desktop.yml` no SHA candidato + relatórios gerais regravados por quem testou) e
  amarra cada arquivo ao SHA. A lista exigida vem do contrato versionado: as 4 evidências gerais de
  `release-setup/matriz-v0.6.0.json` mais os 9 relatórios por plataforma que o `desktop.yml` grava — 13,
  e não 11. O coletor descartável anterior exigia 11 chaves fixas, sem `modalidades` e `canais`: aceitava
  o conjunto incompleto (rc 0, `copiados=11`) e o corte reprovava só no job `release`, com a tag já
  empurrada. Agora relatório de outro commit, chave duplicada, chave ausente ou execução que não foi
  `success` recusam a montagem inteira, sem escrever diretório parcial no ref `evidencias/setup`.
