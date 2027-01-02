- **`list_dir` nao mostra mais como vazio o que so nao foi listado (#1909).**
  `pattern` como `**/*.rs`, `test_*.rs` ou `a?.rs` escondia arquivos que existem;
  agora `*` e `?` valem em qualquer posicao, e um `pattern` com caminho
  (`src/*.rs`) e recusado com erro. A resposta avisa quando nenhum arquivo casou,
  quando um subdiretorio nao pode ser lido e quando o limite de profundidade
  deixou diretorios fechados.
