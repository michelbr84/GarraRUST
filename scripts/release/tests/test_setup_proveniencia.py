"""Testes da prova de proveniencia dos pacotes do Garra Setup (#2096, S13).

O criterio do portao exige "assinatura apropriada, checksum, **proveniencia** e
metadados do updater" para cada pacote prometido. Assinatura diz *quem*
assinou; hash diz *que bytes*; proveniencia diz *de qual workflow/commit*
aqueles bytes vieram. Sem ela, um pacote assinado por outro workflow (ou
construido fora do repositorio) passaria como candidato legitimo.

A entrada real e a saida de `gh attestation verify <arquivo> --format json`.
Este modulo le esse JSON e devolve, por arquivo, `verificada` e o digest do
sujeito — nunca confia na presenca do arquivo: o digest atestado tem de ser o
sha256 medido do pacote encenado.
"""

from __future__ import annotations

import contextlib
import importlib.util
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import yaml

MODULE_PATH = Path(__file__).resolve().parents[1] / "setup_proveniencia.py"
_spec = importlib.util.spec_from_file_location("setup_proveniencia", MODULE_PATH)
assert _spec and _spec.loader
setup_proveniencia = importlib.util.module_from_spec(_spec)
sys.modules["setup_proveniencia"] = setup_proveniencia
_spec.loader.exec_module(setup_proveniencia)

SHA = "a" * 40
HEX_A = "1" * 64
HEX_B = "2" * 64


def _saida_gh(digest: str, *, workflow: str = ".github/workflows/release.yml",
              repo: str = "michelbr84/GarraRUST") -> list[dict]:
    """Recorte fiel do `gh attestation verify <arquivo> --format json`."""
    return [
        {
            "attestation": {"bundle": {"mediaType": "application/vnd.dev.sigstore.bundle+json"}},
            "verificationResult": {
                "mediaType": "application/vnd.dev.sigstore.verificationresult+json",
                "signature": {"certificate": {
                    "subjectAlternativeName": f"https://github.com/{repo}/{workflow}",
                    "issuer": "https://token.actions.githubusercontent.com",
                }},
                "statement": {
                    "_type": "https://in-toto.io/Statement/v1",
                    "predicateType": "https://slsa.dev/provenance/v1",
                    "subject": [{"name": "artefato", "digest": {"sha256": digest}}],
                },
            },
        }
    ]


