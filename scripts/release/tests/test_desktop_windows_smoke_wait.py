"""Espera limitada nos jobs `smoke-windows` e `smoke-windows-nsis` do `desktop.yml`.

Os dois jobs rodam `msiexec`/instalador NSIS e observam o processo com
`Process.WaitForExit(int)` do .NET. Esse overload NAO e um teto confiavel no
Windows: quando o Windows Installer sobe servico/netos que herdam os handles da
console, `WaitForExit(timeout)` pode nao retornar depois do prazo. Ha evidencia
medida: o job 148641976435 (smoke-windows) ficou ~38 min pendurado em
`WaitForExit(600000)` e morreu pelo teto do job sem despejar log; o mesmo padrao
foi corrigido no passo de upgrade do MSI na #2450 (job 162832130682, run
52620092554), que passou a observar `HasExited` + `Stopwatch`.

O padrao certo, ja documentado naquele passo, e: o helper recebe `$timeoutSec`,
observa `HasExited` a cada 500 ms, imprime heartbeat, mata a arvore ao estourar o
prazo e despeja o log. Estes testes leem o YAML que o CI executa e reprovam
quando a espera volta a depender de `WaitForExit(<ms>)`.
"""

from __future__ import annotations

import re
import unittest
from pathlib import Path

import yaml

REPO_ROOT = Path(__file__).resolve().parents[3]
DESKTOP_WF = REPO_ROOT / ".github" / "workflows" / "desktop.yml"

JOBS = ("smoke-windows", "smoke-windows-nsis", "desktop-launch-windows")
# `update-windows` fica de fora: a #2450 ja troca a espera dele por polling e
# este teste passaria a reprovar a base enquanto aquela PR nao for integrada.

# `WaitForExit(<numero>)` e `WaitForExit()` sem prazo: os dois penduram o passo.
WAITFOREXIT_COM_PRAZO = re.compile(r"WaitForExit\(\s*\d")
WAITFOREXIT_SEM_PRAZO = re.compile(r"WaitForExit\(\s*\)")


def _jobs() -> dict:
    dados = yaml.safe_load(DESKTOP_WF.read_text(encoding="utf-8"))
    jobs = dados.get("jobs") or {}
    for nome in JOBS:
        if nome not in jobs:
            raise AssertionError(f"job {nome} ausente de desktop.yml — o teste nao esta medindo nada")
    return jobs


def _scripts(job: str) -> str:
    passos = _jobs()[job].get("steps") or []
    corpo = "\n".join((p.get("run") or "") for p in passos)
    # Comentarios citam o defeito (`WaitForExit(ms)`) de proposito; o que
    # executa e so a linha que nao comeca com '#'.
    return "\n".join(ln for ln in corpo.split("\n") if not ln.strip().startswith("#"))


class EsperaLimitadaNosSmokesWindows(unittest.TestCase):
    def test_nenhum_smoke_windows_usa_waitforexit_com_prazo(self) -> None:
        for job in JOBS:
            with self.subTest(job=job):
                script = _scripts(job)
                achados = sorted(set(WAITFOREXIT_COM_PRAZO.findall(script)))
                self.assertEqual(
                    achados,
                    [],
                    f"{job} ainda espera com WaitForExit(ms) ({len(achados)} ocorrencia(s)): "
                    "o overload com prazo nao retorna enquanto netos do instalador seguram a console",
                )

    def test_nenhum_smoke_windows_usa_waitforexit_sem_prazo(self) -> None:
        for job in JOBS:
            with self.subTest(job=job):
                self.assertNotIn(
                    "WaitForExit()",
                    _scripts(job),
                    f"{job} usa WaitForExit() sem prazo: o passo fica pendurado ate o teto do job",
                )

    def test_nenhuma_chamada_waitforexit_nos_smokes_windows(self) -> None:
        # O proprio `$timeoutSec * 1000` tambem e o overload com prazo; a regra
        # do #2450 e nao depender de WaitForExit de jeito nenhum no Windows.
        for job in JOBS:
            with self.subTest(job=job):
                script = _scripts(job)
                self.assertNotIn(
                    "WaitForExit(",
                    script,
                    f"{job} ainda chama WaitForExit: a espera tem de ser HasExited + Stopwatch",
                )

    def test_helpers_observam_has_exited_com_prazo_proprio(self) -> None:
        for job in JOBS:
            with self.subTest(job=job):
                script = _scripts(job)
                self.assertIn(
                    "$p.HasExited",
                    script,
                    f"{job} nao observa HasExited: falta um laco com prazo proprio",
                )
                self.assertIn(
                    "Stopwatch",
                    script,
                    f"{job} nao mede o prazo com Stopwatch: sem relogio proprio nao ha teto",
                )
        # Os jobs de smoke reaproveitam o helper de espera; ele tem de continuar
        # recebendo o teto por chamada, senao cada espera vira numero magico.
        for job in ("smoke-windows", "smoke-windows-nsis"):
            with self.subTest(job=job):
                self.assertRegex(
                    _scripts(job),
                    r"function\s+Invoke-Bounded\(\$file,\s*\$procArgs,\s*\$timeoutSec",
                    f"{job} perdeu o parametro $timeoutSec do helper de espera",
                )

    def test_estouro_do_prazo_mata_e_despeja_log(self) -> None:
        for job in JOBS:
            with self.subTest(job=job):
                script = _scripts(job)
                self.assertIn(
                    "Kill($true)",
                    script,
                    f"{job} nao mata a arvore do instalador ao estourar o prazo",
                )
                self.assertRegex(
                    script,
                    r'TIMEOUT',
                    f"{job} nao falha com mensagem TIMEOUT explicita",
                )