#!/usr/bin/env bash
# Instala o .rpm grafico com o `dnf` de verdade e confere o resultado
# (#2094, S11). Roda DENTRO de um conteiner Fedora descartavel, como root:
# instala e remove pacotes do sistema.
#
# Por que existe: o `Smoke Linux` do desktop.yml so EXTRAI o payload
# (extract-rpm-payload.sh). Isso prova o layout; nao prova que o dnf resolve o
# `Requires`, que o pacote da CLI cede o /usr/bin/garraia sem ficar com dois
# donos, nem que a remocao preserva o dado do usuario.
#
# Uso: smoke-rpm-dnf.sh <garraia-desktop.rpm> <garraia-cli.rpm>
#   1. sistema limpo: instala o pacote grafico, confere e remove;
#   2. sistema com o .rpm da CLI ja publicado: o grafico o substitui.
# Saida: 0 = tudo conferido; 1 = pacote reprovado; 2 = uso/ambiente incompleto.
set -euo pipefail

falha() {
  echo "::error ::$*" >&2
  exit 1
}

if [ "$#" -ne 2 ]; then
  echo "uso: $0 <garraia-desktop.rpm> <garraia-cli.rpm>" >&2
  exit 2
fi
for f in "$1" "$2"; do
  [ -s "$f" ] || { echo "erro: .rpm ausente ou vazio: $f" >&2; exit 2; }
done
for c in dnf rpm ldd; do
  command -v "$c" >/dev/null 2>&1 || { echo "erro: $c ausente (rode num conteiner Fedora)" >&2; exit 2; }
done
[ "$(id -u)" -eq 0 ] || { echo "erro: precisa de root (rode num conteiner descartavel)" >&2; exit 2; }

# O dnf so trata o argumento como arquivo local se for um caminho.
desktop="$(realpath "$1")"
cli="$(realpath "$2")"

APP=/usr/bin/garraia-desktop
SIDECAR=/usr/bin/garraia
LIB=/usr/lib/garraia-desktop
NODE="$LIB/node/bin/node"
MARCADOR="$HOME/.garraia/whatsapp/smoke-marker.txt"

instala() {
  dnf install -y --setopt=install_weak_deps=False "$1" || falha "dnf install reprovou $1"
}

confere_marcador() {
  [ "$(cat "$MARCADOR" 2>/dev/null || true)" = "sessao-vinculada" ] \
    || falha "dado do usuario perdido: $1"
}

confere_instalado() {
  local ligacoes dono saida
  rpm -q garraia-desktop || falha "garraia-desktop nao consta no banco do rpm"
  # Tamanho, digest, modo e dono de cada arquivo contra o manifesto.
  rpm -V garraia-desktop || falha "rpm -V achou diferenca entre o pacote e o disco"

  for f in "$APP" "$SIDECAR" "$NODE"; do
    [ -x "$f" ] || falha "$f ausente ou sem permissao de execucao"
    dono="$(rpm -qf --qf '%{NAME}\n' "$f")" || falha "$f nao pertence a pacote nenhum"
    [ "$dono" = "garraia-desktop" ] || falha "$f pertence a '$dono', esperado garraia-desktop"
  done

  # `ldd` resolve o que o dnf instalou: um soname faltando e a janela que nao abre.
  ligacoes="$(ldd "$APP")" || falha "ldd nao leu $APP"
  case "$ligacoes" in
    *"not found"*) echo "$ligacoes" >&2; falha "biblioteca nao resolvida em $APP" ;;
  esac

  # O conteiner nao tem Node: o self-test so passa com o runtime do pacote.
  ! command -v node >/dev/null 2>&1 || falha "Node global no conteiner: o self-test nao provaria nada"
  saida="$(GARRAIA_NODE_BIN="" "$SIDECAR" whatsapp self-test --json || true)"
  echo "self-test: $saida"
  # Le o JSON com o Node do proprio pacote (o conteiner nao tem jq nem python).
  printf '%s\n' "$saida" | tail -n 1 | "$NODE" -e '
    const r = JSON.parse(require("fs").readFileSync(0, "utf8"));
    const deps = ["@whiskeysockets/baileys", "pino", "sharp"];
    const ok = r.self_test === "ok" && r.node_origin === "privado"
      && deps.every((d) => Object.hasOwn(r.deps ?? {}, d));
    process.exit(ok ? 0 : 1);
  ' || falha "self-test nao satisfez origin=privado + ok + baileys/pino/sharp"
}

remove_e_confere() {
  local sobra
  dnf remove -y garraia-desktop || falha "dnf remove reprovou"
  if rpm -q garraia-desktop >/dev/null 2>&1; then
    falha "garraia-desktop ainda consta no banco do rpm apos a remocao"
  fi
  for f in "$APP" "$SIDECAR"; do
    [ ! -e "$f" ] || falha "$f ainda presente apos a remocao"
  done
  if [ -d "$LIB" ]; then
    sobra="$(find "$LIB" ! -type d)"
    [ -z "$sobra" ] || falha "arquivos do pacote sobraram em $LIB apos a remocao"
  fi
}

mkdir -p "$(dirname "$MARCADOR")"
echo "sessao-vinculada" >"$MARCADOR"

echo "== 1. instalacao limpa"
instala "$desktop"
confere_instalado
confere_marcador "instalacao"
remove_e_confere
confere_marcador "remocao"

echo "== 2. por cima do .rpm da CLI"
instala "$cli"
[ "$(rpm -qf --qf '%{NAME}' "$SIDECAR")" = "garraia" ] || falha "o .rpm da CLI nao instalou $SIDECAR"
instala "$desktop"
if rpm -q garraia >/dev/null 2>&1; then
  falha "pacote garraia da CLI continua instalado: dois donos para $SIDECAR"
fi
confere_instalado
confere_marcador "troca do pacote da CLI"
remove_e_confere
confere_marcador "remocao apos a troca"

echo "SMOKE RPM OK: dnf instala, substitui o pacote da CLI, remove e preserva ~/.garraia"
