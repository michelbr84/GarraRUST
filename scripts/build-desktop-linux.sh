#!/usr/bin/env bash
# build-desktop-linux.sh
# Gera os pacotes Linux do Garra Desktop (gateway + overlay num único pacote):
# .deb, .AppImage e .rpm, via bundler do próprio Tauri.
#
# Uso:
#   ./scripts/build-desktop-linux.sh
#   STAGE_DIR=/tmp/out ./scripts/build-desktop-linux.sh   # copia os bundles p/ lá
#
# Pré-requisitos (ubuntu-22.04; mesmo baseline glibc 2.35 do release.yml):
#   sudo apt-get install -y libwebkit2gtk-4.1-dev build-essential curl wget file \
#     libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev \
#     patchelf libgtk-3-dev libfuse2 rpm
#   (o pacote `rpm` traz o `rpmbuild` que o bundler rpm do Tauri exige; sem ele
#    o `cargo tauri build --bundles rpm` falha — #2094)
#   cargo install tauri-cli --version "^2" --locked
#
# Este script é a fonte única de verdade de "como se constrói o Garra Desktop
# no Linux" — irmão do scripts/build-installer.ps1 (Windows). Os jobs
# build-linux-bundles (desktop.yml) e build-linux-desktop (release.yml) o
# invocam em vez de repetir os passos.
#
# NO_STRIP/APPIMAGE_EXTRACT_AND_RUN ficam AQUI, não só no workflow: o
# linuxdeploy que o Tauri baixa é um AppImage (precisa de FUSE ou de
# extract-and-run) e tem uma falha conhecida de strip — quem rodar o script
# fora do CI herda os dois contornos.

set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

host_triple="$(rustc -vV | sed -n 's/^host: //p')"
arch="${host_triple%%-*}"

# #1636 (fatia C): o runtime Node privado hoje so e montado para x86_64 no
# Linux (fatia B so vendoriza chaves/artefato desse alvo). Falha alto num host
# diferente em vez de empacotar um app sem a ponte.
case "$arch" in
  x86_64) node_platform="linux-x64" ;;
  *) echo "ERRO: bundle do Node privado (#1636) so suporta x86_64 no Linux hoje; host=$arch" >&2; exit 1 ;;
esac

echo "==> [1/5] Compilando gateway (release)..."
cargo build -p garraia --release

echo "==> [2/5] Copiando sidecar para binaries/..."
bin_dir="crates/garraia-desktop/src-tauri/binaries"
mkdir -p "$bin_dir"
# Tauri externalBin = "binaries/garraia" espera "binaries/garraia-<triple>".
# O basename tem de casar com o `.sidecar("garraia")` de src/gateway.rs —
# se divergir, o app instala mas o gateway nunca sobe (o desktop.yml assevera
# essa igualdade). O binário da CLI em si chama-se `garra`.
cp "target/release/garra" "$bin_dir/garraia-$host_triple"
echo "    Copiado: $bin_dir/garraia-$host_triple"

# #1636 (fatia C): monta o runtime Node privado + a ponte pre-construida ANTES
# do `cargo tauri build` — o build.rs do tauri-build copia os resources no
# compile do crate desktop, entao `node-runtime/` precisa ja existir. Mesma
# fonte unica da fatia B. A saida vai para src-tauri/node-runtime/, que o
# tauri.conf.json mapeia para node/ e bridge-whatsapp/ no diretorio de resources
# (no .deb/.AppImage: /usr/lib/garraia-desktop/), exatamente onde o resolver da
# fatia A procura relativo ao sidecar garraia (/usr/bin/garraia -> ../lib/...).
echo "==> [3/5] Montando runtime Node privado (download + GPG + SHA-256 + npm ci)..."
bash scripts/desktop/node-runtime/build-node-runtime.sh \
  --platform "$node_platform" \
  --out crates/garraia-desktop/src-tauri/node-runtime

echo "==> [4/5] Gerando bundles com cargo tauri build (deb + appimage + rpm)..."
(
  cd crates/garraia-desktop/src-tauri
  NO_STRIP=1 APPIMAGE_EXTRACT_AND_RUN=1 cargo tauri build --bundles deb appimage rpm
)

