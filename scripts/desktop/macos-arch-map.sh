#!/usr/bin/env bash
# macos-arch-map.sh — mapa de arquitetura do host macOS para o pacote Garra Setup.
#
# Fonte unica de verdade usada por scripts/build-desktop-macos.sh (#2095): o
# runtime Node privado tem um alvo por arquitetura do host e o pacote staged
# usa o nome estavel que o manifesto da release (#2096) e docs/installation.md
# ja anunciam. Funcoes puras, sem efeito: o teste
# scripts/release/tests/test_desktop_macos_arquiteturas.py as exercita
# diretamente, sem precisar rodar cargo/tauri no runner.
#
# Uso: source scripts/desktop/macos-arch-map.sh

# Arquitetura do host (`rustc -vV` -> aarch64|x86_64) -> alvo do build-node-runtime.sh.
node_platform_for_arch() {
  case "${1:-}" in
    arm64|aarch64) echo "darwin-arm64" ;;
    x86_64) echo "darwin-x64" ;;
    *) return 1 ;;
  esac
}

# Arquitetura do host -> sufixo estavel dos artefatos do macOS (sem ambiguidade
# arm64/aarch64 para quem consome release/, latest.json e o manifesto).
stage_arch_for_host() {
  case "${1:-}" in
    arm64|aarch64) echo "aarch64" ;;
    x86_64) echo "x86_64" ;;
    *) return 1 ;;
  esac
}

# Nome estavel do DMG staged; o bundler Tauri usa `garraia-desktop_<ver>_<arch>.dmg`.
dmg_stage_name() {
  echo "garraia-desktop-macos-${1}.dmg"
}
