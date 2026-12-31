- **Setup mede a jornada Local/Online com o proprio binario (#2083).** O portao S13 cobra
  evidencia de `modalidades` com `execucao real|simulado`, mas nao havia produtor: o
  relatorio saia de JSON digitado, que nao prova que um modelo respondeu.
  `scripts/release/setup_modalidades.py` roda `garra ask --json` com o binario do candidato
  e grava o relatorio pelo mesmo emissor do S13. Sucesso exige rc 0, `ok: true` e `answer`
  nao vazio; o resto e gravado como `failure`, nunca como sucesso.
  Guardas contra evidencia inflada: `online` com execucao real exige endpoint remoto e
  `https`; `local` real exige runtime na propria maquina; execucao real sem a credencial do
  provedor e recusada em vez de usar chave inventada.
  Medido no binario 0.5.5: `garra ask --url` e ignorado nos provedores `ollama` e `openai`
  (porta morta respondia pelo 11434 padrao; `openai` ia para api.openai.com). Por isso o
  endpoint vai numa entrada `llm:` de um HOME isolado, e nao na flag — o relatorio passa a
  citar o endpoint que a jornada realmente usou.
  A jornada tambem fixa `GARRAIA_CONFIG_DIR`, porque a CLI le essa variavel e o diretorio
  XDG antes do HOME, e `--provider` troca o tipo da entrada em vez de pular a entrada.
  O coletor de evidencias (`setup_evidence.py`) passa a somar fontes gerais de
  cobertura DISJUNTA com a mesma natureza de execucao: `modalidades` roda uma
  modalidade por invocacao (local e online em relatorios separados) e antes a
  segunda fonte era recusada como duplicada, deixando a promessa incoletavel.
  Fonte repetida ou cobertura sobreposta continua reprovando.
