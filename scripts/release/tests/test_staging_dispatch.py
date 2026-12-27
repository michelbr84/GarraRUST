"""Staging x publicacao no `release.yml` (issues #2096 e #2413).

O `workflow_dispatch` publica: quem dispara para ensaiar um candidato acaba
criando tag e Release. A issue pede separar build/staging do ato de publicar —
preparar e testar os artefatos antes da promocao — e manter o canal estavel
intacto num RC.

Estes testes leem o workflow real (sem executar Actions); o portao em si e
exercitado ponta a ponta em `test_verify_commit.py` (dispatch sem publish):

- o disparo manual ganha um `publish` booleano que **nao** publica por padrao;
- o portao recebe o `publish` — sem ele o evento e staging (#2413);
- o passo `Create Release` so roda em tag push ou com `publish` ligado;
- o job `release` (environment `release`, que so aceita tags v*) fica no
  caminho de publicacao: um staging entrega os artifacts dos builds;
- o portao do Setup continua sem `if:` no caminho de publicacao;
- a tag continua publicando (o caminho de release nao regride).
"""

from __future__ import annotations

import unittest
from pathlib import Path

RAIZ = Path(__file__).resolve().parents[3]
WORKFLOW = RAIZ / ".github" / "workflows" / "release.yml"


def _texto() -> str:
    return WORKFLOW.read_text(encoding="utf-8")


class StagingDispatch(unittest.TestCase):
    def test_input_publish_existe_e_default_false(self) -> None:
        texto = _texto()
        inicio = texto.find("workflow_dispatch:")
        bloco = texto[inicio : texto.find("env:", inicio)]
        self.assertIn("publish:", bloco)
        entrada = bloco[bloco.find("publish:") :]
        self.assertIn("type: boolean", entrada)
        self.assertIn("default: false", entrada)

    def test_create_release_so_publica_com_publish_ou_tag_push(self) -> None:
        texto = _texto()
        pos = texto.find("      - name: Create Release")
        self.assertNotEqual(pos, -1)
        bloco = texto[pos : pos + 1200]
        self.assertIn("if:", bloco)
        condicao = bloco[bloco.find("if:") : bloco.find("uses:")]
        self.assertIn("inputs.publish", condicao)
        self.assertIn("github.event_name == 'push'", condicao)

    def test_portao_continua_incondicional(self) -> None:
        texto = _texto()
        pos = texto.find("scripts/release/setup_gate.py")
        inicio_passo = texto.rfind("      - name:", 0, pos)
        bloco = texto[inicio_passo:pos]
        self.assertNotIn("\n        if:", bloco, "o portao nao pode ser condicionado")

    def test_tag_push_preserva_publicacao(self) -> None:
        texto = _texto()
        bloco = texto[texto.find("on:") : texto.find("env:")]
        self.assertIn("tags:", bloco)
        self.assertIn("- 'v*'", bloco)

    def test_portao_recebe_o_publish_do_dispatch(self) -> None:
        """#2413: sem o input o portao recusa qualquer dispatch; com ele, staging."""
        import yaml

        wf = yaml.safe_load(_texto())
        trava = wf["jobs"]["verify-release-commit"]
        passo = next(p for p in trava["steps"] if "verify_commit.py" in str(p.get("run", "")))
        self.assertIn("--publish", passo["run"])
        self.assertIn("inputs.publish", str(passo.get("env", {}).get("PUBLISH", "")))

    def test_job_de_publicacao_so_roda_em_tag_ou_com_publish(self) -> None:
        """O environment `release` so aceita tags v*: staging entrega os builds, nao o job."""
        import yaml

        wf = yaml.safe_load(_texto())
        condicao = str(wf["jobs"]["release"]["if"])
        self.assertIn("github.event_name == 'push'", condicao)
        self.assertIn("inputs.publish", condicao)
        self.assertEqual(wf["jobs"]["release"]["environment"], "release")

    def test_nenhum_job_com_o_environment_release_roda_em_staging(self) -> None:
        """Staging constroi qualquer branch: a trava das chaves fica no workflow."""
        import yaml

        jobs = yaml.safe_load(_texto())["jobs"]
        protegidos = {n: str(j.get("if", "")) for n, j in jobs.items()
                      if j.get("environment") == "release" or "secrets.TAURI" in str(j)
                      or "secrets.ANDROID" in str(j)}
        self.assertEqual(len(protegidos), 6, sorted(protegidos))
        for nome, condicao in protegidos.items():
            with self.subTest(job=nome):
                self.assertTrue(condicao.lstrip("( ").startswith(
                    "github.event_name == 'push' || inputs.publish"), condicao)


if __name__ == "__main__":
    unittest.main()
