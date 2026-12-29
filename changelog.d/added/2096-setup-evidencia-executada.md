- `scripts/release/setup_evidencia_executada.py` roda a suite das evidências gerais que já têm
  automação (`idiomas` pelo Playwright e `retomada` pela suite do `garraia-desktop-core`) e grava o
  relatório do Setup com o código de saída real: `success` só quando o suite passa, `failure` quando
  falha. Antes, o operador rodava o teste e depois digitava `--status success` no emissor, então o
  relatório publicado no ref `evidencias/setup` não provava que algo tinha rodado. O `detalhe` guarda
  o comando, o `rc` e a última linha da saída com valores parecidos com credencial redigidos,
  inclusive quando o valor vem entre aspas com espaço dentro.
