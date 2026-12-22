"""Promessa versionada versus promessa do manifesto (S13/#2096).

`release-setup/promessas-v0.6.0.json` e o contrato de escopo do Garra Setup: o
manifesto de release *repete* essas listas e o portao exige evidencia com
cobertura de cada item. Ate aqui nada comparava as duas: um manifesto que
declarasse `"idiomas": ["en"]` (ou omitisse `promessas` por inteiro) passava,
porque o portao so olhava a lista do proprio manifesto. Encurtar a promessa no
manifesto e a forma mais barata de publicar 0.6.0 sem entregar o prometido, e o
arquivo diz que isso exige decisao registrada do dono.

Cada teste abaixo e um caminho que produziria promessa reduzida no ar.
"""

from __future__ import annotations

import importlib.util
import json
import sys
import tempfile
import unittest
from pathlib import Path

MODULE_PATH = Path(__file__).resolve().parents[1] / "setup_gate.py"
_spec = importlib.util.spec_from_file_location("setup_gate_promessas", MODULE_PATH)
assert _spec and _spec.loader
setup_gate = importlib.util.module_from_spec(_spec)
sys.modules["setup_gate_promessas"] = setup_gate
_spec.loader.exec_module(setup_gate)

SHA = "a" * 40

PROVENIENCIA_EXECUCAO = {
    "origem": "manual",
    "commit": SHA,
    "operador": "michel",
    "maquina": "vm-win11",
}

CONTRATO_PROMESSAS = {
    "contrato": "garra-setup/v0.6.0",
    "descricao": "promessas de teste",
    "idiomas": ["pt", "en", "es", "fr"],
    "modalidades": ["local", "online", "cloud"],
    "canais": ["telegram", "whatsapp", "app"],
    "retomada": ["reinicio", "reboot", "cancelamento", "recuperacao"],
}


def _artefato(plataforma, arquitetura, formato, nome, hash_):
    assinatura = {
        "windows": {"tipo": "authenticode", "verificada": True},
        "macos": {"tipo": "developer-id", "verificada": True, "notarizacao": "stapled"},
        "linux": {"tipo": "sha256", "verificada": True},
    }[plataforma]
    return {
        "plataforma": plataforma,
        "arquitetura": arquitetura,
        "formato": formato,
        "nome": nome,
        "sha256": hash_,
        "assinatura": assinatura,
        "proveniencia": {"verificada": True, "sujeito_sha256": hash_},
    }


def manifesto_valido(promessas=None, cobertura_canais=None):
    artefatos = [
        _artefato("windows", "x86_64", "exe-nsis", "Garra_0.6.0_x64-setup.exe", "1" * 64),
        _artefato("windows", "x86_64", "msi", "Garra_0.6.0_x64_en-US.msi", "2" * 64),
        _artefato("linux", "x86_64", "appimage", "Garra_0.6.0_amd64.AppImage", "3" * 64),
        _artefato("linux", "x86_64", "deb", "garra_0.6.0_amd64.deb", "4" * 64),
        _artefato("linux", "x86_64", "rpm", "garra-0.6.0-1.x86_64.rpm", "5" * 64),
        _artefato("macos", "aarch64", "dmg", "Garra_0.6.0_aarch64.dmg", "6" * 64),
        _artefato("macos", "x86_64", "dmg", "Garra_0.6.0_x64.dmg", "7" * 64),
    ]
    hashes = {a["nome"]: a["sha256"] for a in artefatos}
    evidencias = []
    for plataforma in ("windows", "linux", "macos"):
        for tipo in ("instalacao-limpa", "atualizacao"):
            evidencias.append({
                "id": f"{tipo}-{plataforma}",
                "tipo": tipo,
                "plataforma": plataforma,
                "commit": SHA,
                "status": "success",
                "artefatos_sha256": sorted(
                    a["sha256"] for a in artefatos if a["plataforma"] == plataforma
                ),
                "proveniencia_execucao": dict(PROVENIENCIA_EXECUCAO),
            })
    for tipo, cobertura in (
        ("idiomas", list(CONTRATO_PROMESSAS["idiomas"])),
        ("modalidades", list(CONTRATO_PROMESSAS["modalidades"])),
        ("canais", list(cobertura_canais or CONTRATO_PROMESSAS["canais"])),
        ("retomada", list(CONTRATO_PROMESSAS["retomada"])),
    ):
        evidencias.append({
            "id": f"{tipo}-geral",
            "tipo": tipo,
            "commit": SHA,
            "status": "success",
            "artefatos_sha256": [hashes["Garra_0.6.0_x64-setup.exe"]],
            "cobertura": cobertura,
            # Natureza da execucao declarada (#2349/#2351): a promessa completa
            # so e positiva com execucao real.
            "execucao": "real",
            "proveniencia_execucao": dict(PROVENIENCIA_EXECUCAO),
        })
    manifesto = {
        "contrato": "garra-setup/v0.6.0",
        "versao": "0.6.0",
        "commit": SHA,
        "artefatos": artefatos,
        "atualizador": {
            "nome": "latest.json",
            "entradas": ["windows-x86_64", "linux-x86_64", "darwin-aarch64", "darwin-x86_64"],
        },
        "promessas": promessas if promessas is not None else {
            "idiomas": list(CONTRATO_PROMESSAS["idiomas"]),
            "modalidades": list(CONTRATO_PROMESSAS["modalidades"]),
            "canais": list(CONTRATO_PROMESSAS["canais"]),
            "retomada": list(CONTRATO_PROMESSAS["retomada"]),
        },
        "evidencias": evidencias,
    }
    return manifesto


