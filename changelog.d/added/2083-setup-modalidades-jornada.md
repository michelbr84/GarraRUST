feat(setup): jornada Local/Online medida pelo próprio binário

O portão S13 cobra evidência de `modalidades` com `execucao real|simulado`, mas
não havia produtor: o relatório saía de JSON digitado, que não prova que um
modelo respondeu.

`scripts/release/setup_modalidades.py` roda `garra ask --json` com o binário do
candidato e grava o relatório pelo mesmo emissor do S13. Sucesso exige rc 0,
`ok: true` e `answer` não vazio; o resto é gravado como `failure`, nunca como
sucesso.

Guardas contra evidência inflada: `online` com execução real exige endpoint
remoto e `https`; `local` real exige runtime na própria máquina; execução real
sem a credencial do provedor é recusada em vez de usar chave inventada.

Medido no binário 0.5.5: `garra ask --url` é ignorado nos provedores `ollama` e
`openai` (porta morta respondia pelo 11434 padrão; `openai` ia para
api.openai.com). Por isso o endpoint vai numa entrada `llm:` de um HOME
isolado, e não na flag — o relatório passa a citar o endpoint que a jornada
realmente usou.
