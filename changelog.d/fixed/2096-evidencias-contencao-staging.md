- **`setup_evidence.py` so mede arquivo do proprio staging (#2096).** O nome de
  artefato citado num relatorio e dado, e era juntado ao diretorio sem
  contencao: caminho absoluto, `../` ou subdiretorio faziam o gerador medir o
  sha256 de um arquivo de fora do staging e escreve-lo nas evidencias. Agora so
  vale o nome simples de um arquivo do staging. `status` de tipo errado e
  relatorio ou matriz que nao sao UTF-8 passam a ser recusa (`ErroEvidencia`),
  nao traceback. O teste `test_tipo_fora_da_matriz_reprova` exercitava a guarda
  de duplicata; virou dois testes, um para cada guarda.
