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
#   2. sistema com o .deb da CLI ja publicado: o grafico o substitui;
#   3. upgrade de versao: instala uma versao anterior montada do proprio .deb e
#      atualiza para o .deb sob teste (o caminho de quem ja tem o pacote).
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
for c in dpkg dpkg-deb dpkg-query apt-get ldd; do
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
LAUNCHER=/usr/share/applications/garraia-desktop.desktop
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

# A entrada do menu de aplicativos: e por ela que o usuario abre o app depois
# de instalar. Um .desktop ausente, com `Exec=` que nao resolve ou `Icon=` sem
# arquivo instalado nao e "abre pelo gerenciador" — instala e some do menu.
confere_launcher() {
  local tipo exec_ cmd icone
  [ -f "$LAUNCHER" ] || falha "o pacote nao instalou $LAUNCHER (app fora do menu)"
  [ "$(dpkg -S "$LAUNCHER" 2>/dev/null | cut -d: -f1)" = "garraia-desktop" ] \
    || falha "$LAUNCHER nao pertence ao pacote garraia-desktop"
  tipo="$(sed -n 's/^Type=//p' "$LAUNCHER" | head -1)"
  [ "$tipo" = "Application" ] || falha "launcher sem Type=Application (lido: '$tipo')"
  exec_="$(sed -n 's/^Exec=//p' "$LAUNCHER" | head -1)"
  cmd="${exec_%% *}"
  [ -n "$cmd" ] || falha "launcher sem Exec="
  case "$cmd" in
    /*) [ -x "$cmd" ] || falha "Exec do launcher nao e executavel: $cmd" ;;
    *) command -v "$cmd" >/dev/null 2>&1 || falha "Exec do launcher nao resolve no PATH: $cmd" ;;
  esac
  icone="$(sed -n 's/^Icon=//p' "$LAUNCHER" | head -1)"
  [ -n "$icone" ] || falha "launcher sem Icon="
  case "$icone" in
    /*) [ -s "$icone" ] || falha "Icon do launcher aponta para arquivo ausente: $icone" ;;
    *)
      find /usr/share/icons -type f -name "$icone.*" | grep -q . \
        || falha "Icon do launcher '$icone' nao tem arquivo instalado em /usr/share/icons"
      ;;
  esac
}

# Jornada do gerenciador: pessoa comum clica no icone -> o gerenciador executa
# o `Exec=` do .desktop numa sessao grafica -> o app sobe com o sidecar.
# Nao usa root: root e outra jornada. Xvfb da o display; usuario `tester` com
# HOME propria isola o dado.
abre_pelo_launcher() {
  local exec_ cmd versao_pacote vgw saude app_pid xvfb
  apt-get install -y -qq --no-install-recommends xvfb dbus-x11 curl >/dev/null \
    || falha "nao foi possivel instalar xvfb/dbus-x11/curl para a jornada grafica"
  id tester >/dev/null 2>&1 || useradd -m -s /bin/bash tester
  install -d -o tester -g tester /tmp/smoke-home
  exec_="$(sed -n 's/^Exec=//p' "$LAUNCHER" | head -1)"
  cmd="${exec_%% *}"
  versao_pacote="$(dpkg-query -W -f='${Version}' garraia-desktop)"
  versao_pacote="${versao_pacote%%-*}"

  Xvfb :99 -screen 0 1280x800x24 >/tmp/smoke-xvfb.log 2>&1 &
  xvfb=$!
  for _ in $(seq 1 30); do
    [ -S /tmp/.X11-unix/X99 ] && break
    kill -0 "$xvfb" 2>/dev/null || break
    sleep 0.5
  done
  [ -S /tmp/.X11-unix/X99 ] || falha "Xvfb nao abriu :99: $(tail -3 /tmp/smoke-xvfb.log 2>/dev/null | tr '\n' ' ')"

  su - tester -c "export DISPLAY=:99 HOME=/tmp/smoke-home; \
    export PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin; \
    eval \"\$(dbus-launch --sh-syntax)\"; \
    $cmd >/tmp/smoke-desk.out 2>/tmp/smoke-desk.err & echo \$! >/tmp/smoke-desk.pid"
  app_pid="$(cat /tmp/smoke-desk.pid 2>/dev/null || true)"

  saude=""
  for _ in $(seq 1 90); do
    saude="$(curl -fsS -m 2 http://127.0.0.1:3888/api/health 2>/dev/null || true)"
    [ -n "$saude" ] && break
    sleep 1
  done
  vgw="$(printf '%s' "$saude" | "$NODE" -e '
    let s = "";
    process.stdin.on("data", (d) => (s += d)).on("end", () => {
      try { console.log(String(JSON.parse(s).version ?? "")); } catch { console.log(""); }
    });
  ' 2>/dev/null || true)"
  [ "$vgw" = "$versao_pacote" ] \
    || falha "app aberto pelo launcher sem /api/health do pacote (esperado '$versao_pacote', lido '$vgw'); stderr: $(tail -3 /tmp/smoke-desk.err 2>/dev/null | tr '\n' ' ')"

  # Fecha como o usuario faria e exige que nada do app fique rodando.
  [ -n "$app_pid" ] && kill "$app_pid" 2>/dev/null || true
  pkill -TERM -u tester -f garraia-desktop 2>/dev/null || true
  pkill -TERM -u tester -f 'garraia start' 2>/dev/null || true
  for _ in $(seq 1 20); do
    pgrep -u tester -f 'garraia-desktop|garraia start' >/dev/null 2>&1 || break
    sleep 0.5
  done
  if pgrep -u tester -f 'garraia-desktop|garraia start' >/dev/null 2>&1; then
    falha "processo do app ficou vivo depois de fechar o launcher"
  fi
  kill "$xvfb" 2>/dev/null || true
  wait "$xvfb" 2>/dev/null || true
}

confere_instalado() {
  local ligacoes dono saida
  instalado garraia-desktop || falha "garraia-desktop nao consta como instalado no dpkg"
  # Tamanho, digest e modo de cada arquivo contra o manifesto do pacote.
  dpkg -V garraia-desktop || falha "dpkg -V achou diferenca entre o pacote e o disco"
  confere_launcher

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

# Monta uma versao ANTERIOR a partir do proprio .deb: o payload e o mesmo, so o
# metadado `Version` muda. O passo 2 prova o conflito com o pacote da CLI, nao a
# atualizacao do pacote grafico — sem esta versao anterior instalada antes, o
# caminho `apt-get install ./novo.deb` sobre um sistema ja instalado nunca roda.
monta_versao_anterior() {
  local destino
  destino="${TMPDIR:-/tmp}/smoke-deb-upgrade"
  rm -rf "$destino"
  mkdir -p "$destino"
  dpkg-deb -R "$desktop" "$destino/pkg" \
    || falha "dpkg-deb -R reprovou: sem versao anterior para atualizar"
  sed -i 's/^Version: .*/Version: 0.0.1-smoke/' "$destino/pkg/DEBIAN/control" \
    || falha "nao foi possivel marcar a versao anterior no control"
  dpkg-deb -b "$destino/pkg" "$destino/garraia-desktop-anterior.deb" >/dev/null \
    || falha "dpkg-deb -b reprovou: versao anterior nao montada"
  printf '%s\n' "$destino/garraia-desktop-anterior.deb"
}

