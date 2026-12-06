"""Testes do gerador de `latest.json` e da ordem dos steps do release (#2075).

O defeito original: o workflow gerava `latest.json` antes de `RELEASE_NOTES.md`
existir e sem `--notes`, então toda release publicava `"notes": ""` no manifest
do updater. Os testes cobrem o CLI (via subprocesso, o mesmo caminho do CI) e a
ordem real no `.github/workflows/release.yml`.
"""

from __future__ import annotations

import base64
import json
import subprocess
import sys
from pathlib import Path

RAIZ = Path(__file__).resolve().parents[3]
SCRIPT = RAIZ / "scripts" / "release" / "latest-json.py"
WORKFLOW = RAIZ / ".github" / "workflows" / "release.yml"
ASSINATURA = base64.b64encode(b"assinatura-de-teste").decode()


def _artefatos(tmp_path: Path) -> Path:
    """Um bundle AppImage do desktop com `.sig` vizinha (formato do Tauri v2)."""
    pasta = tmp_path / "artifacts"
    pasta.mkdir()
    (pasta / "garraia-desktop-0.5.4.AppImage").write_bytes(b"binario")
    (pasta / "garraia-desktop-0.5.4.AppImage.sig").write_text(ASSINATURA, encoding="utf-8")
    return pasta


def _roda(tmp_path: Path, *extras: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [
            sys.executable,
            str(SCRIPT),
            "--version",
            "v0.5.4",
            "--repo",
            "michelbr84/GarraRUST",
            "--artifacts-dir",
            str(_artefatos(tmp_path)),
            "--out",
            str(tmp_path / "latest.json"),
            *extras,
        ],
        capture_output=True,
        text=True,
        check=False,
    )


def test_notes_file_entra_no_manifest(tmp_path: Path) -> None:
    notas = tmp_path / "RELEASE_NOTES.md"
    notas.write_text("## v0.5.4\n\n- correção A\n- correção B\n", encoding="utf-8")

    proc = _roda(tmp_path, "--notes-file", str(notas))

    assert proc.returncode == 0, proc.stderr
    doc = json.loads((tmp_path / "latest.json").read_text(encoding="utf-8"))
    assert doc["notes"].startswith("## v0.5.4")
    assert "- correção B" in doc["notes"]
    assert doc["version"] == "0.5.4"
    assert doc["platforms"]["linux-x86_64"]["signature"] == ASSINATURA


def test_notes_file_ausente_falha(tmp_path: Path) -> None:
    proc = _roda(tmp_path, "--notes-file", str(tmp_path / "nao-existe.md"))

    assert proc.returncode == 1
    assert "nao existe" in proc.stderr
    assert not (tmp_path / "latest.json").exists(), "nao pode publicar manifest pela metade"


def test_notes_file_vazio_falha(tmp_path: Path) -> None:
    vazio = tmp_path / "RELEASE_NOTES.md"
    vazio.write_text("\n\n   \n", encoding="utf-8")

    proc = _roda(tmp_path, "--notes-file", str(vazio))

    assert proc.returncode == 1
    assert "vazio" in proc.stderr
    assert not (tmp_path / "latest.json").exists()


def test_notes_e_notes_file_juntos_falham(tmp_path: Path) -> None:
    notas = tmp_path / "RELEASE_NOTES.md"
    notas.write_text("texto", encoding="utf-8")

    proc = _roda(tmp_path, "--notes", "x", "--notes-file", str(notas))

    assert proc.returncode == 1
    assert "--notes OU --notes-file" in proc.stderr


def test_sem_flag_de_notas_mantem_comportamento_antigo(tmp_path: Path) -> None:
    """Compatibilidade: outros chamadores continuam sem quebrar."""
    proc = _roda(tmp_path)

    assert proc.returncode == 0, proc.stderr
    doc = json.loads((tmp_path / "latest.json").read_text(encoding="utf-8"))
    assert doc["notes"] == ""


def test_workflow_gera_notas_antes_do_latest_json() -> None:
    """O bug só existe se o YAML voltar a gerar o JSON antes das notas."""
    texto = WORKFLOW.read_text(encoding="utf-8")

    i_notas = texto.index("      - name: Build release notes from CHANGELOG")
    i_latest = texto.index("      - name: Generate latest.json for the Tauri updater")
    i_attest = texto.index("      - name: Attest build provenance")
    i_release = texto.index("      - name: Create Release\n")

    assert i_notas < i_latest < i_attest < i_release, "ordem dos steps regrediu"
    passo = texto[i_latest:i_attest]
    assert "--notes-file RELEASE_NOTES.md" in passo, "latest.json sem --notes-file volta a sair mudo"
