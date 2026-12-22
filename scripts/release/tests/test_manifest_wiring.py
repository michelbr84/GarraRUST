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
            '--promessas "release-setup/promessas-v${VERSION}.json"',
            '--saida "release-setup/setup-${VERSION}.json"',
        ):
            self.assertIn(esperado, corpo, f"passo do gerador sem '{esperado}'")

    def test_promessas_do_passo_resolvem_para_arquivo_real(self):
        """O `--promessas` do passo tem de resolver para o arquivo versionado.

        O teste acima so confere o texto do argumento; aqui o `${VERSION}` e
        substituido como no passo (o `v` do tag sai) e o arquivo apontado
        precisa existir. Sem isso, um nome sem o `v` (ou com prefixo trocado)
        passa no teste e falha no corte real com "promessas ilegiveis".
        """
        corpo = _script(_passos_do_job_release()[_indices(GERADOR)[0]])
        achado = re.search(r'--promessas\s+"([^"]+)"', corpo)
        if achado is None:
            self.fail("passo do gerador sem --promessas")
        argumento = achado.group(1)
        self.assertIn(
            "${VERSION}", argumento,
            "o caminho de promessas precisa acompanhar a versao do run",
        )
        versao = "0.6.0"  # como no passo: ${VERSION_FULL#v} para a tag v0.6.0
        caminho = Path(argumento.replace("${VERSION}", versao))
        if not caminho.is_absolute():
            caminho = REPO_ROOT / caminho
        self.assertTrue(
            caminho.is_file(),
            f"o passo pede '{caminho.relative_to(REPO_ROOT)}', que nao existe",
        )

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
        # Plano 0368 §9: restart/reboot, cancelamento/retomada, recuperacao.
        dados = json.loads(PROMESSAS.read_text(encoding="utf-8"))
        prometidos = {str(v) for v in dados["retomada"]}
        self.assertLessEqual(
            {"reinicio", "reboot", "cancelamento", "recuperacao"}, prometidos
        )

    def test_idiomas_do_handoff_estao_prometidos(self):
        dados = json.loads(PROMESSAS.read_text(encoding="utf-8"))
        prometidos = {str(v).lower() for v in dados["idiomas"]}
        self.assertLessEqual({"pt", "en", "es", "fr"}, prometidos)

    def test_modalidades_e_canais_do_plano_estao_prometidos(self):
        # O portao compara o manifesto com ESTE arquivo: encurta-lo aqui
        # reduziria o escopo exigido sem reprovar em lugar nenhum.
        dados = json.loads(PROMESSAS.read_text(encoding="utf-8"))
        self.assertLessEqual({"local", "online", "cloud"}, set(dados["modalidades"]))
        # O epico #2083 e o plano 0368 §3 prometem Telegram, WhatsApp E chat do
        # app; fora do contrato, o portao nunca cobraria a evidencia do `app`.
        self.assertLessEqual({"telegram", "whatsapp", "app"}, set(dados["canais"]))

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
