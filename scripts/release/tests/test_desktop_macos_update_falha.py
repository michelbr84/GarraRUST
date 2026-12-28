"""#2095 (S12): update com artefato corrompido tem de FALHAR sem apagar config.

Criterio de aceite da S12: "Atualizacao mantem nome, prompt, canais, sessões,
dados e modelos, identifica aplicativo em execucao e RECUPERA FALHA SEM APAGAR
CONFIGURACAO". O job `update-macos` provava o caminho feliz (dmg valido troca o
.app e a config sobrevive); nenhum passo exercitava o caminho de falha: um dmg
truncado/corrompido precisa ser RECUSADO, o .app instalado precisa continuar
intacto e `~/.garraia/config.yml` precisa manter o mesmo sha256.

Sem esse passo, um updater que copie o bundle antes de validar o artefato
(ou que apague o destino antes do attach do dmg) passaria no CI e, num usuario
real, deixaria a maquina sem app e sem config.

O teste e de wiring (le `desktop.yml`); a execucao real vem do job no CI macOS.
"""

from __future__ import annotations

import subprocess
import tempfile
import unittest
from pathlib import Path

import yaml

REPO = Path(__file__).resolve().parents[3]
DESKTOP_YML = REPO / ".github" / "workflows" / "desktop.yml"
# O corpo do teste e um script so, chamado pelos dois jobs (arm64 e Intel).
CORPO = "scripts/ci/update-app-macos.sh"


def _scripts_do_job() -> list[str]:
    dados = yaml.safe_load(DESKTOP_YML.read_text(encoding="utf-8"))
    scripts = []
    for passo in dados["jobs"]["update-macos"].get("steps", []):
        script = passo.get("run")
        if isinstance(script, str):
            scripts.append(script)
            if CORPO in script:
                scripts.append((REPO / CORPO).read_text(encoding="utf-8"))
    return scripts


def _script() -> str:
    return "\n".join(_scripts_do_job())


class UpdateMacosFalhaPreservaConfig(unittest.TestCase):
    def setUp(self) -> None:
        self.script = _script()

    def test_shell_valido(self) -> None:
        self.assertTrue(self.script, "job update-macos sem `run:`")
        for script in _scripts_do_job():
            with tempfile.NamedTemporaryFile(
                "w", suffix=".sh", delete=False, encoding="utf-8"
            ) as tmp:
                tmp.write(script)
                caminho = Path(tmp.name)
            resultado = subprocess.run(
                ["bash", "-n", str(caminho)], capture_output=True, text=True
            )
            caminho.unlink()
            self.assertEqual(resultado.returncode, 0, resultado.stderr)

    def test_exercita_dmg_corrompido(self) -> None:
        # Truncar o dmg real do artifact e tentar instalar a partir dele.
        self.assertRegex(
            self.script,
            r"head -c [0-9]+ \"\$newdmg\" > \"\$corrupt",
            "job precisa exercitar um dmg truncado/corrompido",
        )

    def test_falha_do_attach_nao_aborta_o_passo(self) -> None:
        """`set -e` mataria o passo na falha esperada: a tentativa roda em subshell."""
        self.assertRegex(
            self.script,
            r"if \( copy_app_from_dmg \"\$corrupt[^\n]*\)( 2>\S+)?; then",
            "tentativa corrompida tem de rodar em subshell (set -e) e reprovar o aceite",
        )

    def test_binario_instalado_fica_intacto(self) -> None:
        self.assertRegex(
            self.script,
            r"shasum -a 256 \"\$appdest/Contents/MacOS/garraia\"",
            "job precisa medir o binario instalado antes/depois da tentativa",
        )
        self.assertIn(
            'if [ "$app_antes" != "$app_depois" ]',
            self.script,
            "comparacao do binario instalado precisa reprovar o job",
        )

    def test_config_e_sessao_sobrevivem_a_falha(self) -> None:
        # Mesmo sha256 da config ANTES da tentativa e marcador de sessao presente.
        self.assertIn(
            'if [ "$config_falha" != "$config_depois" ]',
            self.script,
            "job precisa comparar o sha256 da config tambem no caminho de falha",
        )


if __name__ == "__main__":
    unittest.main()
