- **A trava de release so aceita resultado de check vindo do GitHub Actions (#2146).** Um commit
  status ou um check run de outro app com o nome de um check obrigatorio nao conta mais, nem
  substitui uma reprovacao real; os checks obrigatorios de `main` e `maint/**` tambem passam a
  exigir essa origem no proprio ruleset.
