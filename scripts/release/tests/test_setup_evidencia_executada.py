#!/usr/bin/env python3
"""Testes de `setup_evidencia_executada.py` (#2096, S13).

`idiomas` e `retomada` sao as duas evidencias que NAO saem de um job do
`desktop.yml`: sao medidas na maquina do operador (Playwright e a suite do
`garraia-desktop-core`). Ate aqui o operador rodava o suite e depois digitava
`--status success` no emissor — o relatorio nao provava que algo passou.

Este executor roda o comando, le o codigo de saida e grava o relatorio com o
resultado REAL. Os testes exigem a recusa nos casos em que o relatorio nao
poderia ser honesto, e a gravacao de `failure` (nao de sucesso) quando o suite
falha.
"""

from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path

RAIZ = Path(__file__).resolve().parents[3]
SCRIPT = RAIZ / "scripts" / "release" / "setup_evidencia_executada.py"
SHA = "a" * 40
MATRIZ = {
    "formatos": [
        {"plataforma": "windows", "nome": "exe-nsis"},
        {"plataforma": "linux", "nome": "deb"},
        {"plataforma": "macos", "nome": "dmg"},
    ],
    "evidencias": {
        "por_plataforma": ["instalacao-limpa", "atualizacao"],
        "gerais": ["idiomas", "retomada", "canais", "modalidades"],
    },
}


def ok_cmd(texto: str = "14 passed") -> list[str]:
    return [sys.executable, "-c", f"print({texto!r})"]


def falha_cmd() -> list[str]:
    return [
        sys.executable,
        "-c",
        "import sys; print('1 failed'); sys.exit(1)",
    ]


