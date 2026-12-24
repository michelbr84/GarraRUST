"""Piso de macOS do desktop: o bundle declara o mínimo e a matriz repete o medido (S12/#2095).

Medido em 2026-12-24 no DMG publicado da `v0.5.5` (`garraia-desktop_0.5.5_aarch64.dmg`,
sha256 conferido contra o `.sha256` da release):

- `Contents/Info.plist` → `LSMinimumSystemVersion = 10.13`: é o **default do Tauri**, não o
  piso real do bundle;
- binário embutido `Contents/Resources/node/bin/node` (Node **v24.22.1**) → `LC_BUILD_VERSION`
  `minos 13.5.0`;
- binário do app `Contents/MacOS/garraia` → `minos 11.0.0`;
- `BUILDING.md` do Node 24: macOS `>= 13.5`, "our macOS Binaries are compiled with 13.5 as a
  target".

O piso do produto é o maior dos dois. Sem `minimumSystemVersion` explícito, o app se declara
instalável em macOS 11/12/13.0–13.4 onde o sidecar Node não carrega. Este teste exige que o
`tauri.conf.json` declare 13.5 e que a matriz documente o mesmo valor; o gate
`check_plataformas.py` reprova quando os dois divergem.
"""

from __future__ import annotations

import json
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[3]
TAURI_CONF = REPO_ROOT / "crates" / "garraia-desktop" / "src-tauri" / "tauri.conf.json"
DOC = REPO_ROOT / "docs" / "setup" / "matriz-plataformas.md"
GATE = REPO_ROOT / "scripts" / "setup" / "check_plataformas.py"


def piso_do_bundle() -> object:
    conf = json.loads(TAURI_CONF.read_text(encoding="utf-8"))
    return conf.get("bundle", {}).get("macOS", {}).get("minimumSystemVersion")


class BundleDeclaraPisoDoNode(unittest.TestCase):
    def test_config_declara_piso_13_5(self):
        piso = piso_do_bundle()
        self.assertEqual(piso, "13.5", f"minimumSystemVersion declarado: {piso!r}")

    def test_config_nao_aceita_piso_menor(self):
        # O default do Tauri (10.13) e o minos do app (11.0) NÃO são o piso do
        # bundle: o Node 24 embutido carrega só em 13.5+. Uma regressão que baixe
        # o valor precisa reprovar aqui, não só a ausência.
        piso = piso_do_bundle()
        self.assertIsNotNone(piso, "bundle.macOS.minimumSystemVersion ausente")
        partes = [int(p) for p in str(piso).split(".")]
        while len(partes) < 2:
            partes.append(0)
        self.assertGreaterEqual((partes[0], partes[1]), (13, 5), f"piso {piso!r} < 13.5")


class MatrizDocumentaOMedido(unittest.TestCase):
    def test_linha_do_piso_cita_13_5_e_a_evidencia(self):
        doc = DOC.read_text(encoding="utf-8")
        linha = re.search(r"^\| macOS \| macOS [^\n]*", doc, flags=re.MULTILINE)
        self.assertIsNotNone(linha, "matriz sem linha '| macOS | macOS <versao>'")
        texto = linha.group(0) if linha is not None else doc
        self.assertIn("macOS 13.5", texto, f"linha do piso macOS: {texto[:160]}")
        self.assertIn("node", texto.lower(), "linha do piso macOS sem a evidência do binário Node")
        self.assertIn("#2095", texto, "linha do piso macOS sem a issue dona")


class GateReprovaDivergenciaEntreDocEBundle(unittest.TestCase):
    def test_doc_com_piso_antigo_reprova(self):
        doc = DOC.read_text(encoding="utf-8")
        divergente = doc.replace("macOS 13.5", "macOS 11")
        self.assertNotEqual(divergente, doc, "matriz não cita 'macOS 13.5' nem para divergir")
        with tempfile.TemporaryDirectory() as tmp:
            caminho = Path(tmp) / "matriz-divergente.md"
            caminho.write_text(divergente, encoding="utf-8")
            proc = subprocess.run(
                [sys.executable, str(GATE), "--doc", str(caminho)],
                cwd=REPO_ROOT,
                capture_output=True,
                text=True,
            )
        self.assertNotEqual(proc.returncode, 0, f"gate aceitou piso divergente:\n{proc.stdout}")
        self.assertIn("piso macOS", proc.stdout, f"gate reprovou por outro motivo:\n{proc.stdout}")


if __name__ == "__main__":
    unittest.main()