echo "==> [5/5] Localizando bundles..."
# Falha alto de propósito, como o build-installer.ps1: um `cargo tauri build`
# que saia 0 sem emitir bundle não pode deixar o script verde.
shopt -s nullglob
debs=("target/release/bundle/deb/"*.deb)
appimages=("target/release/bundle/appimage/"*.AppImage)
rpms=("target/release/bundle/rpm/"*.rpm)
if [ ${#debs[@]} -eq 0 ]; then
  echo "ERRO: nenhum .deb encontrado em target/release/bundle/deb/ após o build" >&2
  exit 1
fi
if [ ${#appimages[@]} -eq 0 ]; then
  echo "ERRO: nenhum .AppImage encontrado em target/release/bundle/appimage/ após o build" >&2
  exit 1
fi
# O bundler rpm emite `garraia-desktop-<versao>-<release>.<arch>.rpm`; o
# staging usa o nome estável (sem versão), como o .deb/.AppImage — #2094.
if [ ${#rpms[@]} -eq 0 ]; then
  echo "ERRO: nenhum .rpm encontrado em target/release/bundle/rpm/ após o build" >&2
  exit 1
fi
echo "    DEB:      ${debs[0]}"
echo "    AppImage: ${appimages[0]}"
echo "    RPM:      ${rpms[0]}"

if [ -n "${STAGE_DIR:-}" ]; then
  mkdir -p "$STAGE_DIR"
  # Nomes estáveis, sem versão (mesma razão do garraia-desktop-windows-*.msi):
  # a URL /releases/latest/download/garraia-desktop-linux-<arch>.deb é
  # permanente e pode ser fixada na documentação. Aditivo aos assets da CLI
  # (garraia-linux-<arch>.deb) — regra 15 do CLAUDE.md.
  cp "${debs[0]}" "$STAGE_DIR/garraia-desktop-linux-$arch.deb"
  echo "    Staged: garraia-desktop-linux-$arch.deb"
  cp "${appimages[0]}" "$STAGE_DIR/garraia-desktop-linux-$arch.AppImage"
  echo "    Staged: garraia-desktop-linux-$arch.AppImage"
  # .rpm gráfico (#2094, S11): o .rpm da CLI (garraia-linux-<arch>.rpm, nfpm)
  # continua publicado e NÃO é este pacote. O grafo declara
  # Provides/Conflicts/Obsoletes: garraia no tauri.conf.json para não deixar
  # dois donos de /usr/bin/garraia após um upgrade.
  cp "${rpms[0]}" "$STAGE_DIR/garraia-desktop-linux-$arch.rpm"
  echo "    Staged: garraia-desktop-linux-$arch.rpm"

  # Artefactos de updater (#1568): com `createUpdaterArtifacts: true` o
  # bundler do Tauri v2 emite a assinatura `.sig` ao lado do proprio bundle —
  # no Linux o artefacto de updater e o proprio `.AppImage` (versoes antigas
  # do bundler envolviam num `.AppImage.tar.gz`; as duas formas sao cobertas).
  # Sem a `.sig` staged, o `latest.json` da release nao tem o que assinar e o
  # updater do app falharia no usuario final. As copias sao condicionais: sem
  # a chave de signing o bundler nao emite, e o AppImage comum continua saindo.
  #
  # O teste do array vem ANTES de `${arr[0]}`: com `nullglob` um glob sem
  # match vira array vazio e `${arr[0]}` sob `set -u` derruba o script — bug
  # que o job build-linux-desktop do CI pegou em #1586.
  appimage_sig="${appimages[0]}.sig"
  if [ -f "$appimage_sig" ]; then
    cp "$appimage_sig" "$STAGE_DIR/garraia-desktop-linux-$arch.AppImage.sig"
    echo "    Staged: garraia-desktop-linux-$arch.AppImage.sig (updater)"
  else
    echo "    AVISO: ${appimage_sig} ausente — latest.json vai omitir linux (fail-closed)" >&2
  fi
  updater_tar=(target/release/bundle/appimage/*.AppImage.tar.gz)
  if [ ${#updater_tar[@]} -gt 0 ] && [ -f "${updater_tar[0]}" ]; then
    cp "${updater_tar[0]}" "$STAGE_DIR/garraia-desktop-linux-$arch.AppImage.tar.gz"
    echo "    Staged: garraia-desktop-linux-$arch.AppImage.tar.gz (updater, formato legado)"
    if [ -f "${updater_tar[0]}.sig" ]; then
      cp "${updater_tar[0]}.sig" "$STAGE_DIR/garraia-desktop-linux-$arch.AppImage.tar.gz.sig"
      echo "    Staged: garraia-desktop-linux-$arch.AppImage.tar.gz.sig (updater, formato legado)"
    fi
  fi
fi

echo ""
echo "Pacotes Linux gerados com sucesso!"
