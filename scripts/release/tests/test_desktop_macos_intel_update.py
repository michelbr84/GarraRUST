"""#2096 (S13): a atualizacao do macOS tem de ser provada tambem no Intel.

O portao cobra `atualizacao` por arquitetura prometida e so o arm64 tinha job.
Nenhuma release publicou DMG Intel ate a v0.5.6, entao a origem e um artefato de
CI; estes testes fixam o que impede essa origem de virar prova falsa: run e
sha256 fixados, hash conferido ANTES de executar, e o mesmo corpo do arm64.

O teste e de wiring; a execucao real vem do job no CI macOS.
"""

from __future__ import annotations

import os
import re
import subprocess
import unittest
from pathlib import Path

import yaml

REPO = Path(__file__).resolve().parents[3]
DESKTOP_YML = REPO / ".github" / "workflows" / "desktop.yml"
CORPO = "scripts/ci/update-app-macos.sh"
EMISSOR = "scripts/release/setup_evidence_report.py"


class UpdateMacosIntel(unittest.TestCase):
    def setUp(self) -> None:
        dados = yaml.safe_load(DESKTOP_YML.read_text(encoding="utf-8"))
        # O YAML 1.1 le a chave `on` como booleano.
        self.gatilhos = dados.get("on", dados.get(True))
        self.jobs = dados["jobs"]
        self.job = self.jobs["update-macos-intel"]
        self.passos = self.job["steps"]

    def _indice(self, trecho: str) -> int:
        achados = [
            i for i, p in enumerate(self.passos) if trecho in str(p.get("run") or "")
        ]
        self.assertEqual(len(achados), 1, f"esperado um passo com {trecho!r}")
        return achados[0]

    def test_roda_em_runner_intel_depois_do_build_intel(self) -> None:
        self.assertEqual(self.job["runs-on"], "macos-15-intel")
        self.assertEqual(self.job["needs"], "build-macos-intel-bundles")

    def test_origem_e_run_fixado_com_permissao_minima(self) -> None:
        externo = [p for p in self.passos if "run-id" in (p.get("with") or {})]
        self.assertEqual(len(externo), 1)
        self.assertEqual(externo[0]["with"]["run-id"], "${{ env.OLD_RUN_ID }}")
        self.assertRegex(self.job["env"]["OLD_RUN_ID"], r"^[0-9]+$")
        self.assertEqual(
            self.job["permissions"], {"contents": "read", "actions": "read"}
        )

    def test_hash_da_origem_e_conferido_antes_de_executar(self) -> None:
        self.assertRegex(self.job["env"]["OLD_DMG_SHA256"], r"^[0-9a-f]{64}$")
        script = self.passos[self._indice(CORPO)]["run"]
        self.assertIn("shasum -a 256 -c -", script)
        self.assertLess(script.index("shasum -a 256 -c -"), script.index(CORPO))

    def test_os_dois_jobs_usam_o_mesmo_corpo(self) -> None:
        for nome, arch in (("update-macos", "arm64"), ("update-macos-intel", "x86_64")):
            with self.subTest(job=nome):
                runs = "\n".join(
                    str(p.get("run") or "") for p in self.jobs[nome]["steps"]
                )
                self.assertIn(f"bash {CORPO}", runs)
                self.assertIn(f"EXPECTED_ARCH={arch}", runs)

    def test_corpo_confere_versao_e_arquitetura_instaladas(self) -> None:
        corpo = (REPO / CORPO).read_text(encoding="utf-8")
        antigo = corpo.index('confere_instalado "$old_version"')
        novo = corpo.index('confere_instalado "$new_version"')
        self.assertLess(corpo.index('copy_app_from_dmg "$olddmg"'), antigo)
        self.assertLess(antigo, corpo.index('copy_app_from_dmg "$newdmg"'))
        self.assertLess(corpo.index('copy_app_from_dmg "$newdmg"'), novo)
        self.assertIn('[ "$old_version" != "$new_version" ]', corpo)

    def test_corpo_recusa_rodar_fora_do_ci(self) -> None:
        """Apaga /Applications e escreve em ~/.garraia: nunca na maquina de alguem."""
        ambiente = {k: v for k, v in os.environ.items() if k != "GITHUB_ACTIONS"}
        r = subprocess.run(
            ["bash", str(REPO / CORPO)], env=ambiente, capture_output=True, text=True
        )
        self.assertEqual(r.returncode, 2, r.stderr)

    def test_corpo_dispara_o_workflow_em_pr(self) -> None:
        self.assertIn(CORPO, self.gatilhos["pull_request"]["paths"])

    def test_emite_evidencia_depois_do_update_e_declara_a_origem(self) -> None:
        emite = self._indice(EMISSOR)
        self.assertGreater(emite, self._indice(CORPO))
        script = self.passos[emite]["run"]
        self.assertIn("--tipo atualizacao --plataforma macos", script)
        self.assertIn('--commit "${{ github.sha }}"', script)
        self.assertIn("nao e release publicada", script)
        self.assertNotIn("|| true", script)
        self.assertFalse(any(p.get("continue-on-error") for p in self.passos))

    def test_nome_do_artefato_de_evidencia_nao_colide(self) -> None:
        nomes = [
            p["with"]["name"]
            for j in self.jobs.values()
            for p in j.get("steps") or []
            if re.match(r"actions/upload-artifact@", str(p.get("uses") or ""))
        ]
        self.assertEqual(len(nomes), len(set(nomes)), "artefatos com nome repetido")


if __name__ == "__main__":
    unittest.main()
