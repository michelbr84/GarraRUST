#!/usr/bin/env bash
# update-app-macos.sh — prova o update do Garra Desktop no macOS (#2095/S12).
#
# Instala o `.app` ANTIGO em /Applications, semeia sessao e config do usuario,
# instala o NOVO por cima e exige: versao trocada, arquitetura certa, Node
# privado, config com os mesmos bytes e lida pelo app novo. Depois tenta um DMG
# corrompido (tem de ser recusado sem tocar no app nem na config) e desinstala
# (o dado do usuario fica).
#
# E o corpo unico de `update-macos` (arm64) e `update-macos-intel` (x86_64) em
# `desktop.yml`: a arquitetura muda a origem do DMG antigo, nunca o que se cobra.
#
# Entradas (env, todas obrigatorias):
#   OLD_DMG        DMG da versao anterior
#   OLD_VERSION    versao que o DMG anterior tem de declarar (Info.plist)
#   NEW_DMG        DMG deste run
#   EXPECTED_ARCH  arm64 | x86_64
#
# Destrutivo por desenho: apaga /Applications/garraia-desktop.app e escreve em
# ~/.garraia. So roda no CI.

set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"

[ "${GITHUB_ACTIONS:-}" = "true" ] || { echo "este script mexe em /Applications e ~/.garraia: so roda no GitHub Actions" >&2; exit 2; }

olddmg="${OLD_DMG:?OLD_DMG ausente}"
old_version="${OLD_VERSION:?OLD_VERSION ausente}"
newdmg="${NEW_DMG:?NEW_DMG ausente}"
expected_arch="${EXPECTED_ARCH:?EXPECTED_ARCH ausente}"
new_version="$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -1)"

[ -s "$olddmg" ] || { echo "::error ::DMG antigo ausente ou vazio: $olddmg"; exit 1; }
[ -s "$newdmg" ] || { echo "::error ::DMG novo ausente ou vazio: $newdmg"; exit 1; }
[ -n "$new_version" ] || { echo "::error ::versao do workspace ilegivel em Cargo.toml"; exit 1; }
# Mesma versao dos dois lados provaria substituicao de arquivo, nao update.
[ "$old_version" != "$new_version" ] || { echo "::error ::origem e destino na mesma versao ($new_version): nao e update"; exit 1; }
echo "v$old_version dmg: $(stat -f%z "$olddmg") B | v$new_version dmg: $(stat -f%z "$newdmg") B"

# "Instala" = copia o .app para /Applications (fluxo real do macOS).
appdest="/Applications/garraia-desktop.app"
copy_app_from_dmg() {
  local dmg="$1" mnt; mnt="$(mktemp -d)"
  # `|| exit 1`: dentro de `if ( ... )` o bash desliga o `set -e`, e a recusa do
  # attach tem de parar aqui, antes do `rm -rf` do app instalado.
  hdiutil attach "$dmg" -nobrowse -mountpoint "$mnt" >/dev/null || exit 1
  local app; app="$(find "$mnt" -maxdepth 1 -name '*.app' | head -1)"
  [ -n "$app" ] || { hdiutil detach "$mnt" >/dev/null || true; echo "::error ::.app ausente no dmg $dmg"; exit 1; }
  sudo rm -rf "$appdest"
  sudo cp -R "$app" "$appdest"
  hdiutil detach "$mnt" >/dev/null || true
}

# Le o que ESTA instalado, nao o que o nome do arquivo promete.
confere_instalado() {
  local esperada="$1" versao archs
  versao="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$appdest/Contents/Info.plist")"
  [ "$versao" = "$esperada" ] || { echo "::error ::versao instalada '$versao' != '$esperada'"; exit 1; }
  archs="$(lipo -archs "$appdest/Contents/MacOS/garraia")"
  [ "$archs" = "$expected_arch" ] || { echo "::error ::arquitetura instalada '$archs' != '$expected_arch'"; exit 1; }
  echo "INSTALADO: v$versao ($archs)"
}

copy_app_from_dmg "$olddmg"
confere_instalado "$old_version"
mkdir -p "$HOME/.garraia/whatsapp"
echo "sessao-vinculada" > "$HOME/.garraia/whatsapp/smoke-marker.txt"
# S12 (#2095): o aceite pede que a CONFIG do usuario (prompt, canais,
# persona) sobreviva ao upgrade. O marcador acima prova sessao/dados,
# nao config: um `save()` que regrave defaults depois do `load()`
# passaria nele. Aqui a config real entra ANTES do update, o sha256
# dela e medido, e depois do upgrade o binario INSTALADO tem de
# reportar esse arquivo como usado e os canais dele.
printf 'agent:\n  system_prompt: "smoke-preserva-config"\nchannels:\n  smoke:\n    type: "smoke"\n    enabled: false\nmobile:\n  persona: "smoke-persona"\n' > "$HOME/.garraia/config.yml"
config_antes="$(shasum -a 256 "$HOME/.garraia/config.yml" | awk '{print $1}')"
# atualiza para o novo (.app com bundle) por cima
copy_app_from_dmg "$newdmg"
confere_instalado "$new_version"
node="$appdest/Contents/Resources/node/bin/node"
[ -x "$node" ] || { echo "::error ::node privado ausente apos o update ($node)"; exit 1; }

