#!/usr/bin/env bash
# Instala o .deb grafico com `dpkg`/`apt` de verdade e confere o resultado
# (#2094, S11). Roda DENTRO de um conteiner Debian/Ubuntu descartavel, como
# root: instala e remove pacotes do sistema.
#
# Por que existe: o `Smoke Linux` do desktop.yml so EXTRAI o .deb com
# `dpkg-deb -x`. Isso prova o layout; nao prova que o `Depends` resolve nos
# repositorios da distro, que os arquivos passam a pertencer ao pacote, que o
# .deb grafico substitui o .deb da CLI ja publicado sem deixar dois donos de
# /usr/bin/garraia, nem que a remocao preserva o dado do usuario. O lado RPM ja
# tinha essa prova (`smoke-rpm-dnf.sh`, #2364); este e o par Debian.
#
# Uso: smoke-deb-dpkg.sh <garraia-desktop.deb> <garraia-cli.deb>
#   1. sistema limpo: instala o pacote grafico, confere e remove;
#   2. sistema com o .deb da CLI ja publicado: o grafico o substitui.
# Saida: 0 = tudo conferido; 1 = pacote reprovado; 2 = uso/ambiente incompleto.
set -euo pipefail

falha() {
  echo "::error ::$*" >&2
  exit 1
}

if [ "$#" -ne 2 ]; then
  echo "uso: $0 <garraia-desktop.deb> <garraia-cli.deb>" >&2
  exit 2
fi
for f in "$1" "$2"; do
  [ -s "$f" ] || { echo "erro: .deb ausente ou vazio: $f" >&2; exit 2; }
done
for c in dpkg dpkg-query apt-get ldd; do
  command -v "$c" >/dev/null 2>&1 || { echo "erro: $c ausente (rode num conteiner Debian/Ubuntu)" >&2; exit 2; }
done
[ "$(id -u)" -eq 0 ] || { echo "erro: precisa de root (rode num conteiner descartavel)" >&2; exit 2; }

# O apt so trata o argumento como arquivo local se for um caminho.
desktop="$(realpath "$1")"
cli="$(realpath "$2")"

export DEBIAN_FRONTEND=noninteractive

APP=/usr/bin/garraia-desktop
SIDECAR=/usr/bin/garraia
LIB=/usr/lib/garraia-desktop
NODE="$LIB/node/bin/node"
MARCADOR="$HOME/.garraia/whatsapp/smoke-marker.txt"

apt-get update -q

# `apt-get install ./arquivo.deb` resolve o Depends nos repositorios da distro
# e remove o pacote em conflito — e exatamente o caminho do usuario que abre o
# .deb pelo gerenciador de arquivos.
instala() {
  apt-get install -y --no-install-recommends "$1" || falha "apt-get install reprovou $1"
}

instalado() {
  # `dpkg -s` sai 0 tambem para "deinstall ok config-files"; o que prova
  # instalacao e a linha Status. Sem isso, um pacote removido pela metade
  # passaria por instalado (ou por ausente) sem ninguem perceber.
  dpkg-query -W -f='${Status}' "$1" 2>/dev/null | grep -q "install ok installed"
}

confere_marcador() {
  [ "$(cat "$MARCADOR" 2>/dev/null || true)" = "sessao-vinculada" ] \
    || falha "dado do usuario perdido: $1"
}

confere_instalado() {
  local ligacoes dono saida
  instalado garraia-desktop || falha "garraia-desktop nao consta como instalado no dpkg"
  # Tamanho, digest e modo de cada arquivo contra o manifesto do pacote.
  dpkg -V garraia-desktop || falha "dpkg -V achou diferenca entre o pacote e o disco"

  for f in "$APP" "$SIDECAR" "$NODE"; do
    [ -x "$f" ] || falha "$f ausente ou sem permissao de execucao"
    dono="$(dpkg -S "$f" 2>/dev/null | cut -d: -f1)" || falha "$f nao pertence a pacote nenhum"
    [ "$dono" = "garraia-desktop" ] || falha "$f pertence a '$dono', esperado garraia-desktop"
  done

  # `ldd` resolve o que o apt instalou: uma biblioteca faltando e a janela que
  # nao abre numa distro limpa.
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
  apt-get remove -y garraia-desktop || falha "apt-get remove reprovou"
  if instalado garraia-desktop; then
    falha "garraia-desktop ainda consta como instalado apos a remocao"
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

echo "== 2. por cima do .deb da CLI"
instala "$cli"
instalado garraia || falha "o .deb da CLI nao instalou o pacote garraia"
[ "$(dpkg -S "$SIDECAR" 2>/dev/null | cut -d: -f1)" = "garraia" ] \
  || falha "o .deb da CLI nao instalou $SIDECAR"
instala "$desktop"
# `Provides` sozinho deixaria os DOIS pacotes instalados disputando o mesmo
# /usr/bin/garraia. O grafico declara Conflicts + Replaces: se o pacote da CLI
# sobreviveu, o upgrade esta quebrado e o proximo `garraia` seria o binario
# errado.
if instalado garraia; then
  falha "pacote garraia da CLI continua instalado: dois donos para $SIDECAR"
fi
confere_instalado
confere_marcador "troca do pacote da CLI"
remove_e_confere
confere_marcador "remocao apos a troca"

echo "SMOKE DEB OK: apt resolve Depends, dono unico de $SIDECAR, dado do usuario preservado"
