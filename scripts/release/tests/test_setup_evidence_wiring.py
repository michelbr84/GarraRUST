"""Ligação do gerador de evidências do Setup no workflow de release (#2096, S13).

`setup_evidence.py` só vale como fonte da evidência se a release 0.6.0 de fato
o executar sobre os relatórios reais, depois de encenar os artefatos e antes do
manifesto — que consome `release-setup/evidencias-<versao>.json`. Nada que não
rode no workflow impede a publicação: o manifesto leria um arquivo ausente.

Estes testes leem o próprio `.github/workflows/release.yml` (o arquivo que o
GitHub executa) e reprovam quando o passo some, quando ele não aponta para o
mesmo caminho que o manifesto consome, quando troca a ordem (antes do staging
ou depois do manifesto) ou quando engole a falha com `|| true`.
"""

from __future__ import annotations

import re
import unittest
from pathlib import Path

import yaml

REPO_ROOT = Path(__file__).resolve().parents[3]
WORKFLOW = REPO_ROOT / ".github" / "workflows" / "release.yml"
GERADOR = "scripts/release/setup_evidence.py"
STAGING = "scripts/release/stage_setup_artifacts.py"
MANIFESTO = "scripts/release/setup_manifest.py"


def _passos() -> list[dict]:
    dados = yaml.safe_load(WORKFLOW.read_text(encoding="utf-8"))
    release = (dados.get("jobs") or {}).get("release") or {}
    return list(release.get("steps") or [])


def _script(step: dict) -> str:
    return str(step.get("run") or "")


class LigacaoDoGeradorDeEvidencias(unittest.TestCase):
    def test_gerador_roda_no_job_de_publicacao(self):
        scripts = [_script(s) for s in _passos()]
        self.assertTrue(
            any(GERADOR in s for s in scripts),
            f"release.yml nao executa {GERADOR} no job de publicacao",
        )

    def test_gerador_e_um_unico_passo(self):
        passos = [s for s in _passos() if GERADOR in _script(s)]
        self.assertEqual(len(passos), 1, "o gerador deve aparecer em um unico passo")
        self.assertFalse(
            any(str(s.get("continue-on-error") or "").lower() == "true" for s in passos),
            "o gerador nao pode ser tolerante a falha: evidencia ausente tem de reprovar",
        )
        corpo = _script(passos[0])
        self.assertNotIn("|| true", corpo, "falha do gerador nao pode ser engolida")

    def test_gerador_recebe_entradas_do_corte(self):
        passos = [s for s in _passos() if GERADOR in _script(s)]
        self.assertEqual(len(passos), 1, "o gerador deve aparecer em um unico passo")
        corpo = _script(passos[0])
        self.assertIn("--relatorios", corpo)
        self.assertIn("--commit \"${COMMIT_SHA}\"", corpo)
        self.assertIn("release-setup/matriz-v0.6.0.json", corpo)
        # Os hashes sao medidos do staging encenado, nunca de `release/` misto.
        self.assertIn("--artefatos release-setup/artefatos", corpo)
        self.assertIn("--saida \"release-setup/evidencias-${VERSION}.json\"", corpo)

    def test_saida_do_gerador_e_a_entrada_do_manifesto(self):
        passos = _passos()
        corpo_gerador = "".join(_script(s) for s in passos if GERADOR in _script(s))
        corpo_manifesto = "".join(
            _script(s) for s in passos if MANIFESTO in _script(s)
        )
        self.assertIn(
            '--evidencias "release-setup/evidencias-${VERSION}.json"', corpo_manifesto
        )
        self.assertIn('--saida "release-setup/evidencias-${VERSION}.json"', corpo_gerador)

    def test_ordem_staging_gerador_manifesto(self):
        passos = _passos()

        def indices(agulha: str) -> list[int]:
            return [i for i, s in enumerate(passos) if agulha in _script(s)]

        staging = indices(STAGING)
        gerador = indices(GERADOR)
        manifesto = indices(MANIFESTO)
        self.assertEqual(len(staging), 1, "esperado um unico passo de staging")
        self.assertEqual(len(gerador), 1, "esperado um unico passo do gerador")
        self.assertEqual(len(manifesto), 1, "esperado um unico passo do manifesto")
        self.assertLess(staging[0], gerador[0], "gerador roda depois do staging")
        self.assertLess(gerador[0], manifesto[0], "gerador roda antes do manifesto")

    def test_gerador_restrito_a_serie_06(self):
        passos = [s for s in _passos() if GERADOR in _script(s)]
        self.assertEqual(len(passos), 1, "o gerador deve aparecer em um unico passo")
        corpo = _script(passos[0])
        # A guarda real e o literal do compare de versao (`sort -V`), nao a
        # mencao "0.6.0" no comentario/echo: trocar o piso por outro valor
        # faria a serie antiga rodar o gerador sem o teste perceber.
        piso = re.search(
            r"printf '%s\\n([0-9][0-9.]*)\\n' \"\$VERSION\" \| sort -V \| head -1",
            corpo,
        )
        self.assertIsNotNone(piso, "passo do gerador sem compare de versao (sort -V)")
        self.assertEqual(piso.group(1), "0.6.0", "o piso da serie tem de ser 0.6.0")
        self.assertIn("exit 0", corpo, "a serie antiga sai sem gerar evidencias")


if __name__ == "__main__":
    unittest.main()
