"""Ligacao do portao do Garra Setup no workflow de release (#2096, S13).

O `setup_gate.py` so vale como gate se a release 0.6.0 de fato o executar antes
de publicar. Um script correto que ninguem chama nao impede nada — foi assim
que a serie 0.5.x publicou sem todos os pacotes Desktop.

Estes testes leem o proprio `.github/workflows/release.yml` (o arquivo que o
GitHub executa) e reprovam quando o passo do portao some, deixa de receber o
manifesto/versao, ou e movido para depois da publicacao.
"""

from __future__ import annotations

import unittest
from pathlib import Path

import yaml

REPO_ROOT = Path(__file__).resolve().parents[3]
WORKFLOW = REPO_ROOT / ".github" / "workflows" / "release.yml"
GATE = "scripts/release/setup_gate.py"


def _passos_do_job_release() -> list[dict]:
    dados = yaml.safe_load(WORKFLOW.read_text(encoding="utf-8"))
    jobs = dados.get("jobs") or {}
    release = jobs.get("release") or {}
    return list(release.get("steps") or [])


def _script(step: dict) -> str:
    return str(step.get("run") or "")


class LigacaoDoPortao(unittest.TestCase):
    def test_gate_roda_no_job_de_publicacao(self):
        scripts = [_script(s) for s in _passos_do_job_release()]
        self.assertTrue(
            any(GATE in s for s in scripts),
            "release.yml nao executa scripts/release/setup_gate.py no job de publicacao",
        )

    def test_gate_recebe_versao_e_manifesto(self):
        passos = [s for s in _passos_do_job_release() if GATE in _script(s)]
        self.assertEqual(len(passos), 1, "o portao deve ter um unico passo")
        corpo = _script(passos[0])
        self.assertIn('--versao "$VERSION"', corpo)
        self.assertIn("--manifesto", corpo)
        self.assertIn("release-setup/setup-${VERSION#v}.json", corpo)
        self.assertIn("--artefatos release-setup/artefatos", corpo)

    def test_gate_vem_antes_de_publicar(self):
        passos = _passos_do_job_release()
        indices_gate = [i for i, s in enumerate(passos) if GATE in _script(s)]
        self.assertEqual(len(indices_gate), 1, "o portao deve ter um unico passo")
        indice_publica = [
            i for i, s in enumerate(passos)
            if str(s.get("uses") or "").startswith("softprops/action-gh-release")
        ]
        self.assertEqual(len(indice_publica), 1, "esperado um unico passo de publicacao")
        self.assertLess(
            indices_gate[0],
            indice_publica[0],
            "o portao precisa rodar antes do softprops/action-gh-release",
        )

    def test_canal_do_gate_deriva_da_versao(self):
        passos = [s for s in _passos_do_job_release() if GATE in _script(s)]
        corpo = _script(passos[0])
        # Pre-release (0.6.0-rc1) nao pode ser avaliada como canal stable.
        self.assertIn("CANAL=stable", corpo)
        self.assertIn("CANAL=rc", corpo)
        self.assertIn('--canal "${CANAL}"', corpo)

    def test_gate_le_os_metadados_do_latest_json(self):
        # #2096: "metadados do updater". Sem `--latest-candidato` o passo confere
        # so o que o manifesto declara; o arquivo que o updater consome de
        # verdade (`signature`/`url` por alvo) ficava sem checagem no caminho
        # real. O manifesto e o `release/latest.json` nascem antes do portao.
        passos = [s for s in _passos_do_job_release() if GATE in _script(s)]
        self.assertEqual(len(passos), 1, "o portao deve ter um unico passo")
        corpo = _script(passos[0])
        self.assertIn("--latest-candidato release/latest.json", corpo)
        # O arquivo deste run e o do CANDIDATO. Como `--latest-json` (canal
        # estavel) ele reprovaria toda RC, que aponta para si mesma.
        self.assertNotIn("--latest-json release/latest.json", corpo)

    def test_serie_0_5_nao_e_bloqueada_pelo_passo(self):
        # O gate devolve OK abaixo de 0.6.0; o YAML nao deve pular a chamada por
        # versao (um `if:` que erre o formato sumiria com o gate em silencio).
        passos = [s for s in _passos_do_job_release() if GATE in _script(s)]
        self.assertNotIn("if", passos[0])


if __name__ == "__main__":
    unittest.main()