cleanpath=""
IFS=':'
for p in $PATH; do [ -n "$p" ] || continue; [ -x "$p/node" ] && continue; cleanpath="${cleanpath:+$cleanpath:}$p"; done
unset IFS
out="$(PATH="$cleanpath" GARRAIA_NODE_BIN="" "$appdest/Contents/MacOS/garraia" whatsapp self-test --json || true)"
echo "self-test pos-update: $out"
echo "$out" | tail -1 | jq -e '.self_test=="ok" and .node_origin=="privado"' >/dev/null \
  || { echo "::error ::self-test pos-update nao deu origin=privado + ok"; exit 1; }
[ -f "$HOME/.garraia/whatsapp/smoke-marker.txt" ] || { echo "::error ::a sessao do usuario sumiu no update"; exit 1; }

# S12 (#2095): config preservada — mesmos bytes e, mais importante,
# o binario NOVO continua lendo essa config (prompt/canais/persona).
config_depois="$(shasum -a 256 "$HOME/.garraia/config.yml" | awk '{print $1}')"
if [ "$config_antes" != "$config_depois" ]; then
  echo "::error ::a config do usuario mudou no update ($config_antes -> $config_depois)"; exit 1
fi
# GARRAIA_CONFIG_DIR fixa o diretorio: no runner limpo a escolha
# XDG/~/.garraia depende de qual diretorio existe. O app instalado
# usa o mesmo `~/.garraia` (o diretorio ja existe pelo marcador).
check="$(PATH="$cleanpath" GARRAIA_CONFIG_DIR="$HOME/.garraia" GARRAIA_NODE_BIN="" "$appdest/Contents/MacOS/garraia" config check --json || true)"
echo "config check pos-update: $check"
echo "$check" | jq -e --arg f "$HOME/.garraia/config.yml" \
  '.source.file_used==$f and .summary.channels_count==1' >/dev/null \
  || { echo "::error ::o app novo nao carregou a config preservada (file_used/channels_count)"; exit 1; }
echo "UPDATE OK: v$old_version -> v$new_version ($expected_arch), node privado ativo apos upgrade, sessao do usuario preservada"

# S12 (#2095): caminho de FALHA — um pacote corrompido tem de ser
# RECUSADO sem apagar o app instalado nem a config do usuario. Um
# download interrompido é o caso real; aqui o dmg valido é truncado,
# que é o mesmo artefato invalido que o updater receberia. A tentativa
# roda em subshell porque o passo usa `set -e`: a falha esperada do
# `hdiutil attach` derrubaria o job antes das asercoes.
corrupt="$(mktemp -d)/corrupt.dmg"
head -c 1048576 "$newdmg" > "$corrupt"
app_antes="$(shasum -a 256 "$appdest/Contents/MacOS/garraia" | awk '{print $1}')"
if ( copy_app_from_dmg "$corrupt" ) 2>/tmp/corrupt-err; then
  echo "::error ::dmg corrompido foi aceito como update (validador falha aberto)"; exit 1
fi
app_depois="$(shasum -a 256 "$appdest/Contents/MacOS/garraia" | awk '{print $1}')"
if [ "$app_antes" != "$app_depois" ]; then
  echo "::error ::binario instalado mudou numa tentativa que falhou ($app_antes -> $app_depois)"; exit 1
fi
config_falha="$(shasum -a 256 "$HOME/.garraia/config.yml" | awk '{print $1}')"
if [ "$config_falha" != "$config_depois" ]; then
  echo "::error ::config do usuario mudou numa tentativa que falhou ($config_depois -> $config_falha)"; exit 1
fi
[ -f "$HOME/.garraia/whatsapp/smoke-marker.txt" ] \
  || { echo "::error ::a sessao do usuario sumiu numa tentativa que falhou"; exit 1; }
echo "RECOVERY OK: dmg corrompido recusado, app instalado e config intactos"

# desinstala: apaga o .app, dado do usuario fica
sudo rm -rf "$appdest"
[ ! -e "$appdest" ] || { echo "::error ::.app ainda presente apos desinstalar"; exit 1; }
[ -f "$HOME/.garraia/whatsapp/smoke-marker.txt" ] || { echo "::error ::dado do usuario removido na desinstalacao"; exit 1; }
echo "UNINSTALL OK: .app removido, ~/.garraia/whatsapp preservado"