class TestClassificacao(unittest.TestCase):
    def test_digest_igual_ao_medido_vira_verificada(self):
        r = setup_proveniencia.classificar_atestacao(
            _saida_gh(HEX_A), sha_medido=HEX_A, repo="michelbr84/GarraRUST"
        )
        self.assertTrue(r["verificada"], r)
        self.assertEqual(r["sujeito_sha256"], HEX_A)
        self.assertIn("release.yml", r["workflow"])

    def test_digest_atestado_de_outro_arquivo_nao_vale(self):
        r = setup_proveniencia.classificar_atestacao(
            _saida_gh(HEX_B), sha_medido=HEX_A, repo="michelbr84/GarraRUST"
        )
        self.assertFalse(r["verificada"])
        self.assertIn("digest", r["motivo"])

    def test_atestacao_de_outro_repositorio_nao_vale(self):
        r = setup_proveniencia.classificar_atestacao(
            _saida_gh(HEX_A, repo="outro/Dono"), sha_medido=HEX_A, repo="michelbr84/GarraRUST"
        )
        self.assertFalse(r["verificada"])
        self.assertIn("repositorio", r["motivo"])

    def test_sem_atestacao_nao_vira_verificada(self):
        for entrada in ([], None, "nao-e-json", [{"verificationResult": {}}]):
            r = setup_proveniencia.classificar_atestacao(
                entrada, sha_medido=HEX_A, repo="michelbr84/GarraRUST"
            )
            self.assertFalse(r["verificada"], entrada)
            self.assertTrue(r["motivo"])

    def test_atestacao_de_outro_workflow_do_repo_nao_vale(self):
        r = setup_proveniencia.classificar_atestacao(
            _saida_gh(HEX_A, workflow=".github/workflows/desktop.yml"),
            sha_medido=HEX_A, repo="michelbr84/GarraRUST",
        )
        self.assertFalse(r["verificada"])
        self.assertIn("workflow", r["motivo"])

    def test_workflow_sai_sem_o_ref(self):
        r = setup_proveniencia.classificar_atestacao(
            _saida_gh(HEX_A, workflow=".github/workflows/release.yml@refs/tags/v0.6.0"),
            sha_medido=HEX_A, repo="michelbr84/GarraRUST",
        )
        self.assertTrue(r["verificada"], r)
        self.assertEqual(r["workflow"], ".github/workflows/release.yml")

    def test_saida_malformada_vira_nao_verificada_sem_derrubar(self):
        for sujeito in ("texto", None, {"digest": HEX_A}, {"digest": None}):
            dados = _saida_gh(HEX_A)
            dados[0]["verificationResult"]["statement"]["subject"] = [sujeito]
            r = setup_proveniencia.classificar_atestacao(
                dados, sha_medido=HEX_A, repo="michelbr84/GarraRUST"
            )
            self.assertFalse(r["verificada"], sujeito)
        dados = _saida_gh(HEX_A)
        dados[0]["verificationResult"]["signature"]["certificate"] = "texto"
        r = setup_proveniencia.classificar_atestacao(
            dados, sha_medido=HEX_A, repo="michelbr84/GarraRUST"
        )
        self.assertFalse(r["verificada"])

    def test_cli_escreve_mapa_por_nome_sem_inventar_arquivo(self):
        with tempfile.TemporaryDirectory() as td:
            raiz = Path(td)
            art = raiz / "release-setup" / "artefatos"
            art.mkdir(parents=True)
            (art / "Garra_0.6.0_x64-setup.exe").write_bytes(b"instalador")
            saida = raiz / "proveniencia.json"
            rc = setup_proveniencia.main([
                "--artefatos", str(art),
                "--saida", str(saida),
                "--repo", "michelbr84/GarraRUST",
                "--gh-json", "Garra_0.6.0_x64-setup.exe=" + json.dumps(_saida_gh(
                    setup_proveniencia._sha256(art / "Garra_0.6.0_x64-setup.exe")
                )),
            ])
            self.assertEqual(rc, 0)
            dados = json.loads(saida.read_text(encoding="utf-8"))
            entrada = dados["Garra_0.6.0_x64-setup.exe"]
            self.assertTrue(entrada["verificada"], entrada)

    def test_gh_json_nao_pode_sobrepor_a_verificacao_real(self):
        with (
            contextlib.redirect_stderr(io.StringIO()),
            self.assertRaises(SystemExit) as ctx,
        ):
            setup_proveniencia.main([
                "--artefatos", ".", "--saida", "x.json", "--repo", "dono/repo",
                "--gh", "--gh-json", "a.exe=[]",
            ])
        self.assertEqual(ctx.exception.code, 2)

    def test_cli_sem_saida_do_gh_marca_nao_verificada(self):
        with tempfile.TemporaryDirectory() as td:
            raiz = Path(td)
            art = raiz / "artefatos"
            art.mkdir()
            (art / "Garra_0.6.0_x64-setup.exe").write_bytes(b"instalador")
            saida = raiz / "proveniencia.json"
            rc = setup_proveniencia.main([
                "--artefatos", str(art),
                "--saida", str(saida),
                "--repo", "michelbr84/GarraRUST",
            ])
            self.assertEqual(rc, 0)
            dados = json.loads(saida.read_text(encoding="utf-8"))
            self.assertFalse(dados["Garra_0.6.0_x64-setup.exe"]["verificada"])
            self.assertTrue(dados["Garra_0.6.0_x64-setup.exe"]["motivo"])

    def test_falha_do_gh_nao_prova_e_aparece_no_log(self):
        with tempfile.TemporaryDirectory() as td:
            gh = Path(td) / "gh"
            gh.write_text("#!/bin/sh\necho 'sem credencial' >&2\nexit 4\n", encoding="utf-8")
            gh.chmod(0o755)
            erro = io.StringIO()
            with (
                mock.patch.object(setup_proveniencia.shutil, "which", return_value=str(gh)),
                contextlib.redirect_stderr(erro),
            ):
                saida = setup_proveniencia._rodar_gh(Path(td) / "x.exe", "dono/repo")
        self.assertIsNone(saida)
        self.assertIn("sem credencial", erro.getvalue())


class TestLigacaoNoWorkflow(unittest.TestCase):
    """O passo do portao so vale se a release REALMENTE produz a prova antes."""

    WORKFLOW = Path(__file__).resolve().parents[3] / ".github" / "workflows" / "release.yml"

    def setUp(self):
        self.corpo = self.WORKFLOW.read_text(encoding="utf-8")

    def test_attestation_roda_antes_da_prova_e_do_portao(self):
        attest = self.corpo.index("actions/attest-build-provenance")
        prova = self.corpo.index("scripts/release/setup_proveniencia.py")
        manifesto = self.corpo.index("scripts/release/setup_manifest.py")
        portao = self.corpo.index("scripts/release/setup_gate.py")
        self.assertLess(attest, prova, "attestation precisa existir antes de ser conferida")
        self.assertLess(prova, manifesto, "o manifesto consome o mapa de proveniencia")
        self.assertLess(manifesto, portao, "o portao le o manifesto")

    def test_prova_roda_gh_attestation_verify(self):
        bloco = self.corpo.split("scripts/release/setup_proveniencia.py", 1)[1]
        trecho = bloco.split("- name:", 1)[0]
        self.assertRegex(trecho, r"--gh(\s|$)")
        # `--gh-json` aceita JSON sem verificar assinatura: so para ensaio.
        self.assertNotIn("--gh-json", self.corpo)
        self.assertIn("--repo", trecho)

    def test_prova_tem_credencial_para_o_gh(self):
        # Em Actions o `gh` sai com 4 sem GH_TOKEN: o mapa inteiro viraria
        # "nao verificada" e nenhum corte 0.6.0 passaria no portao.
        passos = yaml.safe_load(self.corpo)["jobs"]["release"]["steps"]
        prova = [p for p in passos if "setup_proveniencia.py" in str(p.get("run"))]
        self.assertEqual(len(prova), 1)
        self.assertEqual(prova[0]["env"].get("GH_TOKEN"), "${{ github.token }}")

    def test_manifesto_recebe_o_mapa_de_proveniencia(self):
        bloco = self.corpo.split("python3 scripts/release/setup_manifest.py", 1)[1]
        trecho = bloco.split("--evidencias", 1)[0]
        self.assertIn("PROVENIENCIA", trecho)


if __name__ == "__main__":
    unittest.main()
