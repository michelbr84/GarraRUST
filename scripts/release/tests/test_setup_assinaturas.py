"""Produtor medido de `release-setup/assinaturas-<versao>.json` (#2096, S98).

O manifesto (`setup_manifest.py`) copia a assinatura de cada artefato desse
arquivo, e o portao (`setup_gate.py`) reprova qualquer artefato com
`verificada != true` — e, no macOS, exige `notarizacao` stapled/notarized; no
Windows, `tipo == "authenticode"`. Nenhum passo do `release.yml` PRODUZIA esse
arquivo: o gerador do manifesto o lia "se existir" e o corte 0.6.0 abortava com
"assinatura nao verificada" para todos os pacotes, sem dizer o motivo real.

`setup_assinaturas.py` mede cada artefato encenado com a ferramenta do proprio
formato (osslsigncode/Authenticode no Windows, stapler no DMG, apksigner no
APK) e escreve SOMENTE o que conseguiu provar. Formato sem esquema de assinatura
medivel no repositorio (`.deb`, `.rpm`, `.AppImage`) e recusado, nunca marcado
como verificado por semelhanca.

Estes testes rodam o script REAL contra ferramentas falsas (scripts que
imprimem a saida das ferramentas de verdade) e contra um diretorio vazio.
"""

from __future__ import annotations

import hashlib
import json
import subprocess
import sys
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[3]
SCRIPT = REPO_ROOT / "scripts" / "release" / "setup_assinaturas.py"
EMISSOR = REPO_ROOT / "scripts" / "release" / "setup_assinatura_plataforma.py"
WORKFLOW = REPO_ROOT / ".github" / "workflows" / "release.yml"


def _ferramenta_falsa(diretorio: Path, nome: str, saida: str, rc: int) -> Path:
    exe = diretorio / nome
    exe.write_text(f"#!/bin/sh\nprintf '%s\\n' {json.dumps(saida)}\nexit {rc}\n", encoding="utf-8")
    exe.chmod(0o755)
    return exe


def _artefato(diretorio: Path, nome: str) -> Path:
    p = diretorio / nome
    p.write_bytes(b"conteudo de teste")
    return p


class FerramentaDeCadaFormato(unittest.TestCase):
    def setUp(self):
        import tempfile

        self._tmp = tempfile.TemporaryDirectory()
        self.dir = Path(self._tmp.name)

    def tearDown(self):
        self._tmp.cleanup()

    def _rodar(self, *args: str) -> int:
        return int(
            subprocess.run(
                [sys.executable, str(SCRIPT), *args],
                capture_output=True,
                text=True,
                check=False,
            ).returncode
        )

    def test_windows_authenticode_ok(self):
        artefatos = self.dir / "artefatos"
        artefatos.mkdir()
        _artefato(artefatos, "GarraIA_0.6.0_x64-setup.exe")
        _ferramenta_falsa(self.dir, "osslsigncode", "Succeeded", 0)
        saida = self.dir / "assinaturas.json"
        rc = self._rodar(
            "--artefatos", str(artefatos), "--saida", str(saida),
            "--osslsigncode", str(self.dir / "osslsigncode"),
        )
        self.assertEqual(rc, 0)
        dados = json.loads(saida.read_text(encoding="utf-8"))
        entrada = dados["GarraIA_0.6.0_x64-setup.exe"]
        self.assertIs(entrada["verificada"], True)
        self.assertEqual(entrada["tipo"], "authenticode")

    def test_windows_sem_succeeded_recusa(self):
        artefatos = self.dir / "artefatos"
        artefatos.mkdir()
        _artefato(artefatos, "GarraIA_0.6.0_x64-setup.exe")
        _ferramenta_falsa(self.dir, "osslsigncode", "Signature verification: failed", 0)
        saida = self.dir / "assinaturas.json"
        rc = self._rodar(
            "--artefatos", str(artefatos), "--saida", str(saida),
            "--osslsigncode", str(self.dir / "osslsigncode"),
        )
        self.assertEqual(rc, 1)
        self.assertFalse(saida.exists(), "recusa nao pode publicar arquivo parcial")

    def test_dmg_stapled(self):
        artefatos = self.dir / "artefatos"
        artefatos.mkdir()
        _artefato(artefatos, "GarraIA_0.6.0_aarch64.dmg")
        _ferramenta_falsa(self.dir, "stapler", "The validate action worked!", 0)
        saida = self.dir / "assinaturas.json"
        rc = self._rodar(
            "--artefatos", str(artefatos), "--saida", str(saida),
            "--stapler", str(self.dir / "stapler"),
        )
        self.assertEqual(rc, 0)
        entrada = json.loads(saida.read_text(encoding="utf-8"))["GarraIA_0.6.0_aarch64.dmg"]
        self.assertIs(entrada["verificada"], True)
        self.assertEqual(entrada["notarizacao"], "stapled")

    def test_apk_nao_e_pacote_da_matriz(self):
        # O `.apk` nao esta na tabela de formatos do manifesto (a matriz do
        # Setup e desktop); nome fora da tabela nunca e adivinhado.
        artefatos = self.dir / "artefatos"
        artefatos.mkdir()
        _artefato(artefatos, "GarraIA_0.6.0_arm64.apk")
        saida = self.dir / "assinaturas.json"
        rc = self._rodar("--artefatos", str(artefatos), "--saida", str(saida))
        self.assertEqual(rc, 1)
        self.assertFalse(saida.exists())


