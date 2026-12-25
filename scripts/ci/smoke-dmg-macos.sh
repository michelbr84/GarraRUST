#!/usr/bin/env bash
# smoke-dmg-macos.sh — monta o .dmg do Garra Desktop e confere o CONTEUDO.
#
# Antes desta sonda o CI só provava tamanho > 0 (#2095/S12): um DMG com `.app`
# de outro productName, sem o sidecar `garraia`, sem o runtime Node ou com
# versão errada no Info.plist passava verde. Aqui o disco é montado
# somente-leitura, o `.app` é localizado, e os campos que sustentam o aceite da
# matriz são conferidos: nome do bundle, executável principal, sidecar,
# resources (Node privado + bridge do WhatsApp), versão do Info.plist,
# arquitetura dos binários e presença de assinatura de código.
#
# Uso:
#   ./scripts/ci/smoke-dmg-macos.sh [caminho.dmg]
#   DMG=... EXPECTED_ARCH=x86_64 ./scripts/ci/smoke-dmg-macos.sh
#
# Entradas (env, com default):
#   DMG            caminho do .dmg (ou 1o argumento)
#   EXPECTED_APP   default: garraia-desktop (productName do tauri.conf.json)
#   EXPECTED_ARCH  opcional: aarch64|x86_64; sem valor, apenas imprime
#   EXPECTED_VERSION opcional: default lido do Cargo.toml do workspace
#
# Contrato de saida: 0 = DMG valido; 1 = conteudo reprovado; 2 = ambiente
# incompleto (sem hdiutil — este script so roda em macOS).
#
# Nao abre a GUI: lancar janela/primeira abertura em Mac fisico esta declarado
# como NAO executado (decisao do dono de 22/12/2026, sem teste de execucao em
# Mac). O que o CI pode provar, ele prova aqui: o DMG montado e conferido e a
# copia INSTALADA executa o sidecar com o Node privado do pacote.

set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"

dmg="${DMG:-${1:-}}"
expected_app="${EXPECTED_APP:-garraia-desktop}"
expected_arch="${EXPECTED_ARCH:-}"

fail() {
  echo "SMOKE DMG FALHOU: $*" >&2
  exit 1
}

if ! command -v hdiutil >/dev/null 2>&1; then
  echo "SMOKE DMG INCOMPLETO: hdiutil ausente (este smoke roda em macOS)" >&2
  exit 2
fi

