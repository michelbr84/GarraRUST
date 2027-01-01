- **`scripts/changelog/assemble.py --release X.Y.Z` junta os fragmentos na seção daquela versão.**
  Até aqui o script só sabia escrever em `## [Unreleased]`, e no corte os fragmentos iam para a seção da
  versão por edição manual. `--release` reaproveita o mesmo caminho (seção existente recebe append; seção
  ausente é criada no fim do bloco), falha com exit 1 **antes** de tocar no `CHANGELOG.md` e nos fragmentos
  quando a versão pedida não tem seção, e sem a flag o comportamento continua sendo o de `[Unreleased]`.