class RecusaSemInventar(unittest.TestCase):
    def setUp(self):
        import tempfile

        self._tmp = tempfile.TemporaryDirectory()
        self.dir = Path(self._tmp.name)
        self.artefatos = self.dir / "artefatos"
        self.artefatos.mkdir()

    def tearDown(self):
        self._tmp.cleanup()

    def _rodar(self) -> tuple[int, str]:
        proc = subprocess.run(
            [sys.executable, str(SCRIPT), "--artefatos", str(self.artefatos),
             "--saida", str(self.dir / "assinaturas.json")],
            capture_output=True,
            text=True,
            check=False,
        )
        return proc.returncode, proc.stdout + proc.stderr

    def test_linux_sem_esquema_recusa_nomeando_o_formato(self):
        # Nao existe verificacao de assinatura de .deb/.rpm/.AppImage no repo;
        # marcar "verificada" por semelhanca seria inventar prova.
        _artefato(self.artefatos, "GarraIA_0.6.0_amd64.deb")
        _artefato(self.artefatos, "GarraIA-0.6.0-1.x86_64.rpm")
        _artefato(self.artefatos, "GarraIA_0.6.0_amd64.AppImage")
        rc, texto = self._rodar()
        self.assertEqual(rc, 1)
        self.assertIn("sem esquema de assinatura", texto)
        self.assertIn("GarraIA_0.6.0_amd64.deb", texto)
        self.assertFalse((self.dir / "assinaturas.json").exists())

    def test_aceite_risco_emite_alternativa_para_linux_sem_esquema(self):
        # Com o aceite explicito do dono, formato sem assinatura de SO recebe
        # o criterio alternativo (hash + proveniencia + .sig do updater),
        # sempre com tipo proprio e o id do aceite no arquivo.
        _artefato(self.artefatos, "GarraIA_0.6.0_amd64.deb")
        _artefato(self.artefatos, "GarraIA_0.6.0_amd64.AppImage")
        proc = subprocess.run(
            [sys.executable, str(SCRIPT), "--artefatos", str(self.artefatos),
             "--saida", str(self.dir / "assinaturas.json"),
             "--aceite-risco", "s13-2026-12-25"],
            capture_output=True, text=True, check=False,
        )
        self.assertEqual(proc.returncode, 0, proc.stdout + proc.stderr)
        dados = json.loads((self.dir / "assinaturas.json").read_text(encoding="utf-8"))
        for nome in ("GarraIA_0.6.0_amd64.deb", "GarraIA_0.6.0_amd64.AppImage"):
            self.assertEqual(dados[nome], {
                "aceite": "s13-2026-12-25",
                "tipo": "sha256-proveniencia-updater",
                "verificada": True,
            })

    def _rodar_com_aceite(
        self, nome: str, ferramenta: str, saida: str, rc: int
    ) -> tuple[int, str]:
        _artefato(self.artefatos, nome)
        _ferramenta_falsa(self.dir, ferramenta, saida, rc)
        proc = subprocess.run(
            [sys.executable, str(SCRIPT), "--artefatos", str(self.artefatos),
             "--saida", str(self.dir / "assinaturas.json"),
             f"--{ferramenta}", str(self.dir / ferramenta),
             "--aceite-risco", "s13-2026-12-25"],
            capture_output=True, text=True, check=False,
        )
        return proc.returncode, proc.stdout + proc.stderr

    def test_aceite_risco_cobre_pacote_sem_assinatura(self):
        # Mensagens do osslsigncode 2.8 num PE e num MSI sem assinatura, e do
        # stapler num DMG sem ticket.
        for nome, ferramenta, saida, codigo in (
            ("GarraIA_0.6.0_x64-setup.exe", "osslsigncode", "No signature found", 1),
            ("GarraIA_0.6.0_x64_en-US.msi", "osslsigncode", "MSI file has no signature", 1),
            ("GarraIA_0.6.0_aarch64.dmg", "stapler",
             "GarraIA.dmg does not have a ticket stapled to it.", 65),
        ):
            with self.subTest(nome=nome):
                rc, texto = self._rodar_com_aceite(nome, ferramenta, saida, codigo)
                self.assertEqual(rc, 0, texto)
                entrada = json.loads(
                    (self.dir / "assinaturas.json").read_text(encoding="utf-8")
                )[nome]
                self.assertEqual(entrada["tipo"], "sha256-proveniencia-updater")
                self.assertIs(entrada["verificada"], True)
            (self.artefatos / nome).unlink()

    def test_aceite_risco_nao_cobre_assinatura_presente_e_invalida(self):
        # Pacote adulterado depois de assinado, certificado nao confiavel ou
        # saida desconhecida: nada disso e "ausencia de assinatura".
        for nome, ferramenta, saida, codigo in (
            ("GarraIA_0.6.0_x64-setup.exe", "osslsigncode",
             "MISMATCH!!! Signature verification: failed", 1),
            ("GarraIA_0.6.0_x64_en-US.msi", "osslsigncode",
             "Error: self-signed certificate Signature verification: failed", 1),
            ("GarraIA_0.6.0_x64-setup.exe", "osslsigncode",
             "Initialization error or unsupported input file type.", 1),
            ("GarraIA_0.6.0_aarch64.dmg", "stapler", "The validate action failed!", 65),
        ):
            with self.subTest(nome=nome, saida=saida):
                rc, texto = self._rodar_com_aceite(nome, ferramenta, saida, codigo)
                self.assertEqual(rc, 1, texto)
                self.assertIn(nome, texto)
                self.assertFalse((self.dir / "assinaturas.json").exists())
            (self.artefatos / nome).unlink()

    def test_sem_aceite_risco_continua_recusando(self):
        _artefato(self.artefatos, "GarraIA_0.6.0_amd64.deb")
        proc = subprocess.run(
            [sys.executable, str(SCRIPT), "--artefatos", str(self.artefatos),
             "--saida", str(self.dir / "assinaturas.json")],
            capture_output=True, text=True, check=False,
        )
        self.assertEqual(proc.returncode, 1)
        self.assertFalse((self.dir / "assinaturas.json").exists())

    def test_ferramenta_ausente_e_ambiente_incompleto(self):
        # diretorio de artefatos vazio: nada medido, nada a escrever
        rc, texto = self._rodar()
        self.assertEqual(rc, 2)
        self.assertIn("artefatos", texto)


