- **Abertura concorrente do `admin.db` deixa de recusar o boot do gateway (#2227).** A troca do
  arquivo para WAL exige lock exclusivo e rodava antes do `busy_timeout` ser aplicado: quando dois
  gateways abriam o mesmo `admin.db` ao mesmo tempo — o caso de dois servidores do harness de teste
  e o de dois processos sobre o mesmo config dir —, uma das aberturas recebia `database is locked`
  na hora e o boot era recusado. A abertura agora serializa no processo, o `busy_timeout` entra
  antes da troca e a troca para WAL e re-tentada por alguns instantes. Foi assim que a `main` ficou
  vermelha em `a36dc753` no job `Gateway Integration (Postgres)`.