if [ -z "$dmg" ] && [ -d "${RUNNER_TEMP:-}/bundles" ]; then
  shopt -s nullglob
  candidatos=("${RUNNER_TEMP}"/bundles/*.dmg)
  shopt -u nullglob
  if [ ${#candidatos[@]} -eq 1 ]; then
    dmg="${candidatos[0]}"
  elif [ ${#candidatos[@]} -gt 1 ]; then
    # Mais de um DMG sem escolha explicita e ambiguo: reprova em vez de
    # adivinhar qual arquitetura foi construida.
    fail "varios DMGs em ${RUNNER_TEMP}/bundles e nenhum DMG= informado: ${candidatos[*]}"
  fi
fi

[ -n "$dmg" ] || fail "nenhum .dmg informado (env DMG ou 1o argumento)"
[ -s "$dmg" ] || fail "DMG ausente ou vazio: $dmg"

expected_version="${EXPECTED_VERSION:-}"
if [ -z "$expected_version" ]; then
  expected_version="$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -1)"
fi
[ -n "$expected_version" ] || fail "versao esperada desconhecida (Cargo.toml do workspace)"

mount_point="$(mktemp -d "${RUNNER_TEMP:-/tmp}/dmg-mount.XXXXXX")"
montado=0
instalado=""
limpar() {
  if [ "$montado" = "1" ]; then
    hdiutil detach "$mount_point" -force >/dev/null 2>&1 || true
  fi
  rmdir "$mount_point" 2>/dev/null || true
  [ -n "$instalado" ] && rm -rf "$instalado" 2>/dev/null || true
}
trap limpar EXIT

echo "==> Montando $dmg somente-leitura"
hdiutil attach "$dmg" -readonly -nobrowse -noautoopen -mountpoint "$mount_point" >/dev/null \
  || fail "hdiutil attach falhou (DMG corrompido?)"
montado=1

shopt -s nullglob
apps=("$mount_point"/*.app)
shopt -u nullglob
[ ${#apps[@]} -eq 1 ] || fail "esperado exatamente 1 .app no DMG, encontrados ${#apps[@]}"
app="${apps[0]}"
app_nome="$(basename "$app" .app)"
[ "$app_nome" = "$expected_app" ] || fail "productName divergente: '$app_nome' != '$expected_app'"

exe="$app/Contents/MacOS/$expected_app"
[ -x "$exe" ] || fail "executavel principal ausente: $exe"

sidecar="$app/Contents/MacOS/garraia"
[ -x "$sidecar" ] || fail "sidecar 'garraia' ausente em Contents/MacOS (externalBin)"

node="$app/Contents/Resources/node/bin/node"
[ -x "$node" ] || fail "runtime Node privado ausente: Contents/Resources/node/bin/node"

bridge="$app/Contents/Resources/bridge-whatsapp/package.json"
[ -f "$bridge" ] || fail "bridge do WhatsApp ausente: Contents/Resources/bridge-whatsapp/package.json"

config="$app/Contents/Resources/resources/config.default.yml"
[ -f "$config" ] || fail "config default ausente: Contents/Resources/resources/config.default.yml"

plist="$app/Contents/Info.plist"
[ -f "$plist" ] || fail "Info.plist ausente no bundle"
versao="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$plist")" \
  || fail "CFBundleShortVersionString ilegivel"
[ "$versao" = "$expected_version" ] || fail "versao do bundle '$versao' != workspace '$expected_version'"
bundle_id="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$plist")" \
  || fail "CFBundleIdentifier ilegivel"
[ -n "$bundle_id" ] || fail "CFBundleIdentifier vazio"

# Piso de macOS (#2095): o default do Tauri e 10.13, mas o Node embutido carrega
# so em 13.5+ (medido no DMG da v0.5.5: `minos 13.5.0`). O bundle tem de declarar
# o mesmo piso do `tauri.conf.json`; o valor esperado e lido da fonte, nunca
# repetido aqui — assim mudar o config e conferido pelo artefato.
tauri_conf="$root/crates/garraia-desktop/src-tauri/tauri.conf.json"
esperado_piso="${EXPECTED_MACOS_MIN:-}"
if [ -z "$esperado_piso" ]; then
  esperado_piso="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["bundle"]["macOS"]["minimumSystemVersion"])' "$tauri_conf")" \
    || fail "bundle.macOS.minimumSystemVersion ilegivel em $tauri_conf"
fi
[ -n "$esperado_piso" ] || fail "bundle.macOS.minimumSystemVersion ausente em $tauri_conf"
piso="$(/usr/libexec/PlistBuddy -c 'Print :LSMinimumSystemVersion' "$plist")" \
  || fail "LSMinimumSystemVersion ilegivel no Info.plist"
[ "$piso" = "$esperado_piso" ] \
  || fail "piso macOS do bundle '$piso' != '$esperado_piso' (tauri.conf.json minimumSystemVersion)"
echo "    LSMinimumSystemVersion=$piso"


for bin in "$exe" "$sidecar" "$node"; do
  archs="$(lipo -archs "$bin" 2>/dev/null || file "$bin")"
  echo "    $(basename "$bin"): $archs"
  if [ -n "$expected_arch" ]; then
    case "$expected_arch" in
      aarch64|arm64) echo "$archs" | grep -Eq 'arm64' || fail "$bin sem arm64 ($archs)" ;;
      x86_64|amd64)  echo "$archs" | grep -Eq 'x86_64' || fail "$bin sem x86_64 ($archs)" ;;
      *) fail "EXPECTED_ARCH desconhecida: $expected_arch" ;;
    esac
  fi
done

# Assinatura: presenca e integridade. Developer ID/hardened runtime/notarizacao
# sao criterio de DISTRIBUICAO (release com environment `release`), nao deste
# smoke de PR — o job de PR usa chave de updater efemera e build local.
if codesign --verify --strict "$app" >/dev/null 2>&1; then
  assinatura="ok"
else
  assinatura="sem-assinatura-valida"
fi
echo "    codesign --verify: $assinatura"
# `sed -E`: o sed do macOS (BSD) nao entende `\|` em regex basica, e a linha saia
# vazia sem erro. O valor vai junto do campo — so o nome nao e evidencia.
codesign -dv --verbose=2 "$app" 2>&1 \
  | sed -nE 's/^((Authority|TeamIdentifier|Signature)=.*)$/    \1/p' || true

# Instalacao-limpa (#2095/S12): montar e conferir o conteudo prova o pacote, nao
# a copia instalada. Copia o `.app` para um diretorio gravavel — o que o usuario
# faz ao arrastar do DMG —, esconde TODO Node global do PATH e roda o sidecar
# instalado: `garraia whatsapp self-test --json`. Exige `node_origin ==
# "privado"` (runtime do pacote, nunca o do PATH) e `self_test == ok`.
# A GUI (primeira abertura em tela) segue declarada como NAO executada.
echo "==> Instalacao-limpa: copiando o .app fora do disco somente-leitura"
instalado="$(mktemp -d "${RUNNER_TEMP:-/tmp}/dmg-instalado.XXXXXX")"
app_instalado="$instalado/$app_nome.app"
ditto "$app" "$app_instalado" || fail "ditto falhou ao copiar o .app do DMG"
sidecar_instalado="$app_instalado/Contents/MacOS/garraia"
[ -x "$sidecar_instalado" ] || fail "sidecar ausente na copia instalada: $sidecar_instalado"

# PATH sem Node global/npm/Homebrew: o sidecar tem de resolver o runtime privado
# do pacote, como na instalacao do usuario final.
path_original="$PATH"
PATH="/usr/bin:/bin:/usr/sbin:/sbin"
unset NODE_PATH NODE_OPTIONS npm_config_prefix NODE_ENV
HOME="$instalado/home"
mkdir -p "$HOME"
selftest="$instalado/selftest.json"
erro_selftest="$instalado/selftest.err"

echo "==> self-test do sidecar instalado (PATH sem Node global)"
"$sidecar_instalado" whatsapp self-test --json >"$selftest" 2>"$erro_selftest" &
pid_selftest=$!
espera=0
while kill -0 "$pid_selftest" 2>/dev/null && [ "$espera" -lt 300 ]; do
  sleep 1
  espera=$((espera + 1))
done
if kill -0 "$pid_selftest" 2>/dev/null; then
  kill -9 "$pid_selftest" 2>/dev/null || true
  wait "$pid_selftest" 2>/dev/null || true
  fail "TIMEOUT (300 s) no self-test do sidecar instalado"
fi
rc_selftest=0
wait "$pid_selftest" || rc_selftest=$?
if [ "$rc_selftest" -ne 0 ]; then
  cat "$erro_selftest" >&2 || true
  fail "self-test do sidecar instalado saiu com codigo $rc_selftest"
fi
PATH="$path_original"

origem="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1])).get("node_origin",""))' "$selftest")" \
  || fail "self-test ilegivel: $selftest"
estado="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1])).get("self_test",""))' "$selftest")" \
  || fail "self-test ilegivel: $selftest"
[ "$origem" = "privado" ] || fail "node_origin '$origem' != privado: sidecar usou Node do PATH, nao o runtime do pacote"
[ "$estado" = "ok" ] || fail "self_test '$estado' != ok no sidecar instalado"
echo "    instalacao-limpa: node_origin=$origem self_test=$estado"

echo "SMOKE DMG OK"
echo "   dmg=$dmg"
echo "   app=$app_nome bundle_id=$bundle_id versao=$versao"
echo "   assinatura=$assinatura arch_esperada=${expected_arch:-<nao exigida>}"
echo "   instalacao=node_origin:$origem self_test:$estado"