class ExecutadaTest(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory()
        self.base = Path(self._tmp.name)
        self.matriz = self.base / "matriz.json"
        self.matriz.write_text(json.dumps(MATRIZ), encoding="utf-8")
        self.artefatos = self.base / "artefatos"
        self.artefatos.mkdir()
        self.saida = self.base / "brutos" / "idiomas.json"

    def tearDown(self) -> None:
        self._tmp.cleanup()

    def rodar(self, *args: str, comando: list[str] | None = None) -> subprocess.CompletedProcess:
        argv = [sys.executable, str(SCRIPT), "--commit", SHA, "--matriz", str(self.matriz),
                "--artefatos", str(self.artefatos), "--saida", str(self.saida), *args]
        if comando is None:
            comando = ok_cmd()
        argv += ["--", *comando]
        # Sem GITHUB_*: herdado do runner, GITHUB_SHA faria o emissor recusar
        # (comportamento correto em Actions, ruido para um teste de unidade).
        # USER fixo: container sem ele faz a proveniencia manual recusar.
        env = {k: v for k, v in os.environ.items() if not k.startswith("GITHUB_")}
        env["USER"] = "operador-de-teste"
        return subprocess.run(argv, capture_output=True, text=True, env=env)

    def ler(self) -> dict:
        return json.loads(self.saida.read_text(encoding="utf-8"))

    def test_suite_verde_grava_success_com_o_comando(self) -> None:
        r = self.rodar("--chave", "idiomas", "--cobertura", "pt,en,es,fr")
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        rel = self.ler()
        self.assertEqual(rel["commit"], SHA)
        ex = rel["execucoes"][0]
        self.assertEqual(ex["tipo"], "idiomas")
        self.assertEqual(ex["status"], "success")
        self.assertEqual(ex["cobertura"], ["pt", "en", "es", "fr"])
        self.assertIn("rc=0", ex["detalhe"])
        self.assertIn("14 passed", ex["detalhe"])
        self.assertIn("-c", ex["detalhe"])

    def test_suite_vermelha_grava_failure_e_sai_1(self) -> None:
        r = self.rodar("--chave", "retomada", "--cobertura", "reinicio,cancelamento",
                       comando=falha_cmd())
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        rel = self.ler()
        self.assertEqual(rel["execucoes"][0]["status"], "failure")
        self.assertIn("rc=1", rel["execucoes"][0]["detalhe"])

    def test_cobertura_vazia_recusa_sem_gravar(self) -> None:
        r = self.rodar("--chave", "idiomas", "--cobertura", " , ")
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.assertFalse(self.saida.exists())

    def test_chave_fora_do_escopo_recusa(self) -> None:
        r = self.rodar("--chave", "windows-atualizacao", "--cobertura", "x")
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.assertIn("setup_evidence_report.py", r.stdout + r.stderr)
        self.assertFalse(self.saida.exists())

    def test_nao_sobrescreve_sem_forcar(self) -> None:
        self.saida.parent.mkdir(parents=True)
        self.saida.write_text('{"antigo": true}', encoding="utf-8")
        r = self.rodar("--chave", "idiomas", "--cobertura", "pt")
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.assertEqual(self.ler(), {"antigo": True})

    def test_actions_com_sha_de_outro_checkout_recusa(self) -> None:
        # Em Actions o emissor usa GITHUB_SHA como proveniencia: se ele nao for
        # o --commit, o relatorio provaria outro candidato. Recusa, nada gravado.
        env = {k: v for k, v in os.environ.items() if not k.startswith("GITHUB_")}
        env.update({"GITHUB_RUN_ID": "1", "GITHUB_SHA": "b" * 40})
        argv = [sys.executable, str(SCRIPT), "--commit", SHA, "--matriz", str(self.matriz),
                "--artefatos", str(self.artefatos), "--saida", str(self.saida),
                "--chave", "idiomas", "--cobertura", "pt", "--", *ok_cmd()]
        r = subprocess.run(argv, capture_output=True, text=True, env=env)
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.assertIn("outro checkout", r.stdout + r.stderr)
        self.assertFalse(self.saida.exists())

    def test_saida_com_segredo_nao_vai_para_o_relatorio(self) -> None:
        # token montado em runtime: nenhum literal de credencial no fonte
        # (o gitleaks do repo reprova o padrao, mesmo sendo falso positivo)
        token = "s" + "k-" + "9" * 12
        segredo = ok_cmd(f"api={token} super-secret")
        r = self.rodar("--chave", "idiomas", "--cobertura", "pt", comando=segredo)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertNotIn(token, json.dumps(self.ler()))

    def test_valor_separado_da_palavra_chave_tambem_e_redigido(self) -> None:
        # O nome sumia e o valor ficava: `Bearer X` virava `<redigido> X`.
        valor = "abc" + "123" + "def"
        for linha in (
            f"Authorization: Bearer {valor}",
            f"Authorization: Custom {valor}",
            f"bearer {valor}",
            f"password: {valor}",
            f"password: a,{valor}",
            f'{{"api_key": "{valor}"}}',
            f"GARRAIA_METRICS_TOKEN={valor}",
            f"curl --token {valor}",
            "gh" + f"p_{valor}",
            f"https://user:{valor}@host/x",
        ):
            with self.subTest(linha=linha):
                r = self.rodar("--chave", "idiomas", "--cobertura", "pt", "--forcar",
                               comando=ok_cmd(linha))
                self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
                self.assertNotIn(valor, json.dumps(self.ler()))

    def test_valor_entre_aspas_com_espaco_e_redigido_inteiro(self) -> None:
        # `api_key: "ab cd"` virava `<redigido> cd"`: sobrava a cauda do valor
        # no relatorio publicado quando o segredo tem espaco dentro das aspas.
        # Os fragmentos sao longos e unicos de proposito: com valores curtos
        # ("ab cd") a busca no JSON inteiro casava o caminho do interpretador
        # (`.../aacd9a.../venv/bin/python3`) e o teste reprovava sem vazamento.
        # Repetitivos tambem de proposito: valor com cara de chave (letras e
        # digitos misturados) acende o `generic-api-key` do gitleaks.
        casos = (
            ('{"api_key": "inicio-aaaa-aaaa cauda-aaaa-aaaa"}',
             ("inicio-aaaa-aaaa", "cauda-aaaa-aaaa")),
            ("password: 'inicio-bbbb-bbbb cauda-bbbb-bbbb'",
             ("inicio-bbbb-bbbb", "cauda-bbbb-bbbb")),
            ('client_secret = "inicio-cccc-cccc cauda-cccc-cccc"',
             ("inicio-cccc-cccc", "cauda-cccc-cccc")),
        )
        for linha, fragmentos in casos:
            with self.subTest(linha=linha):
                r = self.rodar("--chave", "idiomas", "--cobertura", "pt", "--forcar",
                               comando=ok_cmd(linha))
                self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
                relatorio = json.dumps(self.ler())
                for fragmento in fragmentos:
                    self.assertNotIn(fragmento, relatorio)

    def test_segredo_com_espaco_no_comando_e_redigido_inteiro(self) -> None:
        for extra in (["--password", "abra cadabra"], ["--password=abra cadabra"],
                      ["API_KEY=abra cadabra"]):
            with self.subTest(extra=extra):
                r = self.rodar("--chave", "idiomas", "--cobertura", "pt", "--forcar",
                               comando=[*ok_cmd(), *extra])
                self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
                self.assertNotIn("cadabra", json.dumps(self.ler()))
                self.assertIn("14 passed", self.ler()["execucoes"][0]["detalhe"])

    def test_linha_longa_nao_trava_a_redacao(self) -> None:
        inicio = time.monotonic()
        r = self.rodar("--chave", "idiomas", "--cobertura", "pt",
                       comando=[sys.executable, "-c", "print('token-' * 5000)"])
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertLess(time.monotonic() - inicio, 20)

    def test_separador_interno_do_comando_chega_ao_suite(self) -> None:
        # `cargo test -- --nocapture`: so o primeiro `--` e' deste script.
        eco = [sys.executable, "-c", "import sys; print(sys.argv[1:])", "--", "--nocapture"]
        r = self.rodar("--chave", "retomada", "--cobertura", "reinicio", comando=eco)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertIn("['--', '--nocapture']", self.ler()["execucoes"][0]["detalhe"])

    def test_entrada_invalida_recusa_antes_de_rodar_o_suite(self) -> None:
        marca = self.base / "rodou"
        comando = [sys.executable, "-c", f"open({str(marca)!r}, 'w').close()"]
        for extra in (["--commit", "abc"], ["--matriz", str(self.base / "nao-existe.json")],
                      ["--artefatos", str(self.base / "nao-existe")]):
            with self.subTest(extra=extra):
                r = self.rodar("--chave", "idiomas", "--cobertura", "pt", *extra,
                               comando=comando)
                self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
                self.assertFalse(marca.exists(), "o suite rodou antes da recusa")
                self.assertFalse(self.saida.exists())


if __name__ == "__main__":
    unittest.main()
