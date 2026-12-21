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


class LinhaMacosIntelDeclaraOsJobsReais(unittest.TestCase):
    """#2095 (S12): a linha Intel da matriz não pode negar o job que existe.

    O `desktop.yml` produz o DMG Intel em `build-macos-intel-bundles`
    (`macos-15-intel`) e o smoke `smoke-macos-intel` roda o `.app` desse DMG.
    A matriz seguia dizendo "não há job Intel" e marcando o alvo como pendente,
    enquanto o gate passava porque só conferia âncoras de outras linhas.
    """

    def _linhas(self) -> list[str]:
        return [
            l
            for l in DOC.read_text(encoding="utf-8").splitlines()
            if l.strip().startswith("| macOS |") and "Intel" in l and "dmg" in l
        ]

    def test_linha_intel_cita_os_jobs_do_workflow(self):
        desktop = (REPO_ROOT / ".github" / "workflows" / "desktop.yml").read_text(
            encoding="utf-8"
        )
        for chave in ("\n  build-macos-intel-bundles:", "\n  smoke-macos-intel:"):
            self.assertIn(chave, desktop, f"o workflow perdeu o job {chave.strip()}")
        linhas = self._linhas()
        self.assertTrue(linhas, "a matriz perdeu a linha do DMG Intel")
        linha = linhas[0]
        # Token exato entre crases: "smoke-macos-intelx" ou "build-macos-intel-bundles2"
        # nao podem passar por substring.
        self.assertIn(
            "(`build-macos-intel-bundles`)",
            linha,
            "a linha Intel não cita o job que produz o DMG",
        )
        self.assertIn(
            "(`smoke-macos-intel`)",
            linha,
            "a linha Intel não cita o smoke que executa o .app",
        )

    def test_linha_intel_nao_nega_o_job(self):
        for linha in self._linhas():
            self.assertNotIn(
                "não há job Intel",
                linha,
                "a matriz nega um job Intel que existe no desktop.yml",
            )

    def test_limite_de_runner_nao_nega_o_runner_intel(self):
        doc = DOC.read_text(encoding="utf-8")
        self.assertNotIn(
            "(S12 decide; hoje não existe)",
            doc,
            "o limite de runner ainda afirma que o runner Intel não existe",
        )
        self.assertIn("macos-15-intel", doc, "a matriz não cita o runner Intel real")


if __name__ == "__main__":
    unittest.main()
