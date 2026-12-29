"""Ligacao do gerador do manifesto do Setup no workflow de release (#2096, S82).

O `setup_manifest.py` mede os artefatos e escreve
`release-setup/setup-<versao>.json`, que o portao `setup_gate.py` le. Uma
ferramenta correta que o workflow nunca chama deixa a release 0.6.0 real
falhando com `MANIFESTO_AUSENTE` — o gerador precisa rodar DENTRO do job de
publicacao, depois do `latest.json` (que ele le) e antes do portao.

Estes testes leem o proprio `.github/workflows/release.yml` e o arquivo
versionado de promessas; nao mockam nada.
"""

from __future__ import annotations

import json
import re
import unittest
from pathlib import Path

import yaml

REPO_ROOT = Path(__file__).resolve().parents[3]
WORKFLOW = REPO_ROOT / ".github" / "workflows" / "release.yml"
GERADOR = "scripts/release/setup_manifest.py"
PORTAO = "scripts/release/setup_gate.py"
PROMESSAS = REPO_ROOT / "release-setup" / "promessas-v0.6.0.json"


def _passos_do_job_release() -> list[dict]:
    dados = yaml.safe_load(WORKFLOW.read_text(encoding="utf-8"))
    return list((dados.get("jobs") or {}).get("release", {}).get("steps") or [])


def _script(step: dict) -> str:
    return str(step.get("run") or "")


def _indices(padrao: str) -> list[int]:
    return [i for i, s in enumerate(_passos_do_job_release()) if padrao in _script(s)]


class GeradorNoWorkflow(unittest.TestCase):
    def test_gerador_roda_no_job_de_publicacao(self):
        self.assertEqual(
            len(_indices(GERADOR)), 1,
            "release.yml nao executa scripts/release/setup_manifest.py uma unica vez",
        )

    def test_gerador_roda_depois_do_latest_json(self):
        gerador = _indices(GERADOR)
        latest = _indices("latest-json.py")
        self.assertEqual(len(latest), 1, "esperado um unico passo que gera o latest.json")
        self.assertLess(
            latest[0], gerador[0],
            "o gerador le release/latest.json; precisa rodar depois de ele existir",
        )

    def test_gerador_roda_antes_do_portao(self):
        gerador = _indices(GERADOR)
        portao = _indices(PORTAO)
        self.assertEqual(len(portao), 1)
        self.assertLess(
            gerador[0], portao[0],
            "o portao le o manifesto; gerar depois dele nao adianta",
        )

    def test_gerador_recebe_as_entradas_medidas(self):
        corpo = _script(_passos_do_job_release()[_indices(GERADOR)[0]])
        for esperado in (
            '--versao "$VERSION"',
            "--commit",
            '--artefatos release-setup/artefatos',
            "--latest-json release/latest.json",
            '--promessas "release-setup/promessas-v0.6.0.json"',
            '--saida "release-setup/setup-${VERSION}.json"',
        ):
            self.assertIn(esperado, corpo, f"passo do gerador sem '{esperado}'")

    def test_promessas_do_passo_resolvem_para_arquivo_real(self):
        """O `--promessas` do passo tem de resolver para o arquivo versionado.

        O teste acima so confere o texto do argumento; aqui o caminho e
        resolvido para cada versao que passa pelo portao, como o passo faz
        (`${VERSION}` sem o `v` da tag). O contrato e um so, o da v0.6.0, e o
        portao le sempre ele: com o nome montado pela versao, a RC pedia
        `promessas-v0.6.0-rc1.json`, que nao existe, e o corte morria antes do
        portao.
        """
        corpo = _script(_passos_do_job_release()[_indices(GERADOR)[0]])
        achado = re.search(r'--promessas\s+"([^"]+)"', corpo)
        if achado is None:
            self.fail("passo do gerador sem --promessas")
        for versao in ("0.6.0", "0.6.0-rc1", "0.6.1"):
            with self.subTest(versao=versao):
                caminho = REPO_ROOT / achado.group(1).replace("${VERSION}", versao)
                self.assertEqual(
                    caminho, PROMESSAS,
                    "o gerador tem de ler o mesmo contrato que o portao compara",
                )
                self.assertTrue(caminho.is_file(), f"'{caminho.name}' nao existe")

    def test_gerador_so_roda_a_partir_da_0_6(self):
        # A serie 0.5.x mantem o proprio processo: nada de promessas exigidas
        # nem manifesto. O corte precisa estar no proprio passo, com compare
        # de versao — nao um `if:` que erre o formato e suma em silencio.
        corpo = _script(_passos_do_job_release()[_indices(GERADOR)[0]])
        self.assertIn("0.6.0", corpo)
        self.assertIn("sort -V", corpo)


