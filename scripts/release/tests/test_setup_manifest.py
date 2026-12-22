"""Testes do gerador de manifesto do Setup (`scripts/release/setup_manifest.py`).

O gerador existe porque o portao (`setup_gate.py`) reprova 0.6.0 com
`MANIFESTO_AUSENTE` e nenhum script produzia o arquivo. Ele NAO inventa
evidencia: mede o sha256 dos arquivos reais, copia assinatura apenas do que foi
verificado por outro passo e recusa evidencia de outro commit ou de outro
conjunto de artefatos.
"""

from __future__ import annotations

import hashlib
import importlib.util
import json
import sys
import tempfile
import unittest
from pathlib import Path

RELEASE_DIR = Path(__file__).resolve().parents[1]
MODULE_PATH = RELEASE_DIR / "setup_manifest.py"
_spec = importlib.util.spec_from_file_location("setup_manifest", MODULE_PATH)
assert _spec and _spec.loader
setup_manifest = importlib.util.module_from_spec(_spec)
sys.modules["setup_manifest"] = setup_manifest
_spec.loader.exec_module(setup_manifest)

_gate_spec = importlib.util.spec_from_file_location("setup_gate", RELEASE_DIR / "setup_gate.py")
assert _gate_spec and _gate_spec.loader
setup_gate = importlib.util.module_from_spec(_gate_spec)
sys.modules["setup_gate"] = setup_gate
_gate_spec.loader.exec_module(setup_gate)

SHA = "a" * 40
SHA_ANTERIOR = "b" * 40
VERSAO = "0.6.0"

NOMES = [
    "Garra_0.6.0_x64-setup.exe",
    "Garra_0.6.0_x64_en-US.msi",
    "Garra_0.6.0_amd64.AppImage",
    "garra_0.6.0_amd64.deb",
    "garra-0.6.0-1.x86_64.rpm",
    "Garra_0.6.0_aarch64.dmg",
    "Garra_0.6.0_x64.dmg",
]


def _assinar(plataforma: str, nome: str) -> dict:
    if plataforma == "windows":
        return {"tipo": "authenticode", "verificada": True, "identidade": "BANANUKI"}
    if plataforma == "macos":
        return {"tipo": "developer-id", "verificada": True, "identidade": "BANANUKI",
                "notarizacao": "stapled"}
    return {"tipo": "sha256", "verificada": True, "identidade": "SHA256SUMS"}