class LaudoAmarradoAosBytes(unittest.TestCase):
    """O laudo `--extra` so vale para os bytes que a plataforma mediu.

    O nome do staging nao tem versao (`garraia-desktop-macos-aarch64.dmg`): sem
    o sha256, o laudo de um corte antigo aprovaria um DMG novo sem ticket.
    """

    NOME = "garraia-desktop-macos-aarch64.dmg"

    def setUp(self):
        import tempfile

        self._tmp = tempfile.TemporaryDirectory()
        self.dir = Path(self._tmp.name)
        self.artefatos = self.dir / "artefatos"
        self.artefatos.mkdir()
        self.dmg = _artefato(self.artefatos, self.NOME)
        self.saida = self.dir / "assinaturas.json"

    def tearDown(self):
        self._tmp.cleanup()

    def _rodar(
        self, entrada: object, extra_args: tuple[str, ...] = ()
    ) -> tuple[int, str]:
        laudo = self.dir / "macos.json"
        laudo.write_text(json.dumps({self.NOME: entrada}), encoding="utf-8")
        proc = subprocess.run(
            [sys.executable, str(SCRIPT), "--artefatos", str(self.artefatos),
             "--saida", str(self.saida), "--extra", str(laudo),
             "--stapler", str(self.dir / "stapler-ausente"), *extra_args],
            capture_output=True,
            text=True,
            check=False,
        )
        return proc.returncode, proc.stdout + proc.stderr

    def _laudo(self, **campos: object) -> dict:
        digest = hashlib.sha256(self.dmg.read_bytes()).hexdigest()
        return {"verificada": True, "notarizacao": "stapled", "sha256": digest, **campos}

    def test_laudo_dos_mesmos_bytes_e_aceito(self):
        rc, texto = self._rodar(self._laudo())
        self.assertEqual(rc, 0, texto)
        self.assertEqual(
            json.loads(self.saida.read_text(encoding="utf-8")),
            {self.NOME: {"verificada": True, "notarizacao": "stapled"}},
        )

    def test_laudo_de_outro_build_com_o_mesmo_nome_e_recusado(self):
        laudo = self._laudo()
        self.dmg.write_bytes(b"build novo, sem ticket")
        rc, texto = self._rodar(laudo)
        self.assertEqual(rc, 1, texto)
        self.assertIn("sha256", texto)
        self.assertFalse(self.saida.exists())

    def test_aceite_risco_nao_cobre_laudo_de_outro_build(self):
        # O aceite de risco cobre ASSINATURA AUSENTE; um laudo que declara outro
        # sha256 e erro de medicao e continua recusando mesmo com o aceite, para
        # nao publicar um pacote que o relatorio da plataforma aponta como outro.
        laudo = self._laudo()
        self.dmg.write_bytes(b"build novo, sem ticket")
        rc, texto = self._rodar(laudo, ("--aceite-risco", "s13-2026-12-25"))
        self.assertEqual(rc, 1, texto)
        self.assertIn("sha256", texto)
        self.assertFalse(self.saida.exists())

    def test_laudo_sem_prova_completa_e_recusado(self):
        sem_hash = self._laudo()
        del sem_hash["sha256"]
        casos = {
            "sem sha256": sem_hash,
            "nao verificada": self._laudo(verificada=False),
            "verificada como texto": self._laudo(verificada="true"),
            "sem notarizacao": self._laudo(notarizacao="ausente"),
            "nao e objeto": True,
        }
        for nome, entrada in casos.items():
            with self.subTest(nome):
                rc, texto = self._rodar(entrada)
                self.assertEqual(rc, 1, texto)
                self.assertIn("recusa:", texto)
                self.assertFalse(self.saida.exists())


