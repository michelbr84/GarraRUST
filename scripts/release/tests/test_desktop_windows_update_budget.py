"""Orcamento de tempo do job `Update/Uninstall Windows` do `desktop.yml`.

O job estourava `timeout-minutes: 60` com o build ja verde: run 50483936743,
job 155771788413 cancelado em **1h5m1s** com a anotacao "The job has exceeded
the maximum execution time of 1h0m0s" e o passo de build concluido (o passo de
instalar/atualizar/self-test ainda em andamento). Medido em sete runs verdes
entre 18 e 19/12: **34m15s .. 51m13s** — margem de menos de 9 min no pior caso,
entao variacao de runner vira check vermelho sem nenhum defeito de codigo. E o
mesmo modo de falha do `Build macOS Intel .dmg` (#2239, 90 -> 120).

Dois defeitos distintos, ambos cobertos aqui:

1. o teto do JOB e curto demais para o pior caso observado;
2. o passo de instalacao/upgrade nao tem teto PROPRIO — quando o job estoura,
   o GitHub cancela o processo no meio e nao ha despejo de log do msiexec. O
   padrao documentado em `smoke-windows` e o contrario: tetos internos < teto do
   passo < teto do job, para que quem estoure primeiro seja o nosso teto, que
   imprime o log.

Estes testes leem o YAML que o CI executa e reprovam quando o orcamento regride.
"""

from __future__ import annotations

import re
import unittest
from pathlib import Path

import yaml

REPO_ROOT = Path(__file__).resolve().parents[3]
DESKTOP_WF = REPO_ROOT / ".github" / "workflows" / "desktop.yml"

JOB = "update-windows"
PASSO_INSTALA = "Instala v0.4.9, marca sessao, atualiza para 0.4.10, self-test, desinstala"

# Tetos internos do passo: dois msiexec de 900 s + self-test de 180 s = 33 min.
TETOS_INTERNOS_S = 900 + 900 + 180


def _job() -> dict:
    dados = yaml.safe_load(DESKTOP_WF.read_text(encoding="utf-8"))
    jobs = dados.get("jobs") or {}
    if JOB not in jobs:
        raise AssertionError(f"job {JOB} ausente de desktop.yml — o teste nao esta medindo nada")
    return jobs[JOB]


def _passo(nome: str) -> dict:
    for passo in _job().get("steps") or []:
        if (passo.get("name") or "").strip() == nome:
            return passo
    raise AssertionError(f"passo {nome!r} ausente do job {JOB}")


class OrcamentoDoJob(unittest.TestCase):
    def test_teto_do_job_cobre_o_pior_caso_medido(self) -> None:
        job = _job()
        self.assertIn("timeout-minutes", job, "job sem timeout-minutes: hang fica ate o limite global")
        teto = int(job["timeout-minutes"])
        # Pior caso medido 51m13s; 90 deixa ~39 min de margem e nao esconde hang.
        self.assertTrue(
            teto >= 90, f"teto do job {teto} min < 90: o pior caso medido (51m13s) fica perto demais"
        )
        self.assertTrue(teto <= 120, f"teto do job {teto} min acima de 120: hang passaria por verde")


class OrcamentoDoPasso(unittest.TestCase):
    def test_passo_de_instalacao_tem_teto_proprio(self) -> None:
        passo = _passo(PASSO_INSTALA)
        teto = passo.get("timeout-minutes")
        self.assertIsNotNone(
            teto,
            "passo sem timeout-minutes: quando o job estoura, o GitHub cancela "
            "e nenhum log do msiexec e despejado (foi o caso do job 155771788413)",
        )
        # Os tetos internos somam 33 min; o do passo tem de ser maior que eles,
        # senao um msiexec lento morre pelo teto do passo antes do teto interno
        # (que e o que sabe imprimir i1.log/i2.log).
        self.assertGreaterEqual(teto, TETOS_INTERNOS_S / 60, f"teto do passo {teto} min < tetos internos (33 min)")

    def test_teto_do_passo_cabe_no_do_job(self) -> None:
        passo = _passo(PASSO_INSTALA)
        teto_passo = passo.get("timeout-minutes")
        teto_job = _job().get("timeout-minutes")
        if teto_passo is None or teto_job is None:
            self.skipTest("tetos ausentes — cobertos pelos testes acima")
        self.assertLess(teto_passo, teto_job, f"passo ({teto_passo} min) nao cabe no job ({teto_job} min)")


class TetosInternosPreservados(unittest.TestCase):
    def test_msiexec_e_self_test_continuam_com_teto(self) -> None:
        run = _passo(PASSO_INSTALA).get("run") or ""
        # Todo msiexec passa por Inst(), que aplica WaitForExit(900000). Uma
        # chamada direta de Start-Process msiexec.exe ficaria sem teto e
        # penduraria o passo ate o teto do job (sem despejo de log).
        self.assertEqual(
            len(re.findall(r"Start-Process\s+msiexec\.exe", run)),
            1,
            "msiexec chamado fora de Inst(): sem teto interno",
        )
        self.assertIn("WaitForExit(900000)", run, "msiexec sem teto interno de 900 s")
        self.assertIn("WaitForExit(180000)", run, "self-test sem teto de 180 s")


if __name__ == "__main__":
    unittest.main()
