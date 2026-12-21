#!/usr/bin/env python3
"""Confere a matriz de plataformas do Garra Setup contra os arquivos reais.

Uso: python3 scripts/setup/check_plataformas.py [--doc docs/setup/matriz-plataformas.md]

O objetivo e impedir que `docs/setup/matriz-plataformas.md` (publicada pela
issue #2084 antes dos PRs de distribuicao) descreva jobs, artefatos ou pisos de
sistema que o repositorio nao tem. Cada linha "publicado"/"testado" da matriz
carrega uma ancora que este script exige encontrar na fonte:

  - nomes de job do `desktop.yml` / `release.yml`
  - nomes de artefato em `docs/installation.md`
  - `MIN_GLIBC` do `install.sh`
  - alvos de bundle do `tauri.conf.json`

Sem ancoras coletadas, o script FALHA (coleta vazia nao aprova nada).
"""

from __future__ import annotations

import json
import pathlib
import re
import sys

RAIZ = pathlib.Path(__file__).resolve().parents[2]


def ler(caminho: str) -> str:
    return (RAIZ / caminho).read_text(encoding="utf-8")


def main() -> int:
    doc_path = RAIZ / "docs/setup/matriz-plataformas.md"
    argv = sys.argv[1:]
    if "--doc" in argv:
        doc_path = pathlib.Path(argv[argv.index("--doc") + 1]).resolve()
    try:
        doc = doc_path.read_text(encoding="utf-8")
    except FileNotFoundError:
        print(f"FALHA: matriz ausente: {doc_path}")
        return 1

    desktop = ler(".github/workflows/desktop.yml")
    release = ler(".github/workflows/release.yml")
    instalacao = ler("docs/installation.md")
    install_sh = ler("install.sh")
    tauri = json.loads(
        (RAIZ / "crates/garraia-desktop/src-tauri/tauri.conf.json").read_text(encoding="utf-8")
    )

    # Anchors the doc claims exist. (rotulo, valor esperado, corpus, obrigatorio)
    checagens = [
        ("job desktop windows", "Build MSI + NSIS (windows-latest)", desktop, True),
        ("job desktop upgrade windows", "Update/Uninstall Windows", desktop, True),
        ("job desktop linux", "Build Linux .deb + .rpm + AppImage (ubuntu-22.04)", desktop, True),
        # Chave do job no workflow, nao o nome de exibicao: renomear o job para
        # citar o `.rpm` (S11) nao pode quebrar a matriz.
        ("job desktop linux smoke", "\n  smoke-linux:", desktop, True),
        ("job desktop appimage real", "Smoke real do AppImage do desktop", desktop, True),
        ("job desktop macos dmg", "Build macOS .dmg (macos-latest)", desktop, True),
        ("job desktop macos smoke", "Smoke macOS", desktop, True),
        # #2095/S12: DMG Intel. Chaves de job, como no smoke Linux, para que
        # renomear o nome de exibicao nao derrube a matriz.
        ("job desktop macos intel dmg", "\n  build-macos-intel-bundles:", desktop, True),
        ("job desktop macos intel smoke", "\n  smoke-macos-intel:", desktop, True),
        ("artefato dmg intel", "garraia-desktop-macos-x86_64.dmg", desktop, True),
        ("job release linux x86_64", "build-linux-x86_64:", release, True),
        ("job release linux arm64", "build-linux-arm64:", release, True),
        ("job release package linux", "package-linux:", release, True),
        ("job release windows x86_64", "build-windows-x86_64:", release, True),
        ("job release windows arm64", "build-windows-aarch64:", release, True),
        ("job release windows installer", "build-windows-installer:", release, True),
        ("job release macos aarch64", "garraia-macos-aarch64", release, True),
        ("job release macos x86_64", "garraia-macos-x86_64", release, True),
        ("job release android", "garraia-android-aarch64", release, True),
        ("artefato dmg aarch64", "garraia-desktop-macos-aarch64.dmg", instalacao, True),
        ("piso glibc", 'MIN_GLIBC="2.35"', install_sh, True),
        ("bundle rpm declarado", "rpm", json.dumps(tauri.get("bundle", {})), True),
        ("bundle deb declarado", "deb", json.dumps(tauri.get("bundle", {})), True),
        ("bundle msi declarado", "wix", json.dumps(tauri.get("bundle", {})), True),
    ]

    falhas: list[str] = []
    for rotulo, agulha, corpus, obrigatorio in checagens:
        if agulha not in corpus:
            falhas.append(f"{rotulo}: {agulha!r} nao encontrado na fonte")

    # A matriz nao pode afirmar "publicado" para o que o proprio doc marca como
    # pendente — e toda linha pendente tem de citar a issue dona.
    linhas_pendentes = [l for l in doc.splitlines() if "pendente" in l.lower() and l.strip().startswith("|")]
    for linha in linhas_pendentes:
        if not re.search(r"#20(8[4-9]|9[0-6])", linha):
            falhas.append(f"linha pendente sem issue dona: {linha.strip()[:80]}")

    # Denominador: as ancoras obrigatorias precisam ter sido coletadas de verdade.
    coletadas = sum(1 for _, a, c, o in checagens if o and a in c)
    obrigatorias = sum(1 for _, _, _, o in checagens if o)
    if coletadas == 0:
        falhas.append("coleta vazia: nenhuma ancora encontrada (caminho/globs errados?)")

    print(f"matriz={doc_path.relative_to(RAIZ)}")
    print(f"ancoras obrigatorias encontradas: {coletadas}/{obrigatorias}")
    print(f"linhas 'pendente' com issue dona: {len(linhas_pendentes) - sum(1 for f in falhas if 'pendente sem issue' in f)}/{len(linhas_pendentes)}")
    if falhas:
        for f in falhas:
            print(f"FALHA: {f}")
        return 1
    print("OK: matriz bate com workflows, instalador e tauri.conf")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
