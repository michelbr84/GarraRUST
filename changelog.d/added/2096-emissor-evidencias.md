- **Evidência do Setup passa a ter um emissor validado (#2096, S13).** O gerador
  `setup_evidence.py` compõe `evidencias-<versao>.json` a partir de relatórios por
  plataforma, mas nada produzia esses relatórios — o testador teria de editar JSON à
  mão, e JSON manual não mede hash, não valida o tipo contra a matriz e aceita citar
  pacote que nunca existiu. Agora `scripts/release/setup_evidence_report.py` grava o
  relatório de uma execução real e recusa, antes de escrever: SHA que não é o inteiro
  de 40 hex, tipo fora da matriz para aquela plataforma, plataforma fora da matriz,
  artefato citado ausente no diretório encenado, `idiomas`/`modalidades`/`canais` sem
  cobertura e status fora de `success`/`failure`/`skipped`. O status gravado é o
  resultado real — uma falha é registrada como falha e quem reprova é o portão.
  14 testes novos, incluindo o fluxo completo emissor → gerador (10 evidências,
  sha256 medido do arquivo) e a reprovação de status `failure`; suíte de
  `scripts/release/tests` com 227 verdes. Documentado em `docs/setup-gate.md`.
  Não substitui a evidência física de assinatura/instalação/upgrade (#2093–#2095).
