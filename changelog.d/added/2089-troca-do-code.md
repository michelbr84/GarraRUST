A troca do `code` por chave no login pelo navegador passou a ter contrato
testado no núcleo (`instalacao::oauth`): `corpo_troca` monta o JSON oficial do
OpenRouter (`code`, `code_verifier`, `code_challenge_method: S256`) recusando
verifier fora do RFC 7636 e `code` vazio/com controle, e `ler_resposta_troca` só
aceita `2xx` com `{"key": ...}`; status de erro, erro no corpo com `200`, chave
ausente/vazia/com espaço e resposta ambígua são recusados com motivo. A chave
devolvida é zerada na memória e o `Debug` a redige (#2089).
