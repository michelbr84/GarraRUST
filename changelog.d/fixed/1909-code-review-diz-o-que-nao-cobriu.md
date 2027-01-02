- **`code_review` diz o que ficou de fora da revisao (#1909, #1915).** Um diff acima de 1000
  linhas era cortado antes de ir ao modelo, e a resposta saia com cara de revisao completa;
  agora o cabecalho diz quantas linhas foram revisadas. Uma resposta que o modelo parou no
  limite de tamanho tambem sai marcada. E um `file_path` que nao existe ou nao e rastreado
  pelo git deixa de responder "no changes found".
