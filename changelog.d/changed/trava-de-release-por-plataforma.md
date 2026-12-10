- **Merge e release com criterios separados: a trava de release exige o resultado macOS do proprio commit.**
  A trava (`scripts/release/verify_commit.py`) passa a ter criterios proprios, alem dos checks
  obrigatorios da branch: uma lista fixa (formato, clippy, testes Linux e Windows, checks de
  seguranca) e a classe dos jobs macOS no SHA da tag. `PASS` publica; falta de runner comprovada
  publica com a observacao "macOS runtime validation is pending" nas notas; falha real, falha de
  configuracao, cancelamento sem prova e check de seguranca reprovado recusam; pendente espera. Assim,
  tirar o macOS dos checks obrigatorios de merge nao deixa uma falha macOS conhecida virar release
  assinada (testes de ponta a ponta com regras de branch sem macOS). O build macOS Intel deixa de
  travar as demais plataformas, como os outros builds macOS. Politica:
  `docs/ci/disponibilidade-de-infraestrutura.md`, secao 6, na `main`.
