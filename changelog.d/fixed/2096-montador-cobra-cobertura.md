- **Montador dos relatórios do Setup cobra a cobertura da promessa (#2096).** O
  `scripts/release/montar_relatorios_setup.py` montava o diretório completo com
  `modalidades` cobrindo só `local` ou `canais` cobertos só por execução
  simulada; o portão `setup_gate.py` reprovaria depois com
  `PROMESSA_NAO_COBERTA`/`PROMESSA_SO_SIMULADA` no job `release`, com a tag já
  empurrada. O montador agora lê `release-setup/promessas-v0.6.0.json` (mesma
  regra do portão) e recusa o conjunto antes de escrever, sem gravar diretório
  parcial. Evidência em um
  arquivo por item (`modalidades-local.json` e `modalidades-online.json`, como o
  `setup_modalidades.py` grava) é somada com a regra do `setup_evidence.py`.
