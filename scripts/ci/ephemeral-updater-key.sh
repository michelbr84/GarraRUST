#!/usr/bin/env bash
# Chave de updater Tauri DESCARTAVEL para os builds de PR e de CI.
#
# Com `createUpdaterArtifacts` e `pubkey` no tauri.conf.json (#1568) o bundler
# exige uma chave privada para assinar os artefatos de updater. A chave de
# release mora so no environment `release` e nunca chega a PR (docs/releasing.md,
# secao 0.5): este script gera, dentro do runner, um par novo a cada execucao e
# exporta a privada para os steps seguintes do job.
#
# O que sai assinado com ela nao e aceito por nenhum app instalado (a pubkey
# embutida e a de release; o bundler so avisa "does not match the public key",
# o esperado aqui) e o par morre com o runner. Precisa do `cargo tauri` ja
# instalado. Uso, num step depois do "Install Tauri CLI":
#     bash scripts/ci/ephemeral-updater-key.sh
set -euo pipefail

dir="${RUNNER_TEMP:-$(mktemp -d)}/ephemeral-updater-key"
rm -rf "$dir"
mkdir -p "$dir"
cargo tauri signer generate --ci --password "" --write-keys "$dir/key" >/dev/null

key="$(tr -d '\r\n' < "$dir/key")"
if [ -z "$key" ]; then
  echo "::error ::cargo tauri signer generate nao gerou a chave descartavel"
  exit 1
fi
echo "::add-mask::$key"
if [ -n "${GITHUB_ENV:-}" ]; then
  {
    echo "TAURI_SIGNING_PRIVATE_KEY=$key"
    echo "TAURI_SIGNING_PRIVATE_KEY_PASSWORD="
    echo "EPHEMERAL_UPDATER_PUBKEY_FILE=$dir/key.pub"
  } >> "$GITHUB_ENV"
fi
echo "chave de updater descartavel gerada (pubkey em $dir/key.pub); a de release nao esta neste job"
