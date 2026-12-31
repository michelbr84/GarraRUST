- **`git_diff` nao diz mais que o checkout esta limpo quando o git falhou (#1909).**
  O codigo de saida do git era descartado: `status` fora de um repositorio respondia
  "Working tree limpo" como sucesso. Agora `status` e `diff` que falham saem como erro,
  com o codigo e a causa. No `status`, mudanca ja no indice e conflito de merge ganham
  nome em vez de "Desconhecido". E quando o filtro de segredos tira linhas, a resposta
  diz quantas: antes um arquivo `api_keys.rs` modificado sumia da lista sem aviso.
  O parametro `max_lines`, que o schema ja anunciava, passa a valer: reduz o teto de
  linhas da resposta e nunca o aumenta.
