- **Staging separado da publicação no `release.yml` (#2096).** O `workflow_dispatch` ganhou o
  input booleano `publish` (desmarcado por padrão): disparar o workflow sem ele constrói, roda o
  portão do Setup e deixa os artefatos — `SHA256SUMS`, `latest.json`, attestation e instaladores —
  como artifacts do run, sem criar tag, Release ou mover o canal estável. O passo `Create Release`
  só executa em push de tag (`v*`) ou com `publish` marcado; o portão do Setup continua
  incondicional nos dois caminhos. `docs/releasing.md` e `docs/setup-gate.md` atualizados.
  Cobertura: `scripts/release/tests/test_staging_dispatch.py` (leitura estática do workflow).
