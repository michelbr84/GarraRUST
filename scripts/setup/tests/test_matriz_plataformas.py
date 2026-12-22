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


class EvidenciaMacosSemTesteFisico(unittest.TestCase):
    """#2095/#2096: o dono decidiu (22/12/2026) que não haverá teste em Mac físico.

    Sem essa declaração a matriz fica calada e passa a valer como promessa
    maior do que o CI prova: instalação/primeira abertura/update em máquina
    macOS real não são exercitados por smoke de runner. A seção é obrigatória
    e o gate tem de reprovar quando ela sai.
    """

    SECAO = "## Evidência de CI que substitui o teste físico em macOS"

    def _doc(self) -> str:
        return DOC.read_text(encoding="utf-8")

    def test_doc_declara_a_secao_e_o_que_ela_nao_prova(self):
        doc = self._doc()
        self.assertIn(
            self.SECAO,
            doc,
            "a matriz não declara qual evidência de CI substitui o teste físico",
        )
        secao = doc.split(self.SECAO, 1)[1]
        for chave in (
            "`build-macos-bundles`",
            "`smoke-macos`",
            "`build-macos-intel-bundles`",
            "`smoke-macos-intel`",
        ):
            self.assertIn(chave, secao, f"a seção não cita o job {chave}")
        for limite in ("Gatekeeper", "notariz", "S03", "#2095"):
            self.assertIn(limite, secao, f"a seção omite o limite {limite!r}")

    def test_gate_reprova_doc_sem_a_secao(self):
        import tempfile

        doc_text = self._doc()
        self.assertIn(self.SECAO, doc_text)
        with tempfile.TemporaryDirectory() as tmp:
            doc = Path(tmp) / "matriz.md"
            doc.write_text(doc_text.replace(self.SECAO, "## Outra coisa"), encoding="utf-8")
            proc = _rodar_gate(doc)
        self.assertNotEqual(proc.returncode, 0, "doc sem a seção passou pelo gate")
        self.assertIn("evidencia macOS", proc.stdout, f"saída:\n{proc.stdout}")


class AncoraDasLinhasMacosPublicadas(unittest.TestCase):
    """Toda linha `| macOS |` com `publicado` tem de citar um job que existe.

    A matriz citava `build-macos-aarch64` para o CLI: esse job não existe no
    `release.yml` (é `build-macos-arm64`). Âncora de job só vale se o gate
    conferir a chave contra o workflow — texto livre não é evidência.
    """

    def _fontes(self) -> str:
        return (
            (REPO_ROOT / ".github" / "workflows" / "desktop.yml").read_text(encoding="utf-8")
            + (REPO_ROOT / ".github" / "workflows" / "release.yml").read_text(encoding="utf-8")
        )

    def _linhas(self) -> list[str]:
        return [
            l
            for l in DOC.read_text(encoding="utf-8").splitlines()
            if l.strip().startswith("| macOS |")
            and "publicado" in l
            and ("dmg" in l or "garraia-macos-" in l)
        ]

    def test_toda_linha_macos_publicado_cita_job_existente(self):
        fontes = self._fontes()
        linhas = self._linhas()
        self.assertTrue(linhas, "a matriz perdeu as linhas macOS 'publicado'")
        for linha in linhas:
            chaves = {
                t
                for t in _tokens(linha)
                if f"\n  {t}:" in fontes
            }
            self.assertTrue(
                chaves,
                f"linha macOS sem job de CI verificável: {linha.strip()[:100]}",
            )

    def test_linha_cli_aarch64_cita_o_job_real(self):
        linhas = [
            l
            for l in DOC.read_text(encoding="utf-8").splitlines()
            if l.strip().startswith("| macOS | aarch64")
            and "garraia-macos-aarch64" in l
        ]
        self.assertTrue(linhas, "a matriz perdeu a linha do CLI macOS aarch64")
        self.assertIn(
            "`build-macos-arm64`", linhas[0], "a linha do CLI não cita o job que existe"
        )
        self.assertNotIn(
            "build-macos-aarch64", linhas[0], "volta a citar um job inexistente"
        )

    def test_gate_reprova_linha_macos_sem_job(self):
        import tempfile

        with tempfile.TemporaryDirectory() as tmp:
            doc = Path(tmp) / "matriz.md"
            doc.write_text(
                DOC.read_text(encoding="utf-8").replace(
                    "`build-macos-bundles` (`Build macOS .dmg (macos-latest)`); `smoke-macos`",
                    "job inexistente `job-que-nao-existe`; `outro-job-fantasma`",
                ),
                encoding="utf-8",
            )
            self.assertIn("job-que-nao-existe", doc.read_text(encoding="utf-8"))
            proc = _rodar_gate(doc)
        self.assertNotEqual(proc.returncode, 0, "linha sem job existente passou pelo gate")


def _rodar_gate(doc: Path):
    return subprocess.run(
        [sys.executable, str(GATE), "--doc", str(doc)],
        cwd=REPO_ROOT,
        capture_output=True,
        text=True,
    )


def _tokens(linha: str) -> set[str]:
    import re

    return set(re.findall(r"[a-z0-9][a-z0-9-]{3,}", linha))


if __name__ == "__main__":
    unittest.main()