class Base(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self._tmp.cleanup)
        self.dir = Path(self._tmp.name)

    def _escrever(self, nome, dados):
        caminho = self.dir / nome
        caminho.write_text(json.dumps(dados), encoding="utf-8")
        return caminho

    def _contrato(self):
        return self._escrever("promessas.json", CONTRATO_PROMESSAS)

    def _rodar(self, manifesto, contrato_path="auto"):
        caminho = self._escrever("manifesto.json", manifesto)
        contrato = self._contrato() if contrato_path == "auto" else contrato_path
        return setup_gate.portao(
            "0.6.0",
            caminho,
            canal="stable",
            artefatos_reais={a["nome"]: a["sha256"] for a in manifesto["artefatos"]},
            promessas_path=contrato,
        )

    @staticmethod
    def codigos(relatorio):
        return [f.codigo for f in relatorio.falhas]


class PromessaVersionadaTest(Base):
    def test_manifesto_que_encurta_promessa_versionada_reprova(self):
        manifesto = manifesto_valido(
            promessas={
                "idiomas": ["pt", "en"],  # es/fr sumiram do manifesto
                "modalidades": list(CONTRATO_PROMESSAS["modalidades"]),
                "canais": list(CONTRATO_PROMESSAS["canais"]),
                "retomada": list(CONTRATO_PROMESSAS["retomada"]),
            }
        )
        rel = self._rodar(manifesto)
        self.assertFalse(rel.ok)
        self.assertIn("PROMESSA_REDUZIDA", self.codigos(rel))
        texto = rel.render()
        self.assertIn("idiomas", texto)
        self.assertIn("es", texto)
        self.assertIn("fr", texto)

    def test_manifesto_sem_promessas_reprova(self):
        manifesto = manifesto_valido()
        del manifesto["promessas"]
        rel = self._rodar(manifesto)
        self.assertFalse(rel.ok)
        self.assertIn("PROMESSA_REDUZIDA", self.codigos(rel))

    def test_promessa_do_contrato_ilegivel_nao_libera(self):
        caminho = self.dir / "promessas.json"
        caminho.write_text("{nao-e-json", encoding="utf-8")
        rel = self._rodar(manifesto_valido(), contrato_path=caminho)
        self.assertFalse(rel.ok)
        self.assertIn("PROMESSAS_CONTRATO_INVALIDA", self.codigos(rel))

    def test_promessa_do_contrato_ausente_nao_libera(self):
        rel = self._rodar(manifesto_valido(), contrato_path=self.dir / "nao-existe.json")
        self.assertFalse(rel.ok)
        self.assertIn("PROMESSAS_CONTRATO_AUSENTE", self.codigos(rel))

    def test_promessa_de_outro_contrato_reprova(self):
        outro = dict(CONTRATO_PROMESSAS, contrato="garra-setup/v0.5.0")
        caminho = self._escrever("v050.json", outro)
        rel = self._rodar(manifesto_valido(), contrato_path=caminho)
        self.assertFalse(rel.ok)
        self.assertIn("PROMESSAS_CONTRATO_INVALIDA", self.codigos(rel))

    def test_promessa_do_contrato_sem_chave_obrigatoria_reprova(self):
        # `retomada` inclusive: e promessa cobrada por cenario desde a #2348.
        for chave in ("idiomas", "modalidades", "canais", "retomada"):
            with self.subTest(chave=chave):
                incompleto = dict(CONTRATO_PROMESSAS)
                del incompleto[chave]
                caminho = self._escrever(f"sem-{chave}.json", incompleto)
                rel = self._rodar(manifesto_valido(), contrato_path=caminho)
                self.assertFalse(rel.ok)
                self.assertIn("PROMESSAS_CONTRATO_INVALIDA", self.codigos(rel))
                self.assertIn(chave, rel.render())

    def test_promessa_do_contrato_com_tipo_errado_reprova(self):
        tipo_errado = dict(CONTRATO_PROMESSAS, idiomas="pt")
        caminho = self._escrever("tipo-errado.json", tipo_errado)
        rel = self._rodar(manifesto_valido(), contrato_path=caminho)
        self.assertFalse(rel.ok)
        self.assertIn("PROMESSAS_CONTRATO_INVALIDA", self.codigos(rel))

    def test_promessa_do_contrato_com_item_vazio_reprova(self):
        vazio = dict(CONTRATO_PROMESSAS, idiomas=["pt", ""])
        caminho = self._escrever("item-vazio.json", vazio)
        rel = self._rodar(manifesto_valido(), contrato_path=caminho)
        self.assertFalse(rel.ok)
        self.assertIn("PROMESSAS_CONTRATO_INVALIDA", self.codigos(rel))

    def test_promessa_do_contrato_vazia_reprova(self):
        vazio = dict(CONTRATO_PROMESSAS, idiomas=[])
        caminho = self._escrever("vazio.json", vazio)
        rel = self._rodar(manifesto_valido(), contrato_path=caminho)
        self.assertFalse(rel.ok)
        self.assertIn("PROMESSAS_CONTRATO_INVALIDA", self.codigos(rel))

    def test_manifesto_com_promessas_de_tipo_errado_reprova_sem_traceback(self):
        manifesto = manifesto_valido()
        manifesto["promessas"] = ["idiomas"]
        rel = self._rodar(manifesto)
        self.assertFalse(rel.ok)
        self.assertIn("PROMESSA_INVALIDA", self.codigos(rel))

    def test_manifesto_com_promessa_completa_passa(self):
        # Positivo: mesma promessa do contrato (e um superconjunto) nao pode ser
        # reprovada pela checagem nova — senao a regra vira "reprovacao total".
        rel = self._rodar(manifesto_valido())
        self.assertTrue(rel.ok, rel.render())

    def test_manifesto_com_item_a_mais_passa(self):
        extra = dict(manifesto_valido()["promessas"])
        extra["canais"] = sorted(set(extra["canais"]) | {"email"})
        rel = self._rodar(
            manifesto_valido(promessas=extra, cobertura_canais=extra["canais"])
        )
        self.assertTrue(rel.ok, rel.render())

    def test_promessa_do_repo_do_projeto_nao_esta_reduzida(self):
        # O arquivo versionado no repo tem de declarar o contrato deste portao e
        # listas nao vazias: e dele que a comparacao acima passa a depender.
        dados, erro = setup_gate.carregar_promessas_contrato(setup_gate.PROMESSAS_PADRAO)
        self.assertIsNone(erro, erro.render() if erro else "")
        assert dados is not None
        self.assertEqual(dados["contrato"], setup_gate.CONTRATO)
        for chave in ("idiomas", "modalidades", "canais", "retomada"):
            self.assertTrue(dados.get(chave), f"promessa '{chave}' vazia no contrato")


if __name__ == "__main__":
    unittest.main()
