- O corpo da troca do `code` do OAuth do OpenRouter (`corpo_troca`) passa a
  voltar em `Zeroizing<String>`, montado direto nele com capacidade exata e
  sem `serde_json::Value` intermediario, para que o `code_verifier` do PKCE
  nao deixe copias sem zerar no heap (#2272).
