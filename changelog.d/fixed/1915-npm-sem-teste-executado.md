- **`npm test` sem nenhum teste executado nao e mais sucesso no `run_tests`
  (#1915).** `jest`, `vitest`, `mocha` e `node --test` podem sair com 0 com tudo
  em `skip`; os tres primeiros, tambem sem nada que case com o filtro (ou com
  `--passWithNoTests`). Agora isso e erro, como no `cargo`, no `pytest` e no
  `flutter`. Vale quando o script `test` e um unico comando de um desses
  runners; nos outros casos vale o codigo de saida. No `node --test`, um filtro
  sem correspondencia continua saindo como sucesso.