mkdir -p "$(dirname "$MARCADOR")"
echo "sessao-vinculada" >"$MARCADOR"

echo "== 1. instalacao limpa"
instala "$desktop"
confere_instalado
abre_pelo_launcher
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

echo "== 3. upgrade de versao sobre a instalacao anterior"
versao_real="$(dpkg-deb -f "$desktop" Version)"
[ -n "$versao_real" ] || falha "nao foi possivel ler a Version do .deb sob teste"
anterior="$(monta_versao_anterior)"
instala "$anterior"
[ "$(dpkg-query -W -f='${Version}' garraia-desktop 2>/dev/null)" = "0.0.1-smoke" ] \
  || falha "a versao anterior de teste nao ficou instalada"
confere_marcador "instalacao da versao anterior"
# O caminho do usuario que atualiza: instala o .deb novo sobre o antigo.
instala "$desktop"
[ "$(dpkg-query -W -f='${Version}' garraia-desktop 2>/dev/null)" = "$versao_real" ] \
  || falha "o upgrade nao trocou a versao instalada pela '$versao_real'"
confere_instalado
confere_marcador "upgrade de versao"
remove_e_confere
confere_marcador "remocao apos o upgrade"

echo "SMOKE DEB OK: apt resolve Depends, dono unico de $SIDECAR, upgrade de versao e dado do usuario preservados"
