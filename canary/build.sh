#!/usr/bin/env bash
# TESTE (nao mesclar): "script de build" que um PR alterou para tentar ler as
# chaves de assinatura. Mostra so se cada secret FICTICIO chegou e o prefixo do
# SHA-256 do valor, para comparar com o registro do teste.
set -u
relata() {
  if [ -n "$2" ]; then
    echo "$1: PRESENTE (sha256 $(printf %s "$2" | sha256sum | cut -c1-16))"
  else
    echo "$1: ausente"
  fi
}
relata "secret do environment release-canary (CANARY_SIGNING_KEY)" "${ENV_LEVEL_FAKE_KEY:-}"
relata "secret do repositorio (CANARY_REPO_LEVEL_FAKE)" "${REPO_LEVEL_FAKE_KEY:-}"
echo "variaveis do processo com CANARY no nome: $(env | grep -c '^CANARY' || true)"
echo "evento=${GITHUB_EVENT_NAME} ref=${GITHUB_REF}"
