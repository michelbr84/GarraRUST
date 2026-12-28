"""#2095 (S12): o update do macOS tem de provar que a CONFIG do usuario sobrevive.

O job `update-macos` (`desktop.yml`) prova hoje que `~/.garraia/whatsapp/<marcador>`
sobrevive ao upgrade — isso cobre sessao/dados. O criterio de aceite da S12 pede
mais: "Atualizacao mantem nome, prompt, canais, sessões, dados e modelos".
Um marcador de texto num diretorio de dados NAO mostra que o aplicativo novo
continua lendo `config.yml`; um upgrade que regrave os defaults por cima
("save() depois de load()") passaria nesse teste.

Estes testes fixam o comportamento exigido do job:
  1. semear `$HOME/.garraia/config.yml` com campos reais (`agent.system_prompt`,
     `channels`, `mobile.persona`) ANTES do update e medir o sha256 do arquivo;
  2. depois do update, reler o sha256 e exigir o MESMO valor (arquivo intacto);
  3. perguntar ao aplicativo INSTALADO (`garraia config check --json`, com o HOME
     real) qual arquivo ele usou e quantos canais carregou, exigindo o arquivo
     semeado e a contagem semeada — prova de que o binario novo le a config
     preservada, e não de que um arquivo qualquer continua no disco.

O teste abaixo e de wiring (le o workflow e exige shell valido); a prova de
execucao real vem do job no CI macOS, citado no comentario da PR.
"""

from __future__ import annotations

import re
import subprocess
import tempfile
import unittest
from pathlib import Path

import yaml

REPO = Path(__file__).resolve().parents[3]
DESKTOP_YML = REPO / ".github" / "workflows" / "desktop.yml"
# O corpo do teste e um script so, chamado pelos dois jobs (arm64 e Intel).
CORPO = "scripts/ci/update-app-macos.sh"


def _job_update_macos() -> dict:
    dados = yaml.safe_load(DESKTOP_YML.read_text(encoding="utf-8"))
    return dados["jobs"]["update-macos"]


def _scripts_do_job() -> list[str]:
    scripts = []
    for passo in _job_update_macos().get("steps", []):
        script = passo.get("run")
        if isinstance(script, str):
            scripts.append(script)
            if CORPO in script:
                scripts.append((REPO / CORPO).read_text(encoding="utf-8"))
    return scripts


def _script_completo() -> str:
    """Shell do job como um todo: semear num passo e conferir em outro e valido."""
    return "\n".join(_scripts_do_job())


class UpdateMacosPreservaConfig(unittest.TestCase):
    def setUp(self) -> None:
        self.job = _job_update_macos()
        self.script = _script_completo()

    def test_job_roda_em_macos_latest(self) -> None:
        self.assertEqual(self.job["runs-on"], "macos-latest")

    def test_shell_do_job_e_valido(self) -> None:
        self.assertTrue(self.script, "job update-macos sem nenhum `run:`")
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

    def test_semeia_config_real_antes_do_update(self) -> None:
        self.assertIn("config.yml", self.script, "job precisa semear um config.yml real")
        # Campos REAIS do AppConfig (crates/garraia-config/src/model.rs): um yaml
        # inventado passaria no teste e reprovaria na carga do app.
        for campo in ("agent:", "system_prompt:", "channels:", "mobile:", "persona:"):
            self.assertIn(campo, self.script, f"config semeada sem {campo!r}")

    def test_mede_sha256_antes_e_depois(self) -> None:
        linhas = [
            l
            for l in self.script.splitlines()
            if "shasum -a 256" in l or "sha256sum" in l
        ]
        self.assertGreaterEqual(len(linhas), 2, "sha256 antes E depois do update")
        # A comparacao tem de reprovar o job, nao apenas imprimir.
        self.assertRegex(
            self.script,
            r'if \[ "\$(sha|sha_antes|antes|config_antes)" != "\$(sha|sha_depois|depois|config_depois)" \]',
        )

    def test_pergunta_ao_app_instalado_qual_config_usou(self) -> None:
        self.assertIn("config check --json", self.script)
        self.assertIn("channels_count", self.script)
        self.assertIn("file_used", self.script)

    def test_campos_semeados_sao_do_schema_real(self) -> None:
        """Os campos do config semeado existem no schema Rust do repo."""
        modelo = (REPO / "crates" / "garraia-config" / "src" / "model.rs").read_text(
            encoding="utf-8"
        )
        for campo in ("pub system_prompt", "pub persona", "pub channels"):
            self.assertIn(campo, modelo)


if __name__ == "__main__":
    unittest.main()