class LigacaoNoWorkflow(unittest.TestCase):
    def test_workflow_executa_o_produtor_antes_do_manifesto(self):
        import yaml

        dados = yaml.safe_load(WORKFLOW.read_text(encoding="utf-8"))
        passos = list((dados.get("jobs") or {}).get("release", {}).get("steps") or [])
        corpos = [str(p.get("run") or "") for p in passos]
        produtor = [i for i, c in enumerate(corpos) if "scripts/release/setup_assinaturas.py" in c]
        manifesto = [i for i, c in enumerate(corpos) if "scripts/release/setup_manifest.py" in c]
        self.assertEqual(len(produtor), 1, "release.yml precisa chamar setup_assinaturas.py uma vez")
        self.assertEqual(len(manifesto), 1)
        self.assertLess(produtor[0], manifesto[0], "o manifesto le o arquivo; produzir depois nao adianta")
        corpo = corpos[produtor[0]]
        self.assertIn('--saida "release-setup/assinaturas-${VERSION}.json"', corpo)
        self.assertIn("--aceite-risco", corpo, "a decisao S13 precisa chegar ao produtor")
        self.assertIn("0.6.0", corpo, "a serie 0.5.x mantem o processo atual")

    def test_produtor_citado_nao_e_o_consumidor(self):
        texto = WORKFLOW.read_text(encoding="utf-8")
        self.assertIn('if [ -f "release-setup/assinaturas-${VERSION}.json" ]', texto)

    def _passo_do_produtor(self) -> str:
        import yaml

        dados = yaml.safe_load(WORKFLOW.read_text(encoding="utf-8"))
        passos = list((dados.get("jobs") or {}).get("release", {}).get("steps") or [])
        corpos = [
            str(p.get("run") or "")
            for p in passos
            if "scripts/release/setup_assinaturas.py" in str(p.get("run") or "")
        ]
        self.assertEqual(len(corpos), 1)
        return corpos[0]

    def test_runner_da_release_pode_medir_o_que_entrega(self):
        # O runner da release e ubuntu-latest: o laudo do stapler (só existe no
        # macOS) tem de chegar restaurado do ref de evidencias ANTES do laço
        # --extra; e o Authenticode (.exe/.msi) precisa da ferramenta no runner.
        corpo = self._passo_do_produtor()
        restore = corpo.find("git restore --source=refs/remotes/evidencias-setup")
        self.assertNotEqual(restore, -1, "laudo da plataforma precisa ser restaurado")
        self.assertIn("release-setup/assinaturas-plataforma", corpo[restore:])
        self.assertIn(
            'git cat-file -e "refs/remotes/evidencias-setup:release-setup/assinaturas-plataforma"',
            corpo,
            "restaurar sem conferir a arvore do ref falha em ref sem a pasta",
        )
        loop = corpo.find("for rel in release-setup/assinaturas-plataforma/*.json")
        self.assertNotEqual(loop, -1)
        self.assertLess(restore, loop, "restaurar depois do laço não mede nada")
        self.assertIn("apt-get install -y osslsigncode", corpo)


