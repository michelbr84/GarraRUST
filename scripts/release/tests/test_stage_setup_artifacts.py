"""Staging dos pacotes do Setup antes de gerar o manifesto (#2096, S13).

O gerador `setup_manifest.py` recusa qualquer arquivo que nao classifique como
pacote grafico da matriz, e num `release/` real convivem os assets da CLI,
`SHA256SUMS`, os irmaos `<asset>.sha256`, `install.sh`/`install.ps1`,
`latest.json` e o APK. Gerar o manifesto direto sobre `release` aborta o corte
0.6.0 (registrado na #2096).

A correcao e encenar so os pacotes do Setup num diretorio proprio e apontar o
gerador E o portao para ele. Nada e ignorado em silencio: o staging copia
exatamente o que `classificar` reconhece e recusa quando nao sobra pacote.
"""

from __future__ import annotations

import hashlib
import importlib.util
import io
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[3]
RELEASE_DIR = REPO_ROOT / "scripts" / "release"
RELEASE_WF = REPO_ROOT / ".github" / "workflows" / "release.yml"


def _carregar(nome: str):
    caminho = RELEASE_DIR / f"{nome}.py"
    spec = importlib.util.spec_from_file_location(f"_rel_{nome}", caminho)
    modulo = importlib.util.module_from_spec(spec)
    assert spec.loader is not None
    sys.modules[spec.name] = modulo
    spec.loader.exec_module(modulo)
    return modulo


stage = _carregar("stage_setup_artifacts")


def _sha(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


class StagingSelecionaSoPacotesDoSetup(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.origem = Path(self.tmp.name) / "release"
        self.destino = Path(self.tmp.name) / "release-setup" / "artefatos"
        self.origem.mkdir()

    def _criar(self, nome: str, conteudo: bytes = b"x") -> Path:
        p = self.origem / nome
        p.write_bytes(conteudo + nome.encode())
        return p

    def test_copia_pacotes_graficos_e_recusa_os_demais(self) -> None:
        pacotes = [
            "garraia-desktop-windows-x86_64-setup.exe",
            "garraia-desktop-windows-x86_64.msi",
            "garraia-desktop-linux-x86_64.deb",
            "garraia-desktop-linux-x86_64.AppImage",
            "garraia-desktop_0.6.0_x64.dmg",
            "garraia-desktop_0.6.0_aarch64.dmg",
        ]
        alheios = [
            "garraia-linux-x86_64",
            "garraia-linux-x86_64.tar.gz",
            "garraia-windows-x86_64.exe",
            "garraia-windows-x86_64.zip",
            "garraia-mobile-android.apk",
            "SHA256SUMS",
            "install.sh",
            "install.ps1",
            "latest.json",
            "garraia-desktop-linux-x86_64.deb.sha256",
            "garraia-desktop-windows-x86_64.msi.sig",
        ]
        for nome in pacotes + alheios:
            self._criar(nome)

        copiados = stage.encenar(self.origem, self.destino)

        self.assertEqual(sorted(copiados), sorted(pacotes))
        self.assertEqual(
            sorted(p.name for p in self.destino.iterdir()), sorted(pacotes)
        )
        for nome in pacotes:
            self.assertEqual(_sha(self.destino / nome), _sha(self.origem / nome))

    def test_pacote_da_cli_no_lugar_do_desktop_nao_e_copiado(self) -> None:
        # Nome da CLI que tambem termina em .deb: copiar poria a CLI no lugar
        # do produto que o portao promete.
        self._criar("garraia-linux-x86_64.deb")
        with self.assertRaises(stage.ErroStaging):
            stage.encenar(self.origem, self.destino)
        self.assertFalse(self.destino.exists() and any(self.destino.iterdir()))

    def test_diretorio_sem_pacote_do_setup_recusa(self) -> None:
        self._criar("SHA256SUMS")
        self._criar("latest.json")
        with self.assertRaises(stage.ErroStaging):
            stage.encenar(self.origem, self.destino)

    def test_origem_ausente_recusa(self) -> None:
        with self.assertRaises(stage.ErroStaging):
            stage.encenar(self.origem / "nao-existe", self.destino)

    def test_destino_anterior_nao_deixa_pacote_velho(self) -> None:
        self._criar("garraia-desktop-linux-x86_64.deb")
        self.destino.mkdir(parents=True)
        velho = self.destino / "garraia-desktop-linux-x86_64.rpm"
        velho.write_bytes(b"velho")
        stage.encenar(self.origem, self.destino)
        self.assertFalse(velho.exists())
        self.assertTrue((self.destino / "garraia-desktop-linux-x86_64.deb").exists())

    def test_main_retorna_zero_e_lista_o_que_encenou(self) -> None:
        self._criar("garraia-desktop-linux-x86_64.deb")
        saida = io.StringIO()
        with redirect_stdout(saida):
            rc = stage.main([
                "--origem", str(self.origem), "--destino", str(self.destino)
            ])
        self.assertEqual(rc, 0)
        self.assertIn("garraia-desktop-linux-x86_64.deb", saida.getvalue())

    def test_main_retorna_um_quando_nao_ha_pacote(self) -> None:
        self._criar("latest.json")
        with redirect_stdout(io.StringIO()), redirect_stderr(io.StringIO()):
            rc = stage.main([
                "--origem", str(self.origem), "--destino", str(self.destino)
            ])
        self.assertEqual(rc, 1)

    def test_main_retorna_dois_quando_origem_nao_existe(self) -> None:
        with redirect_stdout(io.StringIO()), redirect_stderr(io.StringIO()):
            rc = stage.main([
                "--origem", str(self.origem / "sumiu"), "--destino", str(self.destino)
            ])
        self.assertEqual(rc, 2)


class ReleaseWorkflowUsaODiretorioEncenado(unittest.TestCase):
    def setUp(self) -> None:
        self.texto = RELEASE_WF.read_text(encoding="utf-8")

    def test_gerador_e_portao_leem_o_diretorio_encenado(self) -> None:
        import yaml

        dados = yaml.safe_load(self.texto)
        passos = []
        for job in (dados.get("jobs") or {}).values():
            passos.extend(job.get("steps") or [])
        por_nome = {p.get("name"): p for p in passos}

        manifesto = por_nome["Generate Setup evidence manifest (v0.6.0+)"]
        self.assertIn("--artefatos release-setup/artefatos", manifesto["run"])
        self.assertNotIn("--artefatos release \\", manifesto["run"])
        # O manifesto nao mede nada por conta propria: ele consome o diretorio
        # encenado, e o staging tem de rodar ANTES dele no mesmo job.
        self.assertNotIn("stage_setup_artifacts.py", manifesto["run"])
        nomes = [p.get("name") for p in passos]
        self.assertLess(
            nomes.index("Stage Setup artifacts (v0.6.0+)"),
            nomes.index("Generate Setup evidence manifest (v0.6.0+)"),
            "o staging tem de encenar os pacotes antes de o manifesto ser medido",
        )

        portao = next(
            p for p in passos
            if str(p.get("name", "")).startswith("Setup gate (v0.6.0+)")
        )
        self.assertIn("--artefatos release-setup/artefatos", portao["run"])


if __name__ == "__main__":
    unittest.main()
