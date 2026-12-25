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
#   1. sistema limpo: instala o pacote grafico, confere, abre pelo .desktop e remove;
#   2. sistema com o .rpm da CLI ja publicado: o grafico o substitui;
#   3. upgrade de versao: instala uma versao anterior montada do proprio .rpm e
#      atualiza para o .rpm sob teste (o caminho de quem ja tem o pacote).
#
# A entrada do menu e a abertura por ela (#2094): o par Debian prova isso desde
# #2371 (`smoke-deb-dpkg.sh`); no Fedora o pacote podia instalar e sumir do menu
# sem nenhum job notar. As duas etapas repetem as conferencias do par Debian.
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
LAUNCHER=/usr/share/applications/garraia-desktop.desktop
MARCADOR="$HOME/.garraia/whatsapp/smoke-marker.txt"

instala() {
  dnf install -y --setopt=install_weak_deps=False "$1" || falha "dnf install reprovou $1"
}

confere_marcador() {
  [ "$(cat "$MARCADOR" 2>/dev/null || true)" = "sessao-vinculada" ] \
    || falha "dado do usuario perdido: $1"
}

# A entrada do menu: e por ela que o usuario abre o app. Um .desktop ausente,
# com `Exec=` que nao resolve ou `Icon=` sem arquivo instalado nao e "abre pelo
# gerenciador" — instala e some do menu.
confere_launcher() {
  local tipo exec_ cmd icone
  [ -f "$LAUNCHER" ] || falha "o pacote nao instalou $LAUNCHER (app fora do menu)"
  [ "$(rpm -qf --qf '%{NAME}' "$LAUNCHER" 2>/dev/null)" = "garraia-desktop" ] \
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
# o `Exec=` do .desktop numa sessao grafica -> o app sobe com o sidecar. Nao usa
# root: root e outra jornada. Xvfb da o display; usuario `tester` com HOME
# propria isola o dado.
abre_pelo_launcher() {
  local exec_ cmd versao_pacote vgw saude app_pid xvfb su_grafico
  # Fedora entrega o servidor X virtual como `xorg-x11-server-Xvfb`; `xvfb` e o
  # nome do Debian e faz o dnf abortar a transacao inteira. `procps-ng` garante
  # `pgrep` (o container minimo do Fedora nao traz; sem ele, "nada ficou vivo"
  # passaria por ausencia do comando e nao por ausencia do processo).
  dnf install -y -q --setopt=install_weak_deps=False \
      xorg-x11-server-Xvfb dbus-x11 curl procps-ng >/dev/null \
    || falha "nao foi possivel instalar xorg-x11-server-Xvfb/dbus-x11/curl/procps-ng para a jornada grafica"
  for bin in Xvfb dbus-launch curl pgrep; do
    command -v "$bin" >/dev/null 2>&1 || falha "dependencia grafica instalada sem $bin no PATH"
  done
  id tester >/dev/null 2>&1 || useradd -m -s /bin/bash tester
  install -d -o tester -g tester /tmp/smoke-home
  exec_="$(sed -n 's/^Exec=//p' "$LAUNCHER" | head -1)"
  cmd="${exec_%% *}"
  versao_pacote="$(rpm -q --qf '%{VERSION}' garraia-desktop)"
  versao_pacote="${versao_pacote%%-*}"

  Xvfb :99 -screen 0 1280x800x24 >/tmp/smoke-xvfb.log 2>&1 &
  xvfb=$!
  for _ in $(seq 1 30); do
    [ -S /tmp/.X11-unix/X99 ] && break
    kill -0 "$xvfb" 2>/dev/null || break
    sleep 0.5
  done
  [ -S /tmp/.X11-unix/X99 ] || falha "Xvfb nao abriu :99: $(tail -3 /tmp/smoke-xvfb.log 2>/dev/null | tr '\n' ' ')"

  # O container do CI nasce sem `/etc/machine-id`; o `dbus-launch` reclama e pode
  # sair sem exportar o bus. O fallback sobe um bus de sessao direto, para o app
  # abrir na mesma jornada do gerenciador (e nao por um caminho privilegiado).
  cat >/tmp/smoke-abre.sh <<'PRELUDE'
#!/bin/bash
read -r cmd < /tmp/smoke-cmd
export DISPLAY=:99 HOME=/tmp/smoke-home
export PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
export XDG_RUNTIME_DIR=/tmp/smoke-home/.run
mkdir -p "$XDG_RUNTIME_DIR"
if [ -z "$DBUS_SESSION_BUS_ADDRESS" ]; then
  bus="$(dbus-launch --sh-syntax 2>/dev/null || true)"
  [ -n "$bus" ] && eval "$bus"
fi
if [ -z "$DBUS_SESSION_BUS_ADDRESS" ]; then
  DBUS_SESSION_BUS_ADDRESS="$(dbus-daemon --session --fork --print-address)"
  export DBUS_SESSION_BUS_ADDRESS
fi
"$cmd" >/tmp/smoke-desk.out 2>/tmp/smoke-desk.err &
echo $! >/tmp/smoke-desk.pid
# `su` encerra a sessao quando o comando termina; o `wait` mantem a sessao (e o
# app, filho dela) viva enquanto a sonda de saude corre do lado de fora.
wait
PRELUDE
  chmod 0644 /tmp/smoke-abre.sh
  printf '%s\n' "$cmd" >/tmp/smoke-cmd
  chmod 0644 /tmp/smoke-cmd
  su - tester -c "bash /tmp/smoke-abre.sh" >/tmp/smoke-su.log 2>&1 &
  su_grafico=$!
  for _ in $(seq 1 20); do [ -s /tmp/smoke-desk.pid ] && break; sleep 0.5; done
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
  wait "$su_grafico" 2>/dev/null || true
  kill "$xvfb" 2>/dev/null || true
  wait "$xvfb" 2>/dev/null || true
}

confere_instalado() {
  local ligacoes dono saida
  rpm -q garraia-desktop || falha "garraia-desktop nao consta no banco do rpm"
  # Tamanho, digest, modo e dono de cada arquivo contra o manifesto.
  rpm -V garraia-desktop || falha "rpm -V achou diferenca entre o pacote e o disco"
  confere_launcher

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

# Monta uma versao ANTERIOR a partir do proprio .rpm: o payload e o mesmo, so o
# metadado `Version` muda (rpmrebuild). O passo 2 prova o conflito com o pacote
# da CLI, nao a atualizacao do pacote grafico — sem esta versao anterior
# instalada antes, o caminho `dnf install ./novo.rpm` sobre um sistema ja
# instalado nunca roda.
monta_versao_anterior() {
  local destino build
  destino="${TMPDIR:-/tmp}/smoke-rpm-upgrade"
  rm -rf "$destino"
  mkdir -p "$destino"
  # `rpmrebuild` entrega o comando via stdin/stdout do trecho do spec: por isso
  # `sed` sem `-i` e sem arquivo. A `Version` do RPM nao aceita '-'.
  rpmrebuild -p -n -D "_rpmdir $destino" \
      --change-spec-preamble='sed -e "s/^Version:.*/Version: 0.0.1/"' "$desktop" \
      >"$destino/rpmrebuild.log" 2>&1 \
    || falha "rpmrebuild reprovou: sem versao anterior para atualizar; $(tail -2 "$destino/rpmrebuild.log" 2>/dev/null | tr '\n' ' ')"
  build="$(find "$destino" -name 'garraia-desktop-0.0.1*.rpm' | head -1)"
  [ -n "$build" ] || falha "rpmrebuild nao gerou a versao anterior em $destino"
  printf '%s\n' "$build"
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

echo "== 3. upgrade de versao sobre a instalacao anterior"
dnf install -y -q --setopt=install_weak_deps=False rpmrebuild >/dev/null \
  || falha "nao foi possivel instalar rpmrebuild (necessario para montar a versao anterior)"
versao_real="$(rpm -qp --qf '%{VERSION}' "$desktop")"
[ -n "$versao_real" ] || falha "nao foi possivel ler a Version do .rpm sob teste"
anterior="$(monta_versao_anterior)"
instala "$anterior"
[ "$(rpm -q --qf '%{VERSION}' garraia-desktop 2>/dev/null)" = "0.0.1" ] \
  || falha "a versao anterior de teste nao ficou instalada"
confere_marcador "instalacao da versao anterior"
# O caminho do usuario que atualiza: instala o .rpm novo sobre o antigo.
instala "$desktop"
[ "$(rpm -q --qf '%{VERSION}' garraia-desktop 2>/dev/null)" = "$versao_real" ] \
  || falha "o upgrade nao trocou a versao instalada pela '$versao_real'"
confere_instalado
confere_marcador "upgrade de versao"
remove_e_confere
confere_marcador "remocao apos o upgrade"

echo "SMOKE RPM OK: dnf instala, launcher abre o app, substitui o pacote da CLI, upgrade de versao, remove e preserva ~/.garraia"
