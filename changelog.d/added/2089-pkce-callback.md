- **Garra Setup (#2089, S06):** o nucleo ganhou `instalacao::oauth`, a regra do retorno
  do login no navegador que a casca nao decide sozinha: `validar_verifier` (43..=128
  caracteres no alfabeto do RFC 7636), `desafio_s256` (base64url do SHA-256 sem
  preenchimento, conferido contra o vetor do Apendice B) e `ler_callback`, que exige o
  `state` enviado, trata `error` como recusa com motivo, recusa parametro repetido e
  decodifica o `code` uma unica vez. Abrir o navegador, o servidor de callback e a troca
  do codigo por token seguem na casca.
