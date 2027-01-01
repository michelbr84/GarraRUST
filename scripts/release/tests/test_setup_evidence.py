"""Testes do gerador de evidencias do Setup (`scripts/release/setup_evidence.py`).

Motivo: o passo *Generate Setup evidence manifest* do `release.yml` passa
`--evidencias release-setup/evidencias-${VERSION}.json`, mas nenhum script
produzia esse arquivo e um arquivo versionado nao pode carregar o SHA dele
mesmo (autorreferencia). O gerador compoe as evidencias a partir dos relatorios
que cada job de teste publica NO MESMO run, medindo o sha256 dos pacotes
encenados, e recusa: relatorio de outro commit, status que nao prova execucao,
artefato citado que nao esta no staging, cobertura ausente, plataforma da
matriz sem evidencia e diretorio de relatorios vazio.

Ele NAO inventa evidencia: nada vira `success` sem o relatorio declarar
`success`, e o conjunto gerado obrigatoriamente passa pelo mesmo contrato que o
`setup_manifest.py` rele e o `setup_gate.py` avalia.
"""

from __future__ import annotations

import hashlib
import importlib.util
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

RELEASE_DIR = Path(__file__).resolve().parents[1]
MODULE_PATH = RELEASE_DIR / "setup_evidence.py"
_spec = importlib.util.spec_from_file_location("setup_evidence", MODULE_PATH)
assert _spec and _spec.loader
setup_evidence = importlib.util.module_from_spec(_spec)
sys.modules["setup_evidence"] = setup_evidence
_spec.loader.exec_module(setup_evidence)

MATRIZ_PATH = RELEASE_DIR.parents[1] / "release-setup" / "matriz-v0.6.0.json"
MATRIZ = json.loads(MATRIZ_PATH.read_text(encoding="utf-8"))

_gate_spec = importlib.util.spec_from_file_location("setup_gate", RELEASE_DIR / "setup_gate.py")
assert _gate_spec and _gate_spec.loader
setup_gate = importlib.util.module_from_spec(_gate_spec)
sys.modules["setup_gate"] = setup_gate
_gate_spec.loader.exec_module(setup_gate)

SHA = "c" * 40
SHA_ANTERIOR = "d" * 40
VERSAO = "0.6.0"

NOMES = (
    "Garra_0.6.0_x64-setup.exe",
    "Garra_0.6.0_x64_en-US.msi",
    "Garra_0.6.0_amd64.AppImage",
    "garra_0.6.0_amd64.deb",
    "garra-0.6.0-1.x86_64.rpm",
    "Garra_0.6.0_aarch64.dmg",
    "Garra_0.6.0_x64.dmg",
)

POR_PLATAFORMA = {
    "windows": ["Garra_0.6.0_x64-setup.exe", "Garra_0.6.0_x64_en-US.msi"],
    "linux": [
        "Garra_0.6.0_amd64.AppImage",
        "garra_0.6.0_amd64.deb",
        "garra-0.6.0-1.x86_64.rpm",
    ],
    "macos": ["Garra_0.6.0_aarch64.dmg", "Garra_0.6.0_x64.dmg"],
}

COBERTURA = {
    "idiomas": ["pt-BR", "en", "es", "fr"],
    "modalidades": ["local", "online-nativo", "online-claude", "cloud"],
    "canais": ["telegram", "whatsapp"],
    "retomada": ["instalacao-interrompida"],
}

PROVENIENCIA_ACTIONS = {
    "origem": "actions",
    "commit": SHA,
    "run_id": "12345678901",
    "run_attempt": "1",
    "job": "smoke-windows",
    "workflow_ref": "michelbr84/GarraRUST/.github/workflows/desktop.yml@refs/heads/main",
    "runner": {"nome": "GitHub Actions 1", "os": "Linux", "arch": "X64"},
}

PROVENIENCIA_MANUAL = {
    "origem": "manual",
    "commit": SHA,
    "operador": "michel",
    "maquina": "vm-win11-setup",
}


