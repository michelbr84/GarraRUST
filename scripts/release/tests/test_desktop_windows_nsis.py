"""Instalador NSIS (.exe) do desktop Windows e obrigatorio (#2093, S10).

A promessa da #2093 e **`.exe` NSIS e `.msi`**. O portao da v0.6.0
(`scripts/release/setup_gate.py`, `FORMATOS_OBRIGATORIOS`) ja exige
`("exe-nsis", "msi")` para `windows/x86_64`; o buraco esta no build:

- `scripts/build-installer.ps1` tratava o NSIS como opcional — aviso amarelo e
  seguia verde. Um `cargo tauri build` que saisse 0 sem `-setup.exe` publicava
  um pacote que o portao reprova para sempre, sem nada no log dizendo por que.
- o job de PR `build-installer` do `desktop.yml` so verificava o MSI, entao a
  ausencia do NSIS nunca aparecia antes da tag.
- o passo de publicacao copiava o `.exe` sem `else`: asset ausente sumia em
  silencio.

Estes testes leem os arquivos que o CI executa e reprovam quando a exigencia
regride.
"""

from __future__ import annotations

import unittest
from pathlib import Path

import yaml

REPO_ROOT = Path(__file__).resolve().parents[3]
PS1 = REPO_ROOT / "scripts" / "build-installer.ps1"
DESKTOP_WF = REPO_ROOT / ".github" / "workflows" / "desktop.yml"
RELEASE_WF = REPO_ROOT / ".github" / "workflows" / "release.yml"


def _job_steps(job: str) -> list[dict]:
    dados = yaml.safe_load(DESKTOP_WF.read_text(encoding="utf-8"))
    return list(((dados.get("jobs") or {}).get(job) or {}).get("steps") or [])


class BuildScriptNsis(unittest.TestCase):
    def setUp(self) -> None:
        self.script = PS1.read_text(encoding="utf-8")

    def test_falha_alto_sem_nsis(self):
        # Um NSIS ausente nao pode sair com exit 0: o pacote prometido nao existe.
        self.assertRegex(
            self.script,
            r"throw\s+[\"']nenhum NSIS encontrado",
            "build-installer.ps1 nao falha quando o bundler nao produz -setup.exe",
        )

    def test_nao_declara_nsis_opcional(self):
        # A redacao antiga declarava o NSIS "opcional"; contraria o aceite da S10.
        self.assertNotIn(
            "(opcional)",
            self.script,
            "build-installer.ps1 ainda descreve o NSIS como opcional",
        )

    def test_estagia_nome_estavel(self):
        self.assertIn("garraia-desktop-windows-x86_64-setup.exe", self.script)


class WorkflowPrVerificaOsDois(unittest.TestCase):
    def _verify_step(self) -> str:
        corpo = [
            str(s.get("run") or "")
            for s in _job_steps("build-installer")
            if "Verify" in str(s.get("name") or "")
        ]
        self.assertTrue(corpo, "o job build-installer perdeu a verificacao dos bundles")
        return "\n".join(corpo)

    def test_verifica_msi(self):
        corpo = self._verify_step()
        self.assertIn("garraia-desktop-windows-x86_64.msi", corpo)
        self.assertIn("[ -s \"$msi\" ]", corpo)

    def test_verifica_setup_exe(self):
        corpo = self._verify_step()
        self.assertIn(
            "garraia-desktop-windows-x86_64-setup.exe",
            corpo,
            "o job de PR nao verifica o -setup.exe NSIS",
        )
        self.assertIn("[ -s \"$exe\" ]", corpo)


class PublicacaoNaoSomeEmSilencio(unittest.TestCase):
    def test_setup_exe_ausente_anota_erro(self):
        texto = RELEASE_WF.read_text(encoding="utf-8")
        alvo = "if [ -f artifacts/garraia-desktop-windows/garraia-desktop-windows-x86_64-setup.exe ]"
        idx = texto.find(alvo)
        self.assertNotEqual(idx, -1, "o release.yml nao copia o -setup.exe para a release")
        trecho = texto[idx : idx + 700]
        self.assertIn(
            "::error::",
            trecho,
            "sem else com ::error, um -setup.exe ausente some do log da release",
        )


if __name__ == "__main__":
    unittest.main()
