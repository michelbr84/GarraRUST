"""Extracao do payload do `.rpm` grafico sem confiar no exit code do rpm2cpio (#2094, S11).

Motivo real (run 50813789993, job `Smoke Linux ...`): no ubuntu-22.04 o
`/usr/bin/rpm2cpio` e um binario do rpm 4.17 que ESCREVE o payload inteiro e
sai com **codigo 1** quando o cabecalho nao traz ARCHIVESIZE/LONGARCHIVESIZE —
e o `.rpm` do Tauri nao traz. Com `set -euo pipefail`, o pipeline
`rpm2cpio | cpio` aborta mesmo com a extracao completa: o smoke reprovava por
um codigo de saida que nao descreve o resultado.

O gate continua forte: a extracao agora (1) grava o payload em arquivo, (2)
exige arquivo nao vazio, (3) exige o registro `TRAILER!!!` no fim do arquivo
(truncamento), e (4) exige `cpio` rc 0. Truncar o payload reprova.

Estes testes rodam o script de verdade com um `rpm2cpio` falso que reproduz
o comportamento do rpm 4.17 (payload completo + exit 1), e leem o workflow
para garantir que o `smoke-linux` chama o script em vez do pipeline cru.
"""

from __future__ import annotations

import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

import yaml

REPO_ROOT = Path(__file__).resolve().parents[3]
SCRIPT = REPO_ROOT / "scripts" / "ci" / "extract-rpm-payload.sh"
DESKTOP_WF = REPO_ROOT / ".github" / "workflows" / "desktop.yml"

FAKE_RPM2CPIO = """#!/bin/sh
# Reproduz o rpm 4.17 do ubuntu-22.04: escreve o payload inteiro e sai 1.
cat "$FAKE_PAYLOAD"; exit 1
"""


def _job_steps(job: str) -> list[dict]:
    dados = yaml.safe_load(DESKTOP_WF.read_text(encoding="utf-8"))
    return list((((dados.get("jobs") or {}).get(job) or {}).get("steps") or []))


def _runs(steps: list[dict]) -> str:
    return "\n".join(str(s.get("run") or "") for s in steps)


def _build_payload(dest: Path, entries: dict[str, str]) -> Path:
    """Monta um arquivo cpio (newc) de verdade com as entradas pedidas."""
    tree = dest / "src"
    for nome, conteudo in entries.items():
        alvo = tree / nome
        alvo.parent.mkdir(parents=True, exist_ok=True)
        alvo.write_text(conteudo, encoding="utf-8")
        alvo.chmod(0o755)
    lista = dest / "lista.txt"
    lista.write_text(
        "".join(f"{nome}\n" for nome in entries), encoding="utf-8"
    )
    payload = dest / "payload.cpio"
    with payload.open("wb") as saida:
        subprocess.run(
            ["cpio", "-o", "-H", "newc"],
            cwd=tree,
            stdin=lista.open("rb"),
            stdout=saida,
            check=True,
        )
    return payload


