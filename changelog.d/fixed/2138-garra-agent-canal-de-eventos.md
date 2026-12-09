- **O `garra_agent` nao trava mais em resposta longa (#2138).** Os eventos
  do turno iam para um canal limitado (512) que so era drenado depois do turno; o
  runtime espera cada envio, texto incluido, entao o 513o evento travava o
  produtor com o modelo ja tendo respondido e a chamada morria no `timeout`. Com
  um modelo local a ~150 tokens/s isso pegava quase toda resposta final. O turno e
  o dreno agora rodam juntos (`agente_mcp.rs`).
