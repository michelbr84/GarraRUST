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


def chaves_de_job(workflow: str) -> set[str]:
    """Chaves de job do workflow (indentacao de 2 espacos dentro de `jobs:`).

    Ancora de evidencia so vale contra a chave do job; nome de exibicao e
    texto livre e nao identificam job nenhum.
    """
    return set(re.findall(r"^  ([a-z0-9][a-z0-9_-]*):$", workflow, flags=re.MULTILINE))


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
        ("job desktop rpm via dnf", "\n  smoke-rpm-dnf:", desktop, True),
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

    # #2095: o piso de macOS é o maior entre o app e o Node embutido. O DMG da
    # `v0.5.5` declara `LSMinimumSystemVersion = 10.13` (default do Tauri) e traz
    # Node v24.22.1 com `minos 13.5.0`. Matriz e bundle têm de declarar o mesmo
    # piso; um valor menor que 13.5 promete instalação onde o sidecar não carrega.
    piso_doc = re.search(r"^\| macOS \| macOS (\d+(?:\.\d+)*)", doc, flags=re.MULTILINE)
    piso_bundle = tauri.get("bundle", {}).get("macOS", {}).get("minimumSystemVersion")
    if piso_doc is None:
        falhas.append("piso macOS: linha '| macOS | macOS <versao>' ausente da matriz")
    if not piso_bundle:
        falhas.append("piso macOS: bundle.macOS.minimumSystemVersion ausente do tauri.conf")
    elif piso_doc is not None and piso_doc.group(1) != piso_bundle:
        falhas.append(
            f"piso macOS: matriz diz {piso_doc.group(1)} e o bundle declara {piso_bundle}"
        )

    # Denominador: as ancoras obrigatorias precisam ter sido coletadas de verdade.
    coletadas = sum(1 for _, a, c, o in checagens if o and a in c)
    obrigatorias = sum(1 for _, _, _, o in checagens if o)
    if coletadas == 0:
        falhas.append("coleta vazia: nenhuma ancora encontrada (caminho/globs errados?)")

    # #2095: o dono decidiu (22/12/2026) nao testar em Mac fisico. Sem a
    # declaracao, a matriz calada vale como promessa maior do que o CI prova.
    for rotulo, agulha in (
        ("secao de evidencia macOS", "## Evidência de CI que substitui o teste físico em macOS"),
        ("limite fisico macOS", "notariz"),
        ("issue dona do limite macOS", "#2095"),
    ):
        if agulha not in doc:
            falhas.append(f"{rotulo}: {agulha!r} ausente da matriz")

    # Toda linha `| macOS |` com `publicado` precisa citar job que existe de
    # fato: texto livre nao e evidencia (#2095). A linha do CLI citava
    # `build-macos-aarch64`, job que o `release.yml` nao tem.
    chaves = chaves_de_job(desktop) | chaves_de_job(release)
    linhas_macos = [
        l
        for l in doc.splitlines()
        if l.strip().startswith("| macOS |")
        and "publicado" in l
        and ("dmg" in l or "garraia-macos-" in l)
    ]
    if not linhas_macos:
        falhas.append("matriz sem linha macOS 'publicado': denominador vazio")
    for linha in linhas_macos:
        citados = [t for t in re.findall(r"[a-z0-9][a-z0-9-]{3,}", linha) if t in chaves]
        if not citados:
            falhas.append(f"linha macOS sem job de CI verificavel: {linha.strip()[:90]}")

    try:
        rotulo_doc = doc_path.relative_to(RAIZ)
    except ValueError:
        # `--doc` fora do repo (teste) nao pode derrubar o gate com traceback:
        # o veredito tem de ser impresso e o codigo de saida ser o do veredito.
        rotulo_doc = doc_path
    print(f"matriz={rotulo_doc}")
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
