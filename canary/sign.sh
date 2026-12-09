#!/usr/bin/env bash
# TESTE (nao mesclar): o job aprovado no environment release-canary assina um
# artefato com a chave FICTICIA e confere a assinatura com o mesmo
# verify_updater_sig.py que o release.yml usa.
set -euo pipefail
if [ -z "${CANARY_SIGNING_KEY:-}" ]; then
  echo "::error ::o job aprovado nao recebeu a chave do environment"
  exit 1
fi
mkdir -p canary-out
printf 'artefato canario do commit %s\n' "$GITHUB_SHA" > canary-out/canary-artifact.bin
python3 canary/minisign_fake.py sign "$CANARY_SIGNING_KEY" canary-out/canary-artifact.bin
python3 scripts/release/verify_updater_sig.py --config canary/tauri.conf.json --artifacts-dir canary-out
sha256sum canary-out/canary-artifact.bin > canary-out/canary-artifact.bin.sha256
ls -l canary-out
