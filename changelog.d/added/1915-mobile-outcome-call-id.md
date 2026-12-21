- **App mobile le `call_id` e `outcome` dos frames de ferramenta (#1915).** O
  `ChatEvent.tryParse` do Garra Mobile passa a ler o `call_id` de `tool_started`
  e `tool_finished` e o `outcome` classificado de `tool_finished` num enum
  `ToolOutcome` com os mesmos codigos de `DesfechoDaChamada::codigo` (codigo
  desconhecido ou ausente vira `null`, sem derrubar o frame). O chip da
  ferramenta em andamento so some com o `tool_finished` da mesma chamada; sem
  id em algum dos lados o comportamento antigo se mantem. Novo teste
  `garraia-gateway/tests/mobile_desfecho_da_chamada.rs` cobra a paridade dos
  codigos e do `resultObserved` entre o runtime e o app.
