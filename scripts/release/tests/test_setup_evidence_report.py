#!/usr/bin/env python3
"""Testes de `setup_evidence_report.py` (#2096, S13).

O gerador (`setup_evidence.py`, PR #2231) consome relatorios por plataforma,
mas nada os produzia: um testador escrevia JSON a mao, e JSON a mao nao tem
hash medido, tipo validado contra a matriz nem recusa de artefato ausente.
Este emissor fecha essa lacuna; os testes exigem que ele recuse em vez de
gravar um relatorio que o gerador vai rejeitar depois.
"""

from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

RAIZ = Path(__file__).resolve().parents[3]
EMISSOR = RAIZ / "scripts" / "release" / "setup_evidence_report.py"
SHA = "a" * 40
MATRIZ = {
    "formatos": [
        {"plataforma": "windows", "nome": "exe-nsis"},
        {"plataforma": "linux", "nome": "deb"},
        {"plataforma": "macos", "nome": "dmg"},
    ],
    "evidencias": {
        "por_plataforma": ["instalacao-limpa", "atualizacao"],
        "gerais": ["idiomas", "modalidades", "canais", "retomada"],
    },
}


class EmissorTest(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory()
        self.base = Path(self._tmp.name)
        self.artefatos = self.base / "artefatos"
        self.artefatos.mkdir()
        (self.artefatos / "Garra_0.6.0_x64-setup.exe").write_bytes(b"MZ-NSIS")
        self.matriz = self.base / "matriz.json"
        self.matriz.write_text(json.dumps(MATRIZ), encoding="utf-8")
        self.saida = self.base / "brutos" / "windows-instalacao.json"

    def tearDown(self) -> None:
        self._tmp.cleanup()

    def _ambiente(self, env=None) -> dict[str, str]:
        base = {
            k: v for k, v in os.environ.items()
            if not k.startswith("GITHUB_") and k not in ("USER", "USERNAME")
        }
        base["USER"] = "testador"
        if env:
            base.update(env)
        return base

    def emitir(self, *extra: str, env=None) -> subprocess.CompletedProcess:
        argv = [
            sys.executable,
            str(EMISSOR),
            "--commit", SHA,
            "--matriz", str(self.matriz),
            "--artefatos", str(self.artefatos),
            "--saida", str(self.saida),
            *extra,
        ]
        return subprocess.run(
            argv, capture_output=True, text=True, timeout=60, env=self._ambiente(env)
        )

    def test_gravacao_valida_desktop(self) -> None:
        r = self.emitir(
            "--tipo", "instalacao-limpa",
            "--plataforma", "windows",
            "--status", "success",
            "--artefato", "Garra_0.6.0_x64-setup.exe",
            "--detalhe", "VM limpa Windows 11 23H2; wizard completo",
        )
        self.assertEqual(r.returncode, 0, r.stderr)
        dados = json.loads(self.saida.read_text(encoding="utf-8"))
        self.assertEqual(dados["commit"], SHA)
        self.assertEqual(dados["plataforma"], "windows")
        self.assertEqual(len(dados["execucoes"]), 1)
        execucao = dados["execucoes"][0]
        self.assertEqual(execucao["tipo"], "instalacao-limpa")
        self.assertEqual(execucao["status"], "success")
        self.assertEqual(execucao["artefatos"], ["Garra_0.6.0_x64-setup.exe"])
        self.assertIn("VM limpa", execucao["detalhe"])

    def test_evidencia_geral_sem_artefato_aceita(self) -> None:
        self.saida = self.base / "brutos" / "idiomas.json"
        r = self.emitir(
            "--tipo", "idiomas",
            "--status", "success",
            "--cobertura", "en,pt,es,fr",
        )
        self.assertEqual(r.returncode, 0, r.stderr)
        dados = json.loads(self.saida.read_text(encoding="utf-8"))
        self.assertIsNone(dados["plataforma"])
        self.assertEqual(dados["execucoes"][0]["cobertura"], ["en", "pt", "es", "fr"])

    def _instalacao_com(self, *extra: str) -> subprocess.CompletedProcess:
        return self.emitir(
            "--tipo", "instalacao-limpa",
            "--plataforma", "windows",
            "--status", "success",
            *extra,
        )

    def _recusa_sem_gravar(self, r, trecho: str, codigo: int = 1) -> None:
        self.assertEqual(r.returncode, codigo, r.stderr)
        self.assertIn(trecho, r.stderr)
        self.assertFalse(self.saida.exists(), "recusa nao pode deixar relatorio")

    # O gerador (`setup_evidence._hash_de_artefato`) so aceita o nome simples
    # de um arquivo do staging. O emissor tem de recusar o mesmo, senao grava
    # um relatorio que o gerador rejeita depois.
    def test_artefato_em_subdiretorio_recusa(self) -> None:
        (self.artefatos / "sub").mkdir()
        (self.artefatos / "sub" / "oculto.exe").write_bytes(b"x")
        self._recusa_sem_gravar(
            self._instalacao_com("--artefato", "sub/oculto.exe"), "nome simples"
        )

    def test_artefato_com_caminho_absoluto_recusa(self) -> None:
        fora = self.base / "fora.exe"
        fora.write_bytes(b"x")
        self._recusa_sem_gravar(
            self._instalacao_com("--artefato", str(fora)), "nome simples"
        )

    def test_artefato_relativo_para_fora_recusa(self) -> None:
        (self.base / "fora.exe").write_bytes(b"x")
        self._recusa_sem_gravar(
            self._instalacao_com("--artefato", "../fora.exe"), "nome simples"
        )

    def test_artefato_symlink_recusa(self) -> None:
        fora = self.base / "fora.exe"
        fora.write_bytes(b"x")
        try:
            (self.artefatos / "link.exe").symlink_to(fora)
        except OSError:
            self.skipTest("plataforma sem symlink")
        self._recusa_sem_gravar(
            self._instalacao_com("--artefato", "link.exe"), "nao esta no staging"
        )

    def test_evidencia_geral_citando_artefato_recusa(self) -> None:
        r = self.emitir(
            "--tipo", "retomada",
            "--status", "success",
            "--artefato", "Garra_0.6.0_x64-setup.exe",
        )
        self._recusa_sem_gravar(r, "evidencia geral nao cita artefato")

    def test_plataforma_vazia_e_evidencia_geral(self) -> None:
        r = self.emitir(
            "--tipo", "retomada", "--plataforma", "", "--status", "success",
            "--cobertura", "reinicio",
        )
        self.assertEqual(r.returncode, 0, r.stderr)
        dados = json.loads(self.saida.read_text(encoding="utf-8"))
        self.assertIsNone(dados["plataforma"])

    def test_retomada_sem_cobertura_e_recusada(self) -> None:
        # O tipo "retomada" promete cenarios (plano §9); evidencia sem a lista
        # de cenarios nao prova promessa nenhuma e nao pode ser emitida.
        r = self.emitir("--tipo", "retomada", "--status", "success")
        self._recusa_sem_gravar(r, "sem cobertura")

    def test_diretorio_de_artefatos_ausente_e_ambiente(self) -> None:
        self.artefatos = self.base / "nao-existe"
        r = self.emitir("--tipo", "retomada", "--status", "success")
        self._recusa_sem_gravar(r, "nao existe", codigo=2)

    def test_matriz_que_nao_e_json_e_ambiente(self) -> None:
        self.matriz.write_text("{nao e json", encoding="utf-8")
        r = self.emitir("--tipo", "retomada", "--status", "success")
        self._recusa_sem_gravar(r, "matriz", codigo=2)

    def test_texto_do_usuario_nao_muda_o_codigo_de_saida(self) -> None:
        # Falha de ENTRADA (artefato ausente) continua 1 mesmo que o nome
        # contenha as palavras da mensagem de ambiente.
        self._recusa_sem_gravar(
            self._instalacao_com("--artefato", "matriz ilegivel"),
            "nao esta no staging",
        )

    def test_saida_existente_nao_e_sobrescrita_sem_forcar(self) -> None:
        self.saida.parent.mkdir(parents=True)
        anterior = '{"status": "failure"}\n'
        self.saida.write_text(anterior, encoding="utf-8")
        r = self._instalacao_com("--artefato", "Garra_0.6.0_x64-setup.exe")
        self.assertEqual(r.returncode, 1, r.stderr)
        self.assertIn("ja existe", r.stderr)
        self.assertEqual(self.saida.read_text(encoding="utf-8"), anterior)

        r = self._instalacao_com(
            "--artefato", "Garra_0.6.0_x64-setup.exe", "--forcar"
        )
        self.assertEqual(r.returncode, 0, r.stderr)
        dados = json.loads(self.saida.read_text(encoding="utf-8"))
        self.assertEqual(dados["execucoes"][0]["status"], "success")

    def test_saida_sem_sufixo_json_recusa(self) -> None:
        # O gerador so le `*.json`; outro sufixo sumiria sem ruido.
        self.saida = self.base / "brutos" / "windows.txt"
        self._recusa_sem_gravar(
            self._instalacao_com("--artefato", "Garra_0.6.0_x64-setup.exe"),
            ".json",
        )

    def test_artefato_ausente_no_staging_recusa(self) -> None:
        r = self.emitir(
            "--tipo", "instalacao-limpa",
            "--plataforma", "windows",
            "--status", "success",
            "--artefato", "Garra_0.6.0_inexistente.exe",
        )
        self.assertEqual(r.returncode, 1)
        self.assertIn("inexistente", r.stderr)
        self.assertFalse(self.saida.exists(), "nao pode gravar evidencia parcial")

    def test_tipo_por_plataforma_sem_plataforma_recusa(self) -> None:
        """`instalacao-limpa` sem `--plataforma` cairia nas evidencias gerais,
        onde esse tipo nao existe; gravar assim produziria um relatorio que o
        gerador recusa como tipo fora da matriz."""
        r = self.emitir(
            "--tipo", "instalacao-limpa",
            "--status", "success",
        )
        self.assertEqual(r.returncode, 1)
        self.assertIn("instalacao-limpa", r.stderr)

    def test_tipo_de_outra_plataforma_recusa(self) -> None:
        r = self.emitir(
            "--tipo", "idiomas",
            "--plataforma", "windows",
            "--status", "success",
            "--artefato", "Garra_0.6.0_x64-setup.exe",
        )
        self.assertEqual(r.returncode, 1)
        self.assertIn("idiomas", r.stderr)

    def test_plataforma_fora_da_matriz_recusa(self) -> None:
        r = self.emitir(
            "--tipo", "instalacao-limpa",
            "--plataforma", "freebsd",
            "--status", "success",
            "--artefato", "Garra_0.6.0_x64-setup.exe",
        )
        self.assertEqual(r.returncode, 1)
        self.assertIn("freebsd", r.stderr)

    def test_commit_curto_recusa(self) -> None:
        argv = [
            sys.executable, str(EMISSOR),
            "--commit", "bb1dd4c0",
            "--matriz", str(self.matriz),
            "--artefatos", str(self.artefatos),
            "--saida", str(self.saida),
            "--tipo", "instalacao-limpa",
            "--plataforma", "windows",
            "--status", "success",
            "--artefato", "Garra_0.6.0_x64-setup.exe",
        ]
        r = subprocess.run(argv, capture_output=True, text=True, timeout=60)
        self.assertEqual(r.returncode, 1)
        self.assertIn("40", r.stderr)

    # --- proveniencia de execucao ------------------------------------------
    def test_relatorio_grava_proveniencia_manual(self) -> None:
        r = self.emitir(
            "--tipo", "instalacao-limpa",
            "--plataforma", "windows",
            "--status", "success",
            "--artefato", "Garra_0.6.0_x64-setup.exe",
            "--operador", "michel",
        )
        self.assertEqual(r.returncode, 0, r.stderr)
        dados = json.loads(self.saida.read_text(encoding="utf-8"))
        prov = dados["proveniencia_execucao"]
        self.assertEqual(prov["origem"], "manual")
        self.assertEqual(prov["commit"], SHA)
        self.assertEqual(prov["operador"], "michel")
        self.assertTrue(prov["maquina"])

    def test_ambiente_actions_grava_proveniencia_do_run(self) -> None:
        r = self.emitir(
            "--tipo", "instalacao-limpa",
            "--plataforma", "windows",
            "--status", "success",
            "--artefato", "Garra_0.6.0_x64-setup.exe",
            env={
                "GITHUB_RUN_ID": "987654321",
                "GITHUB_RUN_ATTEMPT": "2",
                "GITHUB_JOB": "smoke-windows",
                "GITHUB_WORKFLOW_REF": "michelbr84/GarraRUST/.github/workflows/desktop.yml@refs/heads/main",
                "GITHUB_SHA": SHA,
                "RUNNER_NAME": "GitHub Actions 7",
                "RUNNER_OS": "Windows",
                "RUNNER_ARCH": "X64",
            },
        )
        self.assertEqual(r.returncode, 0, r.stderr)
        prov = json.loads(self.saida.read_text(encoding="utf-8"))["proveniencia_execucao"]
        self.assertEqual(prov["origem"], "actions")
        self.assertEqual(prov["run_id"], "987654321")
        self.assertEqual(prov["run_attempt"], "2")
        self.assertEqual(prov["job"], "smoke-windows")
        self.assertEqual(prov["runner"]["nome"], "GitHub Actions 7")

    def test_actions_com_sha_de_outro_checkout_recusa(self) -> None:
        r = self.emitir(
            "--tipo", "instalacao-limpa",
            "--plataforma", "windows",
            "--status", "success",
            "--artefato", "Garra_0.6.0_x64-setup.exe",
            env={
                "GITHUB_RUN_ID": "987654321",
                "GITHUB_RUN_ATTEMPT": "1",
                "GITHUB_JOB": "smoke-windows",
                "GITHUB_WORKFLOW_REF": "michelbr84/GarraRUST/.github/workflows/desktop.yml@refs/heads/main",
                "GITHUB_SHA": "b" * 40,
                "RUNNER_NAME": "GitHub Actions 7",
                "RUNNER_OS": "Windows",
                "RUNNER_ARCH": "X64",
            },
        )
        self._recusa_sem_gravar(r, "outro checkout")

    def test_manual_sem_operador_recusa(self) -> None:
        r = self.emitir(
            "--tipo", "instalacao-limpa",
            "--plataforma", "windows",
            "--status", "success",
            "--artefato", "Garra_0.6.0_x64-setup.exe",
            env={"USER": "", "USERNAME": ""},
        )
        self._recusa_sem_gravar(r, "operador")

    def test_plataforma_sem_artefato_recusa(self) -> None:
        r = self.emitir(
            "--tipo", "atualizacao",
            "--plataforma", "linux",
            "--status", "success",
        )
        self.assertEqual(r.returncode, 1)
        self.assertIn("artefato", r.stderr)

    def test_geral_com_cobertura_vazia_recusa(self) -> None:
        self.saida = self.base / "brutos" / "canais.json"
        r = self.emitir(
            "--tipo", "canais",
            "--status", "success",
        )
        self.assertEqual(r.returncode, 1)
        self.assertIn("cobertura", r.stderr)

    def test_canais_sem_execucao_declarada_recusa(self) -> None:
        self.saida = self.base / "brutos" / "canais.json"
        r = self.emitir(
            "--tipo", "canais",
            "--status", "success",
            "--cobertura", "telegram,whatsapp",
        )
        self.assertEqual(r.returncode, 1)
        self.assertIn("execucao", r.stderr)

    def test_canais_com_execucao_invalida_recusa(self) -> None:
        self.saida = self.base / "brutos" / "canais.json"
        r = self.emitir(
            "--tipo", "canais",
            "--status", "success",
            "--cobertura", "telegram,whatsapp",
            "--execucao", "fixture",
        )
        self.assertEqual(r.returncode, 1)
        self.assertIn("execucao", r.stderr)

    def test_canais_com_execucao_real_grava_a_natureza(self) -> None:
        self.saida = self.base / "brutos" / "canais.json"
        r = self.emitir(
            "--tipo", "canais",
            "--status", "success",
            "--cobertura", "telegram,whatsapp",
            "--execucao", "real",
        )
        self.assertEqual(r.returncode, 0, r.stderr)
        dados = json.loads(self.saida.read_text(encoding="utf-8"))
        self.assertEqual(dados["execucoes"][0]["execucao"], "real")

    def test_modalidades_sem_execucao_declarada_recusa(self) -> None:
        # O portao exige a natureza em modalidades (Cloud nao fecha com mock);
        # o emissor precisa recusar antes de gravar.
        self.saida = self.base / "brutos" / "modalidades.json"
        r = self.emitir(
            "--tipo", "modalidades",
            "--status", "success",
            "--cobertura", "local,online,cloud",
        )
        self.assertEqual(r.returncode, 1)
        self.assertIn("execucao", r.stderr)

    def test_modalidades_simulada_grava_a_natureza(self) -> None:
        self.saida = self.base / "brutos" / "modalidades.json"
        r = self.emitir(
            "--tipo", "modalidades",
            "--status", "success",
            "--cobertura", "local,online,cloud",
            "--execucao", "simulado",
        )
        self.assertEqual(r.returncode, 0, r.stderr)
        dados = json.loads(self.saida.read_text(encoding="utf-8"))
        self.assertEqual(dados["execucoes"][0]["execucao"], "simulado")

    def test_status_desconhecido_recusa(self) -> None:
        r = self.emitir(
            "--tipo", "instalacao-limpa",
            "--plataforma", "windows",
            "--status", "ok",
            "--artefato", "Garra_0.6.0_x64-setup.exe",
        )
        self.assertEqual(r.returncode, 1)
        self.assertIn("ok", r.stderr)

    def test_falha_registrada_grava_relatorio_honesto(self) -> None:
        """Um teste que FALHOU e evidencia de execucao: grava-se com o status
        real e o gerador reprova depois. O emissor nao inventa sucesso."""
        r = self.emitir(
            "--tipo", "atualizacao",
            "--plataforma", "macos",
            "--status", "failure",
            "--artefato", "Garra_0.6.0_x64-setup.exe",
            "--detalhe", "quarentena bloqueou a abertura",
        )
        self.assertEqual(r.returncode, 0, r.stderr)
        dados = json.loads(self.saida.read_text(encoding="utf-8"))
        self.assertEqual(dados["execucoes"][0]["status"], "failure")

    def test_matriz_ausente_e_ambiente_incompleto(self) -> None:
        argv = [
            sys.executable, str(EMISSOR),
            "--commit", SHA,
            "--matriz", str(self.base / "nao-existe.json"),
            "--artefatos", str(self.artefatos),
            "--saida", str(self.saida),
            "--tipo", "instalacao-limpa",
            "--plataforma", "windows",
            "--status", "success",
            "--artefato", "Garra_0.6.0_x64-setup.exe",
        ]
        r = subprocess.run(argv, capture_output=True, text=True, timeout=60)
        self.assertEqual(r.returncode, 2)

    def test_fluxo_completo_alimenta_o_gerador(self) -> None:
        """Fim-a-fim: 3 relatorios por plataforma + 4 gerais gravados pelo
        emissor tem de atravessar `setup_evidence.coletar` e resultar em 10
        entradas com sha256 medido do arquivo (nao declarado)."""
        import hashlib

        sys.path.insert(0, str(RAIZ / "scripts" / "release"))
        import setup_evidence  # noqa: PLC0415

        pacotes = {
            "windows": "Garra_0.6.0_x64-setup.exe",
            "linux": "garraia-desktop_0.6.0_amd64.deb",
            "macos": "Garraia_0.6.0_aarch64.dmg",
        }
        for nome in pacotes.values():
            (self.artefatos / nome).write_bytes(b"PKG-" + nome.encode())

        brass = self.base / "brutos"
        for plataforma, nome in pacotes.items():
            for tipo in ("instalacao-limpa", "atualizacao"):
                self.saida = brass / f"{plataforma}-{tipo}.json"
                r = self.emitir(
                    "--tipo", tipo,
                    "--plataforma", plataforma,
                    "--status", "success",
                    "--artefato", nome,
                )
                self.assertEqual(r.returncode, 0, r.stderr)
        for tipo, valor in {
            "idiomas": "en,pt,es,fr",
            "modalidades": "desktop,cli",
            "canais": "telegram,whatsapp",
            "retomada": "reinicio,reboot,cancelamento,recuperacao",
        }.items():
            self.saida = brass / f"{tipo}.json"
            extra = ["--cobertura", valor] if valor else []
            if tipo in ("canais", "modalidades"):
                # Comunicacao externa simulada ate a execucao real: o relatorio
                # declara a natureza e o portao cobra `real` para a promessa.
                extra += ["--execucao", "simulado"]
                if tipo == "modalidades":
                    extra = ["--cobertura", "local,online,cloud", "--execucao", "simulado"]
            r = self.emitir("--tipo", tipo, "--status", "success", *extra)
            self.assertEqual(r.returncode, 0, r.stderr)

        entradas = setup_evidence.coletar(
            brass, commit=SHA, artefatos=self.artefatos, matriz=str(self.matriz)
        )
        self.assertEqual(len(entradas), 10, [e["id"] for e in entradas])
        por_id = {e["id"]: e for e in entradas}
        esperado = hashlib.sha256((self.artefatos / pacotes["windows"]).read_bytes()).hexdigest()
        self.assertEqual(por_id["instalacao-limpa-windows"]["artefatos_sha256"], [esperado])

    def test_fluxo_completo_reprova_status_de_falha(self) -> None:
        sys.path.insert(0, str(RAIZ / "scripts" / "release"))
        import setup_evidence  # noqa: PLC0415

        brass = self.base / "brutos"
        self.saida = brass / "windows.json"
        r = self.emitir(
            "--tipo", "instalacao-limpa",
            "--plataforma", "windows",
            "--status", "failure",
            "--artefato", "Garra_0.6.0_x64-setup.exe",
        )
        self.assertEqual(r.returncode, 0, r.stderr)
        with self.assertRaises(setup_evidence.ErroEvidencia) as ctx:
            setup_evidence.coletar(
                brass, commit=SHA, artefatos=self.artefatos, matriz=str(self.matriz)
            )
        self.assertIn("failure", str(ctx.exception))


if __name__ == "__main__":
    unittest.main()