class Base(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.root = Path(self._tmp.name)
        self.art = self.root / "staging"
        self.art.mkdir()
        self.hashes = {}
        for nome in NOMES:
            conteudo = ("bytes de " + nome).encode()
            (self.art / nome).write_bytes(conteudo)
            self.hashes[nome] = hashlib.sha256(conteudo).hexdigest()
        self.rel = self.root / "relatorios"
        self.rel.mkdir()

    def tearDown(self):
        self._tmp.cleanup()

    # --- helpers -----------------------------------------------------------
    def relatorio_plataforma(self, plataforma, *, commit=SHA, status="success"):
        return {
            "commit": commit,
            "plataforma": plataforma,
            "proveniencia_execucao": dict(PROVENIENCIA_ACTIONS, commit=commit),
            "execucoes": [
                {
                    "tipo": tipo,
                    "status": status,
                    "artefatos": POR_PLATAFORMA[plataforma],
                    "detalhe": f"{tipo} em {plataforma}",
                }
                for tipo in ("instalacao-limpa", "atualizacao")
            ],
        }

    def relatorio_geral(self, *, commit=SHA, status="success", cobertura=None):
        cobertura = COBERTURA if cobertura is None else cobertura
        execucoes = []
        for tipo, itens in cobertura.items():
            execucao = {"tipo": tipo, "status": status, "cobertura": list(itens),
                        "detalhe": f"{tipo} verificado"}
            # `canais` e `modalidades` declaram se a execucao foi real ou
            # simulada (plano §9; Cloud nao fecha com mock).
            if tipo in ("canais", "modalidades"):
                execucao["execucao"] = "real"
            execucoes.append(execucao)
        return {
            "commit": commit,
            "plataforma": None,
            "proveniencia_execucao": dict(PROVENIENCIA_MANUAL, commit=commit),
            "execucoes": execucoes,
        }

    def escrever(self, nome, dados):
        caminho = self.rel / nome
        caminho.write_text(json.dumps(dados), encoding="utf-8")
        return caminho

    def escrever_completo(self, **kwargs):
        for plataforma in ("windows", "linux", "macos"):
            self.escrever(f"{plataforma}.json", self.relatorio_plataforma(plataforma, **kwargs))
        self.escrever("geral.json", self.relatorio_geral(**kwargs))

    def coletar(self, **kwargs):
        return setup_evidence.coletar(
            self.rel, commit=SHA, artefatos=self.art, matriz=MATRIZ, **kwargs
        )


class TestColetar(Base):
    def test_gera_as_dez_evidencias_exigidas_pela_matriz(self):
        self.escrever_completo()
        evidencias = self.coletar()

        self.assertEqual(len(evidencias), 10)
        self.assertEqual(
            {(e["tipo"], e.get("plataforma")) for e in evidencias},
            {
                (tipo, plataforma)
                for plataforma in ("windows", "linux", "macos")
                for tipo in ("instalacao-limpa", "atualizacao")
            }
            | {(tipo, None) for tipo in COBERTURA},
        )
        for ev in evidencias:
            self.assertEqual(ev["commit"], SHA)
            self.assertEqual(ev["status"], "success")
            self.assertTrue(ev["id"])

    def test_hashes_saem_dos_arquivos_encenados_e_nao_do_relatorio(self):
        relatorio = self.relatorio_plataforma("windows")
        relatorio["execucoes"][0]["artefatos"] = ["Garra_0.6.0_x64-setup.exe"]
        relatorio["execucoes"][1]["artefatos"] = ["Garra_0.6.0_x64_en-US.msi"]
        self.escrever("windows.json", relatorio)
        self.escrever("linux.json", self.relatorio_plataforma("linux"))
        self.escrever("macos.json", self.relatorio_plataforma("macos"))
        self.escrever("geral.json", self.relatorio_geral())

        evidencias = self.coletar()
        por_tipo = {(e["tipo"], e.get("plataforma")): e for e in evidencias}
        self.assertEqual(
            por_tipo[("instalacao-limpa", "windows")]["artefatos_sha256"],
            [self.hashes["Garra_0.6.0_x64-setup.exe"]],
        )
        self.assertEqual(
            por_tipo[("atualizacao", "windows")]["artefatos_sha256"],
            [self.hashes["Garra_0.6.0_x64_en-US.msi"]],
        )

    def test_cobertura_dos_relatorios_gerais_e_preservada(self):
        self.escrever_completo()
        evidencias = self.coletar()
        por_tipo = {e["tipo"]: e for e in evidencias if e.get("plataforma") is None}
        self.assertEqual(por_tipo["idiomas"]["cobertura"], COBERTURA["idiomas"])

    def test_canais_sem_natureza_de_execucao_recusa(self):
        # O portao so conta canal com execucao `real`; o gerador precisa exigir
        # a declaracao, senao o relatorio nao pode ser provado em lugar nenhum.
        relatorio = self.relatorio_geral()
        for execucao in relatorio["execucoes"]:
            if execucao["tipo"] == "canais":
                execucao.pop("execucao", None)
        self.escrever("geral.json", relatorio)
        self.escrever("windows.json", self.relatorio_plataforma("windows"))
        self.escrever("linux.json", self.relatorio_plataforma("linux"))
        self.escrever("macos.json", self.relatorio_plataforma("macos"))
        with self.assertRaises(setup_evidence.ErroEvidencia) as ctx:
            self.coletar()
        self.assertIn("execucao", str(ctx.exception))

    def test_canais_com_natureza_invalida_recusa(self):
        relatorio = self.relatorio_geral()
        for execucao in relatorio["execucoes"]:
            if execucao["tipo"] == "canais":
                execucao["execucao"] = "fixture"
        self.escrever("geral.json", relatorio)
        self.escrever("windows.json", self.relatorio_plataforma("windows"))
        self.escrever("linux.json", self.relatorio_plataforma("linux"))
        self.escrever("macos.json", self.relatorio_plataforma("macos"))
        with self.assertRaises(setup_evidence.ErroEvidencia) as ctx:
            self.coletar()
        self.assertIn("execucao", str(ctx.exception))

    def test_canais_simulado_e_preservado_sem_perder_a_natureza(self):
        relatorio = self.relatorio_geral()
        for execucao in relatorio["execucoes"]:
            if execucao["tipo"] == "canais":
                execucao["execucao"] = "simulado"
        self.escrever("geral.json", relatorio)
        self.escrever("windows.json", self.relatorio_plataforma("windows"))
        self.escrever("linux.json", self.relatorio_plataforma("linux"))
        self.escrever("macos.json", self.relatorio_plataforma("macos"))
        evidencias = self.coletar()
        por_tipo = {e["tipo"]: e for e in evidencias if e.get("plataforma") is None}
        self.assertEqual(por_tipo["canais"]["execucao"], "simulado")

    def test_modalidades_sem_natureza_de_execucao_recusa(self):
        # O portao so aceita `cloud` com execucao real e exige a declaracao em
        # toda evidencia de modalidades: o gerador precisa recusar a ausencia.
        relatorio = self.relatorio_geral()
        for execucao in relatorio["execucoes"]:
            if execucao["tipo"] == "modalidades":
                execucao.pop("execucao", None)
        self.escrever("geral.json", relatorio)
        self.escrever("windows.json", self.relatorio_plataforma("windows"))
        self.escrever("linux.json", self.relatorio_plataforma("linux"))
        self.escrever("macos.json", self.relatorio_plataforma("macos"))
        with self.assertRaises(setup_evidence.ErroEvidencia) as ctx:
            self.coletar()
        self.assertIn("execucao", str(ctx.exception))

    def test_modalidades_simulada_e_preservada_sem_perder_a_natureza(self):
        relatorio = self.relatorio_geral()
        for execucao in relatorio["execucoes"]:
            if execucao["tipo"] == "modalidades":
                execucao["execucao"] = "simulado"
        self.escrever("geral.json", relatorio)
        self.escrever("windows.json", self.relatorio_plataforma("windows"))
        self.escrever("linux.json", self.relatorio_plataforma("linux"))
        self.escrever("macos.json", self.relatorio_plataforma("macos"))
        evidencias = self.coletar()
        por_tipo = {e["tipo"]: e for e in evidencias if e.get("plataforma") is None}
        self.assertEqual(por_tipo["modalidades"]["execucao"], "simulado")

    def test_modalidades_local_e_online_em_fontes_distintas_cobrem_a_promessa(self):
        # O produtor (`setup_modalidades.py`) roda UMA modalidade por invocacao,
        # entao local e online chegam em relatorios separados. Recusar a segunda
        # como "duplicada" tornava a promessa `modalidades` impossivel de
        # coletar: o portao cobra os dois itens e nenhuma evidencia unica os cobre.
        geral = self.relatorio_geral()
        geral["execucoes"] = [e for e in geral["execucoes"] if e["tipo"] != "modalidades"]
        self.escrever("geral.json", geral)
        self.escrever("windows.json", self.relatorio_plataforma("windows"))
        self.escrever("linux.json", self.relatorio_plataforma("linux"))
        self.escrever("macos.json", self.relatorio_plataforma("macos"))
        for modo in ("local", "online"):
            self.escrever(
                f"modalidades-{modo}.json",
                {
                    "commit": SHA,
                    "plataforma": None,
                    "proveniencia_execucao": dict(PROVENIENCIA_MANUAL, commit=SHA),
                    "execucoes": [
                        {
                            "tipo": "modalidades",
                            "status": "success",
                            "execucao": "real",
                            "cobertura": [modo],
                            "detalhe": f"jornada {modo}",
                        }
                    ],
                },
            )
        evidencias = self.coletar(
            promessas={"modalidades": ["local", "online"]},
        )
        modalidades = [e for e in evidencias if e["tipo"] == "modalidades"]
        coberto = sorted(item for e in modalidades for item in e.get("cobertura") or [])
        self.assertEqual(coberto, ["local", "online"])
        self.assertEqual({e["execucao"] for e in modalidades}, {"real"})

    def test_modalidades_com_cobertura_repetida_em_duas_fontes_reprova(self):
        # Duas fontes do MESMO alvo continuam ambiguas: qual execucao provou
        # `local`? Somar esconderia a duplicata em vez de recusar.
        geral = self.relatorio_geral()
        geral["execucoes"] = [e for e in geral["execucoes"] if e["tipo"] != "modalidades"]
        self.escrever("geral.json", geral)
        self.escrever("windows.json", self.relatorio_plataforma("windows"))
        self.escrever("linux.json", self.relatorio_plataforma("linux"))
        self.escrever("macos.json", self.relatorio_plataforma("macos"))
        for nome in ("a-local.json", "b-local.json"):
            self.escrever(
                nome,
                {
                    "commit": SHA,
                    "plataforma": None,
                    "proveniencia_execucao": dict(PROVENIENCIA_MANUAL, commit=SHA),
                    "execucoes": [
                        {
                            "tipo": "modalidades",
                            "status": "success",
                            "execucao": "real",
                            "cobertura": ["local"],
                        }
                    ],
                },
            )
        with self.assertRaises(setup_evidence.ErroEvidencia) as ctx:
            self.coletar()
        self.assertIn("duplicada", str(ctx.exception))

    def test_conjunto_gerado_passa_no_portao(self):
        self.escrever_completo()
        evidencias = self.coletar()

        # O portao avalia o manifesto inteiro; aqui basta provar que a lista
        # gerada satisfaz o contrato de evidencias do proprio portao.
        artefatos_reais = {nome: sha for nome, sha in self.hashes.items()}
        tem_por_plataforma = {
            (e["plataforma"], e["tipo"]) for e in evidencias if e.get("plataforma")
        }
        exigidas = {
            (plataforma, tipo)
            for plataforma in ("windows", "linux", "macos")
            for tipo in MATRIZ["evidencias"]["por_plataforma"]
        }
        self.assertEqual(tem_por_plataforma, exigidas)
        citados = {h for e in evidencias for h in e.get("artefatos_sha256") or []}
        self.assertTrue(citados <= set(artefatos_reais.values()))


class TestNegativos(Base):
    def test_relatorio_de_outro_commit_reprova(self):
        self.escrever_completo()
        self.escrever("macos.json", self.relatorio_plataforma("macos", commit=SHA_ANTERIOR))
        with self.assertRaises(setup_evidence.ErroEvidencia) as ctx:
            self.coletar()
        self.assertIn("commit", str(ctx.exception).lower())

    def test_status_que_nao_prova_execucao_reprova(self):
        self.escrever_completo()
        relatorio = self.relatorio_plataforma("linux", status="skipped")
        self.escrever("linux.json", relatorio)
        with self.assertRaises(setup_evidence.ErroEvidencia) as ctx:
            self.coletar()
        self.assertIn("skipped", str(ctx.exception))

    def test_artefato_citado_ausente_no_staging_reprova(self):
        self.escrever_completo()
        relatorio = self.relatorio_plataforma("windows")
        relatorio["execucoes"][0]["artefatos"] = ["Garra_0.6.0_x64-setup.exe", "sumiu.exe"]
        self.escrever("windows.json", relatorio)
        with self.assertRaises(setup_evidence.ErroEvidencia) as ctx:
            self.coletar()
        self.assertIn("sumiu.exe", str(ctx.exception))

    def test_plataforma_sem_evidencia_reprova_nomeando_o_alvo(self):
        for plataforma in ("windows", "linux"):
            self.escrever(f"{plataforma}.json", self.relatorio_plataforma(plataforma))
        self.escrever("geral.json", self.relatorio_geral())
        with self.assertRaises(setup_evidence.ErroEvidencia) as ctx:
            self.coletar()
        self.assertIn("macos", str(ctx.exception))

    def test_evidencia_geral_sem_cobertura_reprova(self):
        self.escrever_completo()
        cobertura = dict(COBERTURA)
        cobertura["canais"] = []
        self.escrever("geral.json", self.relatorio_geral(cobertura=cobertura))
        with self.assertRaises(setup_evidence.ErroEvidencia) as ctx:
            self.coletar()
        self.assertIn("canais", str(ctx.exception))

    def test_cobertura_prometida_nao_coberta_reprova(self):
        self.escrever_completo()
        with self.assertRaises(setup_evidence.ErroEvidencia) as ctx:
            self.coletar(promessas={"idiomas": ["pt-BR", "de"]})
        self.assertIn("de", str(ctx.exception))

    def test_recusa_nomeia_todas_as_promessas_descobertas(self):
        """Uma recusa por vez esconde as demais lacunas do mesmo candidato.

        Com duas promessas descobertas, a mensagem do gerador precisa listar as
        duas: quem le o run tem de ver o conjunto, não só a primeira.
        """
        self.escrever_completo()
        with self.assertRaises(setup_evidence.ErroEvidencia) as ctx:
            self.coletar(
                promessas={"idiomas": ["pt-BR", "de"], "retomada": ["reboot"]}
            )
        mensagem = str(ctx.exception)
        self.assertIn("nao inclui: de", mensagem)
        self.assertIn("reboot", mensagem)

    def test_recusa_nomeia_relatorio_ausente_e_cobertura_descoberta(self):
        """Relatorio ausente e promessa descoberta saem na MESMA recusa.

        Parar na ausencia de relatorio escondia que a cobertura dos relatorios
        existentes tambem estava incompleta — o leitor do run descobria a
        segunda lacuna so depois de emitir a primeira.
        """
        for plataforma in ("windows", "linux"):
            self.escrever(f"{plataforma}.json", self.relatorio_plataforma(plataforma))
        self.escrever("geral.json", self.relatorio_geral())
        with self.assertRaises(setup_evidence.ErroEvidencia) as ctx:
            self.coletar(promessas={"idiomas": ["pt-BR", "de"]})
        mensagem = str(ctx.exception)
        self.assertIn("macos", mensagem)
        self.assertIn("nao inclui: de", mensagem)

    def test_cenario_de_retomada_prometido_fora_da_cobertura_reprova(self):
        self.escrever_completo()
        with self.assertRaises(setup_evidence.ErroEvidencia) as ctx:
            self.coletar(
                promessas={"retomada": ["instalacao-interrompida", "reboot"]}
            )
        self.assertIn("reboot", str(ctx.exception))

    def _relatorio_windows_formato(self, formato_artefato):
        """Relatorio de UM formato windows: um job instala o NSIS, outro o MSI."""
        return {
            "commit": SHA,
            "plataforma": "windows",
            "proveniencia_execucao": dict(PROVENIENCIA_ACTIONS, commit=SHA),
            "execucoes": [
                {
                    "tipo": "instalacao-limpa",
                    "status": "success",
                    "artefatos": [formato_artefato],
                    "detalhe": f"instalacao limpa de {formato_artefato}",
                }
            ],
        }

    def test_formatos_em_relatorios_distintos_somam_pacotes_do_alvo(self):
        # O NSIS e o MSI sao instalados em jobs separados (cada runner prova um
        # formato). O portao exige os dois pacotes na evidencia do alvo
        # windows/instalacao-limpa: juntar as fontes do mesmo run e o que
        # permite a evidencia citar o formato que o outro job executou.
        self.escrever_completo()
        self.rel.joinpath("windows.json").unlink()
        somente_atualizacao = self.relatorio_plataforma("windows")
        somente_atualizacao["execucoes"] = somente_atualizacao["execucoes"][1:]
        self.escrever("windows-atualizacao.json", somente_atualizacao)
        self.escrever(
            "windows-nsis.json",
            self._relatorio_windows_formato("Garra_0.6.0_x64-setup.exe"),
        )
        self.escrever(
            "windows-msi.json",
            self._relatorio_windows_formato("Garra_0.6.0_x64_en-US.msi"),
        )

        evidencias = self.coletar()
        self.assertEqual(len(evidencias), 10)
        alvo = [
            e
            for e in evidencias
            if (e["tipo"], e.get("plataforma")) == ("instalacao-limpa", "windows")
        ]
        self.assertEqual(len(alvo), 1)
        self.assertEqual(
            alvo[0]["artefatos_sha256"],
            sorted(
                [
                    self.hashes["Garra_0.6.0_x64-setup.exe"],
                    self.hashes["Garra_0.6.0_x64_en-US.msi"],
                ]
            ),
        )
        self.assertEqual(
            sorted(alvo[0]["fontes"]), ["windows-msi.json", "windows-nsis.json"]
        )

    def test_pacote_citado_por_duas_fontes_reprova(self):
        # Somar fontes nao pode esconder o mesmo pacote reivindicado por dois
        # jobs: duas fontes descrevendo o mesmo artefato e ambiguidade (qual
        # execucao prova o formato?), e a regra antiga segue valendo.
        self.escrever_completo()
        self.rel.joinpath("windows.json").unlink()
        self.escrever(
            "windows-a.json",
            self._relatorio_windows_formato("Garra_0.6.0_x64-setup.exe"),
        )
        self.escrever(
            "windows-b.json",
            self._relatorio_windows_formato("Garra_0.6.0_x64-setup.exe"),
        )
        with self.assertRaises(setup_evidence.ErroEvidencia) as ctx:
            self.coletar()
        self.assertIn("ambigu", str(ctx.exception).lower())

    def _escrever_windows_em_duas_fontes(self, nsis, msi):
        self.escrever_completo()
        self.rel.joinpath("windows.json").unlink()
        atualizacao = self.relatorio_plataforma("windows")
        atualizacao["execucoes"] = atualizacao["execucoes"][1:]
        self.escrever("windows-atualizacao.json", atualizacao)
        self.escrever("windows-a-nsis.json", nsis)
        self.escrever("windows-b-msi.json", msi)

    def test_fonte_somada_sem_detalhe_nao_quebra(self):
        # `detalhe` e opcional no relatorio; a soma nao pode exigi-lo.
        nsis = self._relatorio_windows_formato("Garra_0.6.0_x64-setup.exe")
        msi = self._relatorio_windows_formato("Garra_0.6.0_x64_en-US.msi")
        del msi["execucoes"][0]["detalhe"]
        self._escrever_windows_em_duas_fontes(nsis, msi)
        alvo = next(
            e
            for e in self.coletar()
            if (e["tipo"], e.get("plataforma")) == ("instalacao-limpa", "windows")
        )
        self.assertEqual(len(alvo["artefatos_sha256"]), 2)
        self.assertEqual(alvo["detalhe"], nsis["execucoes"][0]["detalhe"])

    def test_duplicata_dentro_da_segunda_fonte_reprova(self):
        # A regra "mesmo arquivo nao repete o alvo" vale para toda fonte ja
        # somada, nao so para a primeira.
        nsis = self._relatorio_windows_formato("Garra_0.6.0_x64-setup.exe")
        msi = self._relatorio_windows_formato("Garra_0.6.0_x64_en-US.msi")
        msi["execucoes"].append(dict(msi["execucoes"][0]))
        self._escrever_windows_em_duas_fontes(nsis, msi)
        with self.assertRaises(setup_evidence.ErroEvidencia) as ctx:
            self.coletar()
        self.assertIn("duplicada", str(ctx.exception))

    def test_natureza_divergente_entre_fontes_reprova(self):
        # A entrada somada tem UM campo `execucao`: juntar `real` com
        # `simulado` apresentaria o pacote simulado como execucao real.
        nsis = self._relatorio_windows_formato("Garra_0.6.0_x64-setup.exe")
        msi = self._relatorio_windows_formato("Garra_0.6.0_x64_en-US.msi")
        nsis["execucoes"][0]["execucao"] = "real"
        for natureza in ("simulado", None):
            with self.subTest(natureza=natureza):
                msi["execucoes"][0].pop("execucao", None)
                if natureza:
                    msi["execucoes"][0]["execucao"] = natureza
                self._escrever_windows_em_duas_fontes(nsis, msi)
                with self.assertRaises(setup_evidence.ErroEvidencia) as ctx:
                    self.coletar()
                self.assertIn("natureza", str(ctx.exception))

    def test_evidencia_geral_simulada_nao_soma_com_real_reprova(self):
        # Cobertura disjunta de evidencia geral só soma com a MESMA natureza de
        # execucao: somar `canais` real com `canais` simulado cobriria com mock
        # um canal que o portao so aceita com comunicacao real. A recusa agora
        # nomeia a natureza divergente; a fonte repetida/sobreposta continua
        # reprovando como "duplicada".
        self.escrever_completo()
        self.escrever(
            "zz-canais-simulado.json",
            {
                "commit": SHA,
                "proveniencia_execucao": dict(PROVENIENCIA_ACTIONS, commit=SHA),
                "execucoes": [
                    {
                        "tipo": "canais",
                        "status": "success",
                        "execucao": "simulado",
                        "cobertura": ["canal-nunca-testado"],
                        "detalhe": "mock",
                    }
                ],
            },
        )
        with self.assertRaises(setup_evidence.ErroEvidencia) as ctx:
            self.coletar()
        self.assertIn("natureza", str(ctx.exception))

    def test_evidencia_duplicada_reprova(self):
        self.escrever_completo()
        relatorio = self.relatorio_plataforma("linux")
        relatorio["execucoes"].append(
            {"tipo": "instalacao-limpa", "status": "success", "artefatos": []}
        )
        self.escrever("linux.json", relatorio)
        with self.assertRaises(setup_evidence.ErroEvidencia) as ctx:
            self.coletar()
        self.assertIn("duplicada", str(ctx.exception))

    def test_tipo_fora_da_matriz_reprova(self):
        self.escrever_completo()
        relatorio = self.relatorio_plataforma("linux")
        relatorio["execucoes"].append(
            {
                "tipo": "inventado",
                "status": "success",
                "artefatos": POR_PLATAFORMA["linux"],
            }
        )
        self.escrever("linux.json", relatorio)
        with self.assertRaises(setup_evidence.ErroEvidencia) as ctx:
            self.coletar()
        self.assertIn("nao pertence a matriz", str(ctx.exception))

    def test_tipo_por_plataforma_em_relatorio_geral_reprova(self):
        self.escrever_completo()
        relatorio = self.relatorio_geral()
        relatorio["execucoes"].append(
            {"tipo": "instalacao-limpa", "status": "success", "artefatos": []}
        )
        self.escrever("geral.json", relatorio)
        with self.assertRaises(setup_evidence.ErroEvidencia) as ctx:
            self.coletar()
        self.assertIn("nao pertence a matriz", str(ctx.exception))

    def _linux_citando(self, nome):
        relatorio = self.relatorio_plataforma("linux")
        for execucao in relatorio["execucoes"]:
            execucao["artefatos"] = [nome]
        self.escrever("linux.json", relatorio)

    def test_artefato_com_caminho_relativo_para_fora_reprova(self):
        self.escrever_completo()
        (self.root / "fora.deb").write_bytes(b"fora do staging")
        self._linux_citando("../fora.deb")
        with self.assertRaises(setup_evidence.ErroEvidencia) as ctx:
            self.coletar()
        self.assertIn("nome simples", str(ctx.exception))

    def test_artefato_com_caminho_absoluto_reprova(self):
        self.escrever_completo()
        fora = self.root / "fora.deb"
        fora.write_bytes(b"fora do staging")
        self._linux_citando(str(fora))
        with self.assertRaises(setup_evidence.ErroEvidencia) as ctx:
            self.coletar()
        self.assertIn("nome simples", str(ctx.exception))

    def test_artefato_em_subdiretorio_do_staging_reprova(self):
        self.escrever_completo()
        (self.art / "sub").mkdir()
        (self.art / "sub" / "pkg.deb").write_bytes(b"aninhado")
        self._linux_citando("sub/pkg.deb")
        with self.assertRaises(setup_evidence.ErroEvidencia) as ctx:
            self.coletar()
        self.assertIn("nome simples", str(ctx.exception))

    def test_artefato_symlink_reprova(self):
        self.escrever_completo()
        fora = self.root / "fora.deb"
        fora.write_bytes(b"fora do staging")
        try:
            (self.art / "link.deb").symlink_to(fora)
        except OSError:
            self.skipTest("plataforma sem symlink")
        self._linux_citando("link.deb")
        with self.assertRaises(setup_evidence.ErroEvidencia) as ctx:
            self.coletar()
        self.assertIn("nao esta no staging", str(ctx.exception))

    def test_status_de_tipo_errado_reprova_sem_traceback(self):
        self.escrever_completo()
        relatorio = self.relatorio_plataforma("linux")
        relatorio["execucoes"][0]["status"] = []
        self.escrever("linux.json", relatorio)
        with self.assertRaises(setup_evidence.ErroEvidencia) as ctx:
            self.coletar()
        self.assertIn("nao prova execucao", str(ctx.exception))

    def test_relatorio_nao_utf8_reprova_sem_traceback(self):
        self.escrever_completo()
        (self.rel / "binario.json").write_bytes(b'{"commit": "\xff\xfe"}')
        with self.assertRaises(setup_evidence.ErroEvidencia) as ctx:
            self.coletar()
        self.assertIn("binario.json", str(ctx.exception))

    def test_matriz_nao_utf8_reprova_sem_traceback(self):
        self.escrever_completo()
        matriz = self.root / "matriz.json"
        matriz.write_bytes(b'{"evidencias": "\xff\xfe"}')
        with self.assertRaises(setup_evidence.ErroEvidencia) as ctx:
            setup_evidence.coletar(
                self.rel, commit=SHA, artefatos=self.art, matriz=str(matriz)
            )
        self.assertIn("matriz.json", str(ctx.exception))

    def test_diretorio_de_relatorios_vazio_reprova(self):
        with self.assertRaises(setup_evidence.ErroEvidencia):
            self.coletar()

    def test_relatorio_malformado_reprova(self):
        self.escrever_completo()
        (self.rel / "quebrado.json").write_text("{nao e json", encoding="utf-8")
        with self.assertRaises(setup_evidence.ErroEvidencia) as ctx:
            self.coletar()
        self.assertIn("quebrado.json", str(ctx.exception))

    # --- proveniencia de execucao ------------------------------------------
    # O relatorio diz `status: success`; sem proveniencia de execucao nada
    # amarra esse sucesso a um run/job/operador real — JSON escrito a mao
    # passaria como teste executado.
    def test_relatorio_sem_proveniencia_reprova(self):
        self.escrever_completo()
        relatorio = self.relatorio_plataforma("linux")
        del relatorio["proveniencia_execucao"]
        self.escrever("linux.json", relatorio)
        with self.assertRaises(setup_evidence.ErroEvidencia) as ctx:
            self.coletar()
        self.assertIn("proveniencia", str(ctx.exception))

    def test_proveniencia_de_outro_commit_reprova(self):
        self.escrever_completo()
        relatorio = self.relatorio_plataforma("linux")
        relatorio["proveniencia_execucao"]["commit"] = SHA_ANTERIOR
        self.escrever("linux.json", relatorio)
        with self.assertRaises(setup_evidence.ErroEvidencia) as ctx:
            self.coletar()
        self.assertIn("outro commit", str(ctx.exception))

    def test_proveniencia_actions_com_run_id_invalido_reprova(self):
        self.escrever_completo()
        relatorio = self.relatorio_plataforma("windows")
        relatorio["proveniencia_execucao"]["run_id"] = "abc"
        self.escrever("windows.json", relatorio)
        with self.assertRaises(setup_evidence.ErroEvidencia) as ctx:
            self.coletar()
        self.assertIn("run_id", str(ctx.exception))

    def test_proveniencia_actions_sem_runner_reprova(self):
        self.escrever_completo()
        relatorio = self.relatorio_plataforma("windows")
        del relatorio["proveniencia_execucao"]["runner"]
        self.escrever("windows.json", relatorio)
        with self.assertRaises(setup_evidence.ErroEvidencia) as ctx:
            self.coletar()
        self.assertIn("runner", str(ctx.exception))

    def test_proveniencia_manual_sem_operador_reprova(self):
        self.escrever_completo()
        relatorio = self.relatorio_geral()
        relatorio["proveniencia_execucao"]["operador"] = ""
        self.escrever("geral.json", relatorio)
        with self.assertRaises(setup_evidence.ErroEvidencia) as ctx:
            self.coletar()
        self.assertIn("operador", str(ctx.exception))

    def test_proveniencia_preservada_na_evidencia_gerada(self):
        self.escrever_completo()
        entradas = self.coletar()
        por_id = {e["id"]: e for e in entradas}
        prov = por_id["instalacao-limpa-windows"]["proveniencia_execucao"]
        self.assertEqual(prov["origem"], "actions")
        self.assertEqual(prov["run_id"], "12345678901")
        self.assertEqual(prov["commit"], SHA)
        prov_geral = por_id["idiomas"]["proveniencia_execucao"]
        self.assertEqual(prov_geral["origem"], "manual")
        self.assertEqual(prov_geral["operador"], "michel")


class TestCli(Base):
    def _rodar(self, *args):
        return subprocess.run(
            [sys.executable, str(MODULE_PATH), *args],
            capture_output=True, text=True, timeout=120,
        )

    def test_escreve_arquivo_e_sai_zero(self):
        self.escrever_completo()
        saida = self.root / "evidencias-0.6.0.json"
        proc = self._rodar(
            "--relatorios", str(self.rel),
            "--commit", SHA,
            "--artefatos", str(self.art),
            "--matriz", str(MATRIZ_PATH),
            "--saida", str(saida),
        )
        self.assertEqual(proc.returncode, 0, proc.stderr)
        dados = json.loads(saida.read_text(encoding="utf-8"))
        self.assertIsInstance(dados, list)
        self.assertEqual(len(dados), 10)
        for ev in dados:
            self.assertEqual(ev["commit"], SHA)

    def test_entrada_invalida_sai_um_e_nao_escreve(self):
        self.escrever_completo(status="skipped")
        saida = self.root / "evidencias-0.6.0.json"
        proc = self._rodar(
            "--relatorios", str(self.rel),
            "--commit", SHA,
            "--artefatos", str(self.art),
            "--matriz", str(MATRIZ_PATH),
            "--saida", str(saida),
        )
        self.assertEqual(proc.returncode, 1)
        self.assertFalse(saida.exists())
        self.assertIn("skipped", proc.stderr)

    def test_diretorio_ausente_sai_dois(self):
        proc = self._rodar(
            "--relatorios", str(self.root / "nao-existe"),
            "--commit", SHA,
            "--artefatos", str(self.art),
            "--matriz", str(MATRIZ_PATH),
            "--saida", str(self.root / "x.json"),
        )
        self.assertEqual(proc.returncode, 2)
        self.assertFalse((self.root / "x.json").exists())

    def test_commit_invalido_sai_dois(self):
        self.escrever_completo()
        proc = self._rodar(
            "--relatorios", str(self.rel),
            "--commit", "abc",
            "--artefatos", str(self.art),
            "--matriz", str(MATRIZ_PATH),
            "--saida", str(self.root / "x.json"),
        )
        self.assertEqual(proc.returncode, 2)


if __name__ == "__main__":
    unittest.main()
