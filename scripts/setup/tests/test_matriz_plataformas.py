"""Gate da matriz de plataformas do Setup (#2094, S11).

O `check_plataformas.py` prova que cada âncora citada em
`docs/setup/matriz-plataformas.md` existe na fonte viva (workflows, instalador,
tauri.conf). Run 50825645088 quebrou esse gate: a checagem do smoke do Linux
apontava para o NOME DE EXIBIÇÃO do job (`Smoke Linux (.deb + AppImage`), que
mudou quando o smoke passou a extrair também o `.rpm`. Nome de exibição é
cosmético; a chave do job no workflow (`smoke-linux:`) é o que identifica o job.

A âncora agora é a chave. Estes testes rodam o gate de verdade e verificam que
a âncora não volta a depender do texto do nome.
"""

from __future__ import annotations

import subprocess
import sys
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[3]
GATE = REPO_ROOT / "scripts" / "setup" / "check_plataformas.py"
DOC = REPO_ROOT / "docs" / "setup" / "matriz-plataformas.md"


class MatrizPassaNoRepoSemFalsoVerde(unittest.TestCase):
    def test_gate_passa_no_repo(self):
        proc = subprocess.run(
            [sys.executable, str(GATE)],
            cwd=REPO_ROOT,
            capture_output=True,
            text=True,
        )
        self.assertEqual(
            proc.returncode,
            0,
            f"gate da matriz reprovou:\n{proc.stdout}\n{proc.stderr}",
        )

    def test_gate_reprova_doc_com_ancora_inexistente(self):
        # Guarda de denominador: o gate tem de REPROVAR quando a âncora não
        # existe na fonte — senão o verde acima não prova nada.
        import tempfile

        with tempfile.TemporaryDirectory() as tmp:
            doc = Path(tmp) / "matriz.md"
            doc.write_text("# vazio\n", encoding="utf-8")
            proc = subprocess.run(
                [sys.executable, str(GATE), "--doc", str(doc)],
                cwd=REPO_ROOT,
                capture_output=True,
                text=True,
            )
        self.assertNotEqual(proc.returncode, 0, "doc vazio passou pelo gate")


class AncoraDoSmokeLinux(unittest.TestCase):
    def test_ancora_usa_a_chave_do_job(self):
        texto = GATE.read_text(encoding="utf-8")
        self.assertIn(
            '"\\n  smoke-linux:"',
            texto,
            "a âncora do smoke voltou a depender do nome de exibição do job",
        )

    def test_doc_lista_o_rpm_como_verificado(self):
        linha = [
            l for l in DOC.read_text(encoding="utf-8").splitlines() if l.startswith("| Linux |")
        ]
        self.assertTrue(linha, "a matriz perdeu a linha do Linux")
        self.assertIn(".rpm", linha[0], "a linha do Linux omite o .rpm verificado")


if __name__ == "__main__":
    unittest.main()
