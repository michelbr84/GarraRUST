- **Suite `flutter` toda pulada nao e mais sucesso no `run_tests` (#1915).** O
  `flutter test` sai com 0 quando todos os testes estao em `skip`; agora isso e
  erro, e o relatorio traz `Tests executed: N` no topo, como no `cargo` e no
  `pytest`.
