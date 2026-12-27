- **Evidência do Setup soma formatos provados por jobs distintos (#2096/S13)**: o gerador
  `setup_evidence.py` deixava de reprovar quando o mesmo alvo (`tipo`/`plataforma`) vinha de
  relatórios separados, unindo os `artefatos_sha256` de cada fonte. Assim o NSIS e o MSI —
  instalados em runners diferentes — podem compor a evidência `windows/instalacao-limpa` exigida
  pelo portão, sem citar pacote que não foi executado. Duas fontes reivindicando o **mesmo** pacote
  continuam reprovando por ambiguidade, e o portão valida a proveniência de **todas** as fontes
  somadas, não só a primeira.
  A soma vale só para evidência de plataforma: evidência geral (`idiomas`, `modalidades`,
  `canais`, `retomada`) em duas fontes segue reprovando, assim como fontes com `execucao`
  divergente (`real` e `simulado`), para um mock nunca ser apresentado como execução real.