class LaudoDaPlataforma(unittest.TestCase):
    """O laudo do macOS (`stapler validate`) tem de ter produtor documentado.

    O passo da release (ubuntu-latest) restaura `release-setup/assinaturas-plataforma/*.json`
    do ref `evidencias/setup`, mas nenhum script do repositorio escrevia essa pasta: no
    macOS a ferramenta de medida e a que emite o laudo do proprio pacote. Sem emissor,
    a pasta e magia e o corte 0.6.0 fica sem como produzir o laudo.
    """

    def setUp(self):
        import tempfile

        self._tmp = tempfile.TemporaryDirectory()
        self.dir = Path(self._tmp.name)

    def tearDown(self):
        self._tmp.cleanup()

    def _rodar(self, *args: str) -> tuple[int, str]:
        proc = subprocess.run(
            [sys.executable, str(EMISSOR), *args],
            capture_output=True,
            text=True,
            check=False,
        )
        return proc.returncode, proc.stdout + proc.stderr

    def test_dmg_notarizado_gera_laudo_por_nome_de_artefato(self):
        dmg = self.dir / "garraia-desktop_0.6.0_aarch64.dmg"
        dmg.write_bytes(b"disco de teste")
        _ferramenta_falsa(self.dir, "stapler", "The validate action worked!", 0)
        saida = self.dir / "macos.json"
        rc, texto = self._rodar(
            "--artefatos", str(self.dir), "--saida", str(saida),
            "--stapler", str(self.dir / "stapler"),
        )
        self.assertEqual(rc, 0, texto)
        dados = json.loads(saida.read_text(encoding="utf-8"))
        self.assertIn("garraia-desktop_0.6.0_aarch64.dmg", dados)
        entrada = dados["garraia-desktop_0.6.0_aarch64.dmg"]
        self.assertIs(entrada["verificada"], True)
        self.assertEqual(entrada["notarizacao"], "stapled")

    def test_laudo_emitido_e_aceito_pela_release_so_para_os_mesmos_bytes(self):
        nome = "garraia-desktop-macos-aarch64.dmg"
        artefatos = self.dir / "artefatos"
        artefatos.mkdir()
        dmg = _artefato(artefatos, nome)
        _ferramenta_falsa(self.dir, "stapler", "The validate action worked!", 0)
        laudo = self.dir / "macos.json"
        rc, texto = self._rodar(
            "--artefatos", str(artefatos), "--saida", str(laudo),
            "--stapler", str(self.dir / "stapler"),
        )
        self.assertEqual(rc, 0, texto)

        def release() -> int:
            return subprocess.run(
                [sys.executable, str(SCRIPT), "--artefatos", str(artefatos),
                 "--saida", str(self.dir / "assinaturas.json"), "--extra", str(laudo),
                 "--stapler", str(self.dir / "stapler-ausente")],
                capture_output=True,
                check=False,
            ).returncode

        self.assertEqual(release(), 0)
        dmg.write_bytes(b"build novo, sem ticket")
        self.assertEqual(release(), 1)

    def test_dmg_sem_ticket_recusa_e_nada_escreve(self):
        dmg = self.dir / "garraia-desktop_0.6.0_aarch64.dmg"
        dmg.write_bytes(b"disco de teste")
        _ferramenta_falsa(self.dir, "stapler", "The validate action failed", 1)
        saida = self.dir / "macos.json"
        rc, texto = self._rodar(
            "--artefatos", str(self.dir), "--saida", str(saida),
            "--stapler", str(self.dir / "stapler"),
        )
        self.assertEqual(rc, 1, texto)
        self.assertIn("stapler validate", texto)
        self.assertFalse(saida.exists(), "laudo parcial ou por semelhanca e proibido")

    def test_ferramenta_ausente_e_ambiente_incompleto(self):
        dmg = self.dir / "garraia-desktop_0.6.0_aarch64.dmg"
        dmg.write_bytes(b"disco de teste")
        saida = self.dir / "macos.json"
        rc, texto = self._rodar(
            "--artefatos", str(self.dir), "--saida", str(saida),
            "--stapler", str(self.dir / "stapler-ausente"),
        )
        self.assertEqual(rc, 2, texto)
        self.assertIn("stapler", texto)
        self.assertFalse(saida.exists())


if __name__ == "__main__":
    unittest.main()