class PromessasVersionadas(unittest.TestCase):
    def test_arquivo_existe_e_tem_as_quatro_promessas(self):
        self.assertTrue(PROMESSAS.is_file(), "falta release-setup/promessas-v0.6.0.json")
        dados = json.loads(PROMESSAS.read_text(encoding="utf-8"))
        for chave in ("idiomas", "modalidades", "canais", "retomada"):
            self.assertIsInstance(dados.get(chave), list, f"promessa '{chave}' ausente")
            self.assertTrue(dados.get(chave), f"promessa '{chave}' vazia desliga o portao")

    def test_retomada_promete_os_cenarios_do_plano(self):
        # Plano 0368 §9, sem o `reboot` real do SO: o dono o tirou da promessa
        # da v0.6.0 em 2026-12-29 (#2087 segue aberta). Igualdade, e nao
        # subconjunto: devolver ou tirar um item e decisao registrada.
        dados = json.loads(PROMESSAS.read_text(encoding="utf-8"))
        prometidos = {str(v) for v in dados["retomada"]}
        self.assertEqual({"reinicio", "cancelamento", "recuperacao"}, prometidos)

    def test_idiomas_do_handoff_estao_prometidos(self):
        dados = json.loads(PROMESSAS.read_text(encoding="utf-8"))
        prometidos = {str(v).lower() for v in dados["idiomas"]}
        self.assertLessEqual({"pt", "en", "es", "fr"}, prometidos)

    def test_modalidades_e_canais_do_plano_estao_prometidos(self):
        # O portao compara o manifesto com ESTE arquivo: encurta-lo aqui
        # reduziria o escopo exigido sem reprovar em lugar nenhum. O `cloud`
        # saiu da v0.6.0 por decisao do dono em 2026-12-29: o servico ainda nao
        # publica o login (#2090 segue aberta).
        dados = json.loads(PROMESSAS.read_text(encoding="utf-8"))
        self.assertEqual({"local", "online"}, set(dados["modalidades"]))
        # O epico #2083 e o plano 0368 §3 prometem Telegram, WhatsApp E chat do
        # app; fora do contrato, o portao nunca cobraria a evidencia do `app`.
        self.assertLessEqual({"telegram", "whatsapp", "app"}, set(dados["canais"]))

    def test_reducao_da_promessa_tem_decisao_registrada(self):
        dados = json.loads(PROMESSAS.read_text(encoding="utf-8"))
        for trecho in ("Decisao do dono em 2026-12-29", "`cloud`", "#2090", "`reboot`", "#2087"):
            self.assertIn(trecho, dados["descricao"])

    def test_promessas_passam_na_validacao_do_gerador(self):
        import sys
        sys.path.insert(0, str(REPO_ROOT / "scripts" / "release"))
        try:
            import setup_manifest
        finally:
            sys.path.pop(0)
        dados = json.loads(PROMESSAS.read_text(encoding="utf-8"))
        validado = setup_manifest._validar_promessas(dados)
        self.assertEqual(
            set(validado), {"idiomas", "modalidades", "canais", "retomada"}
        )


if __name__ == "__main__":
    unittest.main()
