"""Staging x publicacao no `release.yml` (issue #2096, S13).

O `workflow_dispatch` publica: quem dispara para ensaiar um candidato acaba
criando tag e Release. A issue pede separar build/staging do ato de publicar —
preparar e testar os artefatos antes da promocao — e manter o canal estavel
intacto num RC.

Estes testes leem o workflow real (sem executar Actions):

- o disparo manual ganha um `publish` booleano que **nao** publica por padrao;
- o passo `Create Release` so roda em tag push ou com `publish` ligado;
- o portao do Setup continua sem `if:` (staging tambem precisa prova-lo);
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


if __name__ == "__main__":
    unittest.main()