class Base(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.root = Path(self._tmp.name)
        self.art = self.root / "release"
        self.art.mkdir()
        self.hashes = {}
        for nome in NOMES:
            conteudo = ("bytes de " + nome).encode()
            (self.art / nome).write_bytes(conteudo)
            self.hashes[nome] = hashlib.sha256(conteudo).hexdigest()

    def tearDown(self):
        self._tmp.cleanup()

    # --- helpers -----------------------------------------------------------
    def assinaturas(self, *, plataformas=("windows", "linux", "macos")):
        mapa = {}
        for nome in NOMES:
            plataforma = setup_manifest.classificar(nome)[0]
            if plataforma in plataformas:
                mapa[nome] = _assinar(plataforma, nome)
        return mapa

    def proveniencia(self, *, hashes=None):
        hashes = self.hashes if hashes is None else hashes
        return {
            nome: {
                "verificada": True,
                "sujeito_sha256": sha,
                "workflow": ".github/workflows/release.yml",
            }
            for nome, sha in hashes.items()
        }

    def evidencias(self, *, commit=SHA, hashes=None, status="success"):
        hashes = self.hashes if hashes is None else hashes
        out = []
        for plataforma in ("windows", "linux", "macos"):
            for tipo in ("instalacao-limpa", "atualizacao"):
                out.append({
                    "id": f"{tipo}-{plataforma}",
                    "tipo": tipo,
                    "plataforma": plataforma,
                    "commit": commit,
                    "status": status,
                    "artefatos_sha256": sorted(hashes.values()),
                })
        out.append({
            "id": "idiomas",
            "tipo": "idiomas",
            "commit": commit,
            "status": status,
            "cobertura": ["pt", "en", "es", "fr"],
        })
        out.append({
            "id": "modalidades",
            "tipo": "modalidades",
            "commit": commit,
            "status": status,
            "cobertura": ["local", "online", "cloud"],
            "execucao": "real",
        })
        out.append({
            "id": "canais",
            "tipo": "canais",
            "commit": commit,
            "status": status,
            "cobertura": ["telegram", "whatsapp", "app"],
            "execucao": "real",
        })
        out.append({
            "id": "retomada",
            "tipo": "retomada",
            "commit": commit,
            "status": status,
            "cobertura": ["reinicio", "reboot", "cancelamento", "recuperacao"],
        })
        for ev in out:
            ev["proveniencia_execucao"] = {
                "origem": "manual",
                "commit": commit,
                "operador": "michel",
                "maquina": "vm-win11",
            }
        return out

    def promessas(self):
        return {
            # Mesmos itens de `release-setup/promessas-v0.6.0.json`: o portao
            # compara a promessa do manifesto com a versionada e um recorte
            # (ex.: so `pt-BR`) nao prova o escopo prometido.
            "idiomas": ["pt", "en", "es", "fr"],
            "modalidades": ["local", "online", "cloud"],
            "canais": ["telegram", "whatsapp", "app"],
            "retomada": ["reinicio", "reboot", "cancelamento", "recuperacao"],
        }

    def latest(self):
        return {
            "version": VERSAO,
            "platforms": {alvo: {"signature": "x", "url": "https://example/x"}
                          for alvo in ("windows-x86_64", "linux-x86_64",
                                       "darwin-aarch64", "darwin-x86_64")},
        }

    def gerar(self, **kwargs):
        params = dict(
            versao=VERSAO,
            commit=SHA,
            diretorio=self.art,
            assinaturas=self.assinaturas(),
            proveniencia=self.proveniencia(),
            evidencias=self.evidencias(),
            promessas=self.promessas(),
            latest=self.latest(),
            canal="stable",
        )
        params.update(kwargs)
        return setup_manifest.construir(**params)


class TestClassificacao(Base):
    def test_nomes_reais_do_tauri_sao_classificados(self):
        esperado = {
            "Garra_0.6.0_x64-setup.exe": ("windows", "x86_64", "exe-nsis"),
            "Garra_0.6.0_x64_en-US.msi": ("windows", "x86_64", "msi"),
            "Garra_0.6.0_amd64.AppImage": ("linux", "x86_64", "appimage"),
            "garra_0.6.0_amd64.deb": ("linux", "x86_64", "deb"),
            "garra-0.6.0-1.x86_64.rpm": ("linux", "x86_64", "rpm"),
            "Garra_0.6.0_aarch64.dmg": ("macos", "aarch64", "dmg"),
            "Garra_0.6.0_x64.dmg": ("macos", "x86_64", "dmg"),
        }
        for nome, tripla in esperado.items():
            self.assertEqual(setup_manifest.classificar(nome), tripla, nome)

    def test_nome_desconhecido_nao_e_adivinhado(self):
        with self.assertRaises(setup_manifest.ErroManifesto):
            setup_manifest.classificar("pacote-desconhecido.zip")

    def test_nomes_publicados_pela_release_sao_classificados(self):
        # Estes sao os nomes ESTAVEIS que o release.yml copia para release/:
        # o staging dos scripts build-desktop-* renomeia o bundle Tauri para o
        # nome sem versao (URL /releases/latest/download/ permanente). O
        # manifesto e gerado sobre release/, entao o classificador precisa
        # reconhecer exatamente estes nomes — antes desta correcao todos
        # levantavam ErroManifesto e o corte 0.6.0 morria na geracao.
        esperado = {
            "garraia-desktop-windows-x86_64-setup.exe": ("windows", "x86_64", "exe-nsis"),
            "garraia-desktop-windows-x86_64.msi": ("windows", "x86_64", "msi"),
            "garraia-desktop-linux-x86_64.AppImage": ("linux", "x86_64", "appimage"),
            "garraia-desktop-linux-x86_64.deb": ("linux", "x86_64", "deb"),
            "garraia-desktop-linux-x86_64.rpm": ("linux", "x86_64", "rpm"),
        }
        for nome, tripla in esperado.items():
            self.assertEqual(setup_manifest.classificar(nome), tripla, nome)

    def test_pacote_da_cli_nao_vale_como_setup_grafico(self):
        # #2094/#2136: o .rpm/.deb/.AppImage da CLI nao e o Setup grafico.
        # Aceitar esses nomes deixaria o portao passar com a CLI no lugar do
        # produto que a matriz promete.
        for nome in (
            "garraia-linux-x86_64.deb",
            "garraia-linux-x86_64.rpm",
            "garraia-linux-x86_64.AppImage",
            "garraia-windows-x86_64.exe",
            "garraia-macos-x86_64",
        ):
            with self.assertRaises(setup_manifest.ErroManifesto, msg=nome) as ctx:
                setup_manifest.classificar(nome)
            self.assertIn("CLI", str(ctx.exception), nome)


class TestConstrucao(Base):
    def test_hashes_sao_medidos_dos_arquivos(self):
        m = self.gerar()
        por_nome = {a["nome"]: a for a in m["artefatos"]}
        for nome, esperado in self.hashes.items():
            self.assertEqual(por_nome[nome]["sha256"], esperado, nome)
        self.assertEqual(m["contrato"], setup_gate.CONTRATO)
        self.assertEqual(m["commit"], SHA)
        self.assertEqual(m["versao"], VERSAO)

    def test_manifesto_gerado_passa_no_portao(self):
        m = self.gerar()
        rel = setup_gate.avaliar(
            m, canal="stable", artefatos_reais=dict(self.hashes),
            latest_estavel=VERSAO,
        )
        self.assertTrue(rel.ok, rel.render())

    def test_arquivo_desconhecido_no_diretorio_reprova(self):
        (self.art / "sobra-desconhecida.bin").write_bytes(b"x")
        with self.assertRaises(setup_manifest.ErroManifesto) as ctx:
            self.gerar()
        self.assertIn("sobra-desconhecida.bin", str(ctx.exception))

    def test_artefato_faltando_nao_e_inventado(self):
        (self.art / "Garra_0.6.0_x64.dmg").unlink()
        mapa = self.assinaturas()
        mapa.pop("Garra_0.6.0_x64.dmg")
        restantes = {n: h for n, h in self.hashes.items() if n != "Garra_0.6.0_x64.dmg"}
        m = self.gerar(
            assinaturas=mapa,
            proveniencia=self.proveniencia(hashes=restantes),
            evidencias=self.evidencias(hashes=restantes),
        )
        nomes = {a["nome"] for a in m["artefatos"]}
        self.assertNotIn("Garra_0.6.0_x64.dmg", nomes)
        rel = setup_gate.avaliar(
            m, canal="stable", artefatos_reais=dict(self.hashes),
            latest_estavel=VERSAO,
        )
        self.assertFalse(rel.ok)
        self.assertIn("ESCOPO_INCOMPLETO", [f.codigo for f in rel.falhas])

    def test_assinatura_ausente_nao_vira_verificada(self):
        mapa = self.assinaturas()
        mapa.pop("Garra_0.6.0_x64.dmg")
        m = self.gerar(assinaturas=mapa)
        por_nome = {a["nome"]: a for a in m["artefatos"]}
        self.assertIn("assinatura", por_nome["Garra_0.6.0_x64.dmg"])
        self.assertIsNot(por_nome["Garra_0.6.0_x64.dmg"]["assinatura"].get("verificada"), True)
        rel = setup_gate.avaliar(
            m, canal="stable", artefatos_reais=dict(self.hashes),
            latest_estavel=VERSAO,
        )
        self.assertIn("ASSINATURA_NAO_VERIFICADA", [f.codigo for f in rel.falhas])

    def test_proveniencia_ausente_nao_vira_verificada(self):
        # Sem saida do `gh attestation verify` o pacote entra como NAO
        # verificado — o portao reprova. Ausencia de prova nunca e prova.
        m = self.gerar(proveniencia={})
        for a in m["artefatos"]:
            self.assertFalse(a["proveniencia"]["verificada"], a["nome"])
            self.assertTrue(a["proveniencia"]["motivo"], a["nome"])

    def test_proveniencia_com_digest_divergente_reprova(self):
        mapa = self.proveniencia()
        nome = "Garra_0.6.0_x64-setup.exe"
        mapa[nome]["sujeito_sha256"] = "0" * 64
        with self.assertRaises(setup_manifest.ErroManifesto) as ctx:
            self.gerar(proveniencia=mapa)
        self.assertIn("digest", str(ctx.exception).lower())

    def test_proveniencia_para_arquivo_inexistente_reprova(self):
        mapa = self.proveniencia()
        mapa["sumiu.exe"] = {"verificada": True, "sujeito_sha256": "0" * 64}
        with self.assertRaises(setup_manifest.ErroManifesto) as ctx:
            self.gerar(proveniencia=mapa)
        self.assertIn("sumiu.exe", str(ctx.exception))

    def test_proveniencia_preservada_no_manifesto(self):
        m = self.gerar()
        por_nome = {a["nome"]: a for a in m["artefatos"]}
        entrada = por_nome["garra_0.6.0_amd64.deb"]["proveniencia"]
        self.assertTrue(entrada["verificada"])
        self.assertEqual(entrada["sujeito_sha256"], self.hashes["garra_0.6.0_amd64.deb"])

    def test_assinatura_para_arquivo_inexistente_reprova(self):
        mapa = self.assinaturas()
        mapa["Garra_0.6.0_x64.dmg.bak"] = _assinar("macos", "x")
        with self.assertRaises(setup_manifest.ErroManifesto):
            self.gerar(assinaturas=mapa)

    def test_evidencia_de_outro_commit_reprova(self):
        with self.assertRaises(setup_manifest.ErroManifesto) as ctx:
            self.gerar(evidencias=self.evidencias(commit=SHA_ANTERIOR))
        self.assertIn("commit", str(ctx.exception))

    def test_evidencia_citando_hash_antigo_reprova(self):
        hashes_antigos = {n: "0" * 64 for n in self.hashes}
        with self.assertRaises(setup_manifest.ErroManifesto) as ctx:
            self.gerar(evidencias=self.evidencias(hashes=hashes_antigos))
        self.assertIn("artefato", str(ctx.exception))

    def test_evidencia_nao_executada_e_preservada_com_status(self):
        m = self.gerar(evidencias=self.evidencias(status="skipped"))
        por_id = {e["id"]: e for e in m["evidencias"]}
        self.assertEqual(por_id["idiomas"]["status"], "skipped")
        rel = setup_gate.avaliar(
            m, canal="stable", artefatos_reais=dict(self.hashes),
            latest_estavel=VERSAO,
        )
        self.assertIn("EVIDENCIA_NAO_EXECUTADA", [f.codigo for f in rel.falhas])

    def test_promessa_nao_declarada_reprova(self):
        with self.assertRaises(setup_manifest.ErroManifesto):
            self.gerar(promessas={})

    def test_promessa_de_retomada_omitida_reprova(self):
        # O tipo "retomada" e evidencia exigida pela matriz; sem a lista de
        # cenarios prometidos o portao nao tem como cobrar cobertura por cenario.
        promessas = self.promessas()
        promessas.pop("retomada")
        with self.assertRaises(setup_manifest.ErroManifesto) as ctx:
            self.gerar(promessas=promessas)
        self.assertIn("retomada", str(ctx.exception))

    def test_updater_vem_do_latest_json_e_nao_da_constante(self):
        latest = self.latest()
        latest["platforms"].pop("darwin-x86_64")
        m = self.gerar(latest=latest)
        self.assertEqual(
            sorted(m["atualizador"]["entradas"]),
            sorted(["windows-x86_64", "linux-x86_64", "darwin-aarch64"]),
        )
        rel = setup_gate.avaliar(
            m, canal="stable", artefatos_reais=dict(self.hashes),
            latest_estavel=VERSAO,
        )
        self.assertIn("UPDATER_INCOMPLETO", [f.codigo for f in rel.falhas])

    def test_latest_json_de_outra_versao_reprova(self):
        latest = self.latest()
        latest["version"] = "0.5.4"
        with self.assertRaises(setup_manifest.ErroManifesto):
            self.gerar(latest=latest)

    # --- metadados do updater (#2096) -----------------------------------
    # Criterio da #2096: "metadados do updater". Uma entrada de plataforma
    # sem `signature` deixa o updater baixar um pacote que ele nao consegue
    # verificar; sem `url` ele nao baixa nada. Registrar a chave como coberta
    # sem esses campos seria declarar escopo que o arquivo nao entrega.

    def test_entrada_do_updater_sem_assinatura_reprova(self):
        latest = self.latest()
        del latest["platforms"]["darwin-x86_64"]["signature"]
        with self.assertRaises(setup_manifest.ErroManifesto) as ctx:
            self.gerar(latest=latest)
        self.assertIn("darwin-x86_64", str(ctx.exception))

    def test_entrada_do_updater_com_url_vazia_reprova(self):
        latest = self.latest()
        latest["platforms"]["linux-x86_64"]["url"] = ""
        with self.assertRaises(setup_manifest.ErroManifesto) as ctx:
            self.gerar(latest=latest)
        self.assertIn("linux-x86_64", str(ctx.exception))

    def test_alvo_do_updater_que_nao_e_objeto_reprova(self):
        latest = self.latest()
        latest["platforms"]["windows-x86_64"] = "https://example/x"
        with self.assertRaises(setup_manifest.ErroManifesto) as ctx:
            self.gerar(latest=latest)
        self.assertIn("windows-x86_64", str(ctx.exception))

    def test_alvo_fora_da_matriz_reprova(self):
        """`latest.json` com alvo a mais nao sustenta o manifesto.

        O gerador copiava `sorted(plataformas)` direto para
        `atualizador.entradas`: um alvo que a matriz nao promete (ex.:
        `linux-aarch64`, sem pacote nem evidencia) entrava no manifesto e o
        portao aceitava, porque conferia so a direcao matriz -> manifesto.
        """
        latest = self.latest()
        latest["platforms"]["linux-aarch64"] = {
            "signature": "x",
            "url": "https://example/linux-aarch64",
        }
        with self.assertRaises(setup_manifest.ErroManifesto) as ctx:
            self.gerar(latest=latest)
        self.assertIn("linux-aarch64", str(ctx.exception))

    def test_matriz_ausente_reprova_em_vez_de_aceitar_alvo(self):
        """Sem matriz versionada nao ha escopo: recusar, nunca adivinhar."""
        with self.assertRaises(setup_manifest.ErroManifesto):
            self.gerar(matriz_path=self.root / "matriz-inexistente.json")

    def test_commit_invalido_reprova(self):
        for ruim in ("", "a" * 39, "A" * 40, "a" * 41):
            with self.assertRaises(setup_manifest.ErroManifesto):
                self.gerar(commit=ruim)

    def test_arquivo_escrito_e_relegivel_pelo_portao(self):
        saida = self.root / "setup-0.6.0.json"
        setup_manifest.escrever(saida, self.gerar())
        rel = setup_gate.portao(
            VERSAO, saida, canal="stable", artefatos_reais=dict(self.hashes),
            latest_estavel=VERSAO,
        )
        self.assertTrue(rel.ok, rel.render())
        dados = json.loads(saida.read_text(encoding="utf-8"))
        self.assertEqual(dados["versao"], VERSAO)

    def test_dois_nomes_para_a_mesma_chave_recusam(self):
        # Nome estavel do staging (garraia-desktop-*) e nome versionado do
        # bundler (_amd64.deb) no MESMO diretorio caem na mesma
        # (plataforma, arquitetura, formato). Medir os dois e escrever chave
        # repetida esconderia um pacote: o gerador recusa e nomeia ambos.
        (self.art / "garraia-desktop-linux-x86_64.deb").write_bytes(b"outro deb")
        with self.assertRaises(setup_manifest.ErroManifesto) as ctx:
            self.gerar()
        msg = str(ctx.exception)
        self.assertIn("linux/x86_64 deb", msg)
        self.assertIn("garraia-desktop-linux-x86_64.deb", msg)
        self.assertIn("garra_0.6.0_amd64.deb", msg)


if __name__ == "__main__":
    unittest.main()
