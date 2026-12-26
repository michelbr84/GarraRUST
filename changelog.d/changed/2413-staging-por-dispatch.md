- **Ensaio de staging do `release.yml` volta a existir: dispatch sem `publish` constrói a branch.**
  O portão (`scripts/release/verify_commit.py`) recusava qualquer `workflow_dispatch`, embora o
  runbook §1.5 o descrevesse como staging. Agora ele distingue os eventos: `push` de tag `v*`
  continua sendo o caminho de publicação completo (tag aponta para o commit, merge de PR,
  aprovações, checks); `workflow_dispatch` só vale como staging e só com `publish` desmarcado —
  exige que a branch pedida exista no remoto e esteja no commit do run e, quando ela é de release
  (`main`/`maint/*`), os checks obrigatórios dela verdes no próprio commit; dispatch com `publish`
  marcado é recusado. O job `release` (environment `release`, que só aceita tags `v*`) fica no
  caminho de publicação, então um staging entrega os artifacts dos builds do run, sem tag,
  Release, `latest.json` ou mudança do canal. Teste de ponta a ponta executa o portão com
  `--event workflow_dispatch` (issue #2413).