class ExtractRpmPayloadBehavior(unittest.TestCase):
    """O script precisa tolerar o exit 1 do rpm 4.17 e recusar truncamento."""

    def setUp(self) -> None:
        if shutil.which("cpio") is None:
            self.skipTest("cpio ausente: sem ele nao ha como montar o payload de teste")
        self.tmp = Path(tempfile.mkdtemp(prefix="rpm-payload-"))
        self.addCleanup(shutil.rmtree, self.tmp, True)
        self.bin = self.tmp / "bin"
        self.bin.mkdir()
        falso = self.bin / "rpm2cpio"
        falso.write_text(FAKE_RPM2CPIO, encoding="utf-8")
        falso.chmod(0o755)
        self.rpm = self.tmp / "garraia-desktop-linux-x86_64.rpm"
        self.rpm.write_bytes(b"\xed\xab\xee\xdb" + b"\0" * 4096)
        self.dest = self.tmp / "rpm-root"

    def _rodar(self, payload: Path) -> subprocess.CompletedProcess:
        env = dict(os.environ)
        env["PATH"] = f"{self.bin}:{env.get('PATH', '')}"
        env["FAKE_PAYLOAD"] = str(payload)
        return subprocess.run(
            [str(SCRIPT), str(self.rpm), str(self.dest)],
            capture_output=True,
            text=True,
            env=env,
        )

    def test_payload_completo_com_exit_1_do_rpm2cpio_passa(self):
        payload = _build_payload(
            self.tmp,
            {
                "usr/bin/garraia": "#!/bin/sh\necho sidecar\n",
                "usr/lib/garraia-desktop/node/bin/node": "#!/bin/sh\necho node\n",
            },
        )
        proc = self._rodar(payload)
        self.assertEqual(
            proc.returncode,
            0,
            f"extracao completa reprovada pelo exit code do rpm2cpio: "
            f"stdout={proc.stdout!r} stderr={proc.stderr!r}",
        )
        self.assertTrue((self.dest / "usr/bin/garraia").exists())
        self.assertTrue((self.dest / "usr/lib/garraia-desktop/node/bin/node").exists())

    def test_payload_truncado_reprova(self):
        payload = _build_payload(self.tmp, {"usr/bin/garraia": "x" * 4096})
        truncado = self.tmp / "truncado.cpio"
        truncado.write_bytes(payload.read_bytes()[:-1024])
        proc = self._rodar(truncado)
        self.assertNotEqual(proc.returncode, 0, "payload truncado passou pela extracao")
        self.assertRegex(
            (proc.stderr + proc.stdout).lower(),
            r"truncad|premature|trailer",
            "a recusa nao diz por que (truncamento/TRAILER) — diagnostico fraco",
        )

    def test_payload_vazio_reprova(self):
        vazio = self.tmp / "vazio.cpio"
        vazio.write_bytes(b"")
        proc = self._rodar(vazio)
        self.assertNotEqual(proc.returncode, 0, "payload vazio passou pela extracao")

    def test_uso_sem_argumento_reprova(self):
        env = dict(os.environ)
        env["PATH"] = f"{self.bin}:{env.get('PATH', '')}"
        proc = subprocess.run(
            [str(SCRIPT)], capture_output=True, text=True, env=env
        )
        self.assertNotEqual(proc.returncode, 0)
        self.assertIn("uso", (proc.stderr + proc.stdout).lower())

    def test_rpm2cpio_ausente_reprova_com_motivo(self):
        env = dict(os.environ)
        env["PATH"] = "/usr/bin:/bin"
        proc = subprocess.run(
            [str(SCRIPT), str(self.rpm), str(self.dest)],
            capture_output=True,
            text=True,
            env=env,
        )
        if shutil.which("rpm2cpio") is not None:
            self.skipTest("host tem rpm2cpio real: caso nao simula a ausencia")
        self.assertNotEqual(proc.returncode, 0)
        self.assertIn("rpm2cpio", (proc.stderr + proc.stdout).lower())


def _comandos(corpo: str) -> str:
    """So as linhas executaveis: comentario que cita o pipeline nao conta como uso."""
    linhas = [
        linha
        for linha in corpo.splitlines()
        if not linha.lstrip().startswith("#")
    ]
    return "\n".join(linhas)


class WorkflowUsaOScript(unittest.TestCase):
    def test_smoke_linux_nao_pipeia_rpm2cpio_em_cpio(self):
        corpo = _comandos(_runs(_job_steps("smoke-linux")))
        self.assertNotRegex(
            corpo,
            r"rpm2cpio[^\n]*\|\s*cpio",
            "o pipeline cru rpm2cpio|cpio volta a abortar por pipefail com o rpm 4.17",
        )

    def test_smoke_linux_chama_o_script_versionado(self):
        corpo = _runs(_job_steps("smoke-linux"))
        self.assertIn(
            "scripts/ci/extract-rpm-payload.sh",
            corpo,
            "smoke-linux nao usa o script versionado de extracao do payload",
        )
        self.assertIn("rpm_sidecar", corpo)


if __name__ == "__main__":
    unittest.main()
