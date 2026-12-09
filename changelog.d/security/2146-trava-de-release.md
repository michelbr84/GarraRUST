- **A release so publica commit de branch protegida com os checks obrigatorios verdes (#2146).**
  O `release.yml` ganha um primeiro job, `verify-release-commit`, do qual todos os outros
  dependem: o commit da tag tem de estar em `main` ou `maint/*`, a branch tem de exigir PR,
  bloquear force push e exclusao e listar checks obrigatorios (lidos das regras efetivas do
  GitHub), e cada um desses checks tem de ter passado no proprio commit. Tags `v*` so podem
  ser criadas, movidas ou apagadas por administrador, e as branches `maint/**` tem as mesmas
  regras da `main`; `ci.yml`, `security-gate-bola.yml` e `codeql.yml` disparam para elas.
