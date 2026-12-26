- **`run_tests` nao chama de sucesso uma suite em que nenhum teste rodou
  (#1915).** `cargo test <filtro>` sai com codigo 0 quando nada casa com o
  filtro ou quando o teste casado e `#[ignore]`, e a ferramenta devolvia isso
  como sucesso: o agente podia afirmar que o teste passou. Agora o resultado e
  erro e diz que nada foi executado. Toda suite `cargo` traz no topo a linha
  `Tests executed: N`, com ignorados e filtrados a parte. Alvo com runner
  proprio (`harness = false`) nao entra na contagem e nao vira erro.
- **O resumo do `run_tests` sobrevive ao corte da saida.** Acima de 64 KB so o
  comeco era guardado, e sumia justamente a linha que diz se a suite passou.
