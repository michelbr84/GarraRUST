"""Testes do portao de release do Garra Setup (`scripts/release/setup_gate.py`).

O portao existe para que a v0.6.0 (Setup completo) nao seja publicada sem
manifesto, artefatos prometidos, assinaturas, hashes e evidencias amarradas ao
SHA inteiro do candidato. Cada teste abaixo corresponde a um caminho que, na
release real, produziria uma promessa quebrada no ar.
"""

from __future__ import annotations

import contextlib
import copy
import importlib.util
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path

MODULE_PATH = Path(__file__).resolve().parents[1] / "setup_gate.py"
_spec = importlib.util.spec_from_file_location("setup_gate", MODULE_PATH)
assert _spec and _spec.loader
setup_gate = importlib.util.module_from_spec(_spec)
sys.modules["setup_gate"] = setup_gate
_spec.loader.exec_module(setup_gate)

SHA = "a" * 40
SHA_ANTERIOR = "b" * 40

PROVENIENCIA_EXECUCAO = {
    "origem": "actions",
    "commit": SHA,
    "run_id": "12345678901",
    "run_attempt": "1",
    "job": "smoke-windows",
    "workflow_ref": "michelbr84/GarraRUST/.github/workflows/desktop.yml@refs/heads/main",
    "runner": {"nome": "GitHub Actions 1", "os": "Linux", "arch": "X64"},
}


def _artefato(plataforma, arquitetura, formato, nome, hash_="1" * 64):
    assinatura = {
        "windows": {"tipo": "authenticode", "verificada": True, "identidade": "BANANUKI"},
        "macos": {"tipo": "developer-id", "verificada": True, "identidade": "BANANUKI",
                  "notarizacao": "stapled"},
        "linux": {"tipo": "sha256", "verificada": True, "identidade": "SHA256SUMS"},
    }[plataforma]
    return {
        "plataforma": plataforma,
        "arquitetura": arquitetura,
        "formato": formato,
        "nome": nome,
        "sha256": hash_,
        "assinatura": assinatura,
        # Proveniencia: o digest atestado pelo workflow tem de ser o hash medido
        # do proprio pacote (S13/#2096). O gerador copia `verificada` do
        # `gh attestation verify`; o portao exige os dois juntos.
        "proveniencia": {
            "verificada": True,
            "sujeito_sha256": hash_,
            "workflow": ".github/workflows/release.yml",
        },
    }


def manifesto_valido():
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
                "canal": "stable",
                "proveniencia_execucao": dict(PROVENIENCIA_EXECUCAO),
            })
    for tipo, cobertura in (
        ("idiomas", ["en", "pt", "es", "fr"]),
        ("modalidades", ["local", "online", "cloud"]),
        ("canais", ["telegram", "whatsapp", "app"]),
        ("retomada", ["reinicio", "reboot", "cancelamento", "recuperacao"]),
    ):
        evidencia = {
            "id": f"{tipo}-geral",
            "tipo": tipo,
            "commit": SHA,
            "status": "success",
            "artefatos_sha256": [hashes["Garra_0.6.0_x64-setup.exe"]],
            "cobertura": cobertura,
            "canal": "stable",
            "proveniencia_execucao": dict(PROVENIENCIA_EXECUCAO),
        }
        # `canais` e `modalidades` exigem declarar a natureza da execucao
        # (plano 0368 §9; Cloud: "link ou mock nao fecha #2090").
        if tipo in ("canais", "modalidades"):
            evidencia["execucao"] = "real"
        evidencias.append(evidencia)

    return {
        "contrato": "garra-setup/v0.6.0",
        "versao": "0.6.0",
        "commit": SHA,
        "artefatos": artefatos,
        "atualizador": {
            "nome": "latest.json",
            "entradas": ["windows-x86_64", "linux-x86_64", "darwin-aarch64", "darwin-x86_64"],
        },
        "promessas": {
            "idiomas": ["en", "pt", "es", "fr"],
            "modalidades": ["local", "online", "cloud"],
            "canais": ["telegram", "whatsapp", "app"],
            "retomada": ["reinicio", "reboot", "cancelamento", "recuperacao"],
        },
        "evidencias": evidencias,
    }


def hashes_reais(manifesto):
    return {a["nome"]: a["sha256"] for a in manifesto["artefatos"]}


def avaliar(manifesto, **kw):
    kw.setdefault("canal", "stable")
    kw.setdefault("artefatos_reais", hashes_reais(manifesto))
    return setup_gate.avaliar(manifesto, **kw)


def codigos(relatorio):
    return {f.codigo for f in relatorio.falhas}


class PortaoSetupTest(unittest.TestCase):
    def test_manifesto_completo_e_verde(self):
        rel = avaliar(manifesto_valido())
        self.assertTrue(rel.ok, [f.codigo for f in rel.falhas])
        self.assertEqual(rel.falhas, [])

    def test_manifesto_ausente_bloqueia_060(self):
        rel = setup_gate.portao("0.6.0", None, canal="stable", artefatos_reais={})
        self.assertFalse(rel.ok)
        self.assertIn("MANIFESTO_AUSENTE", codigos(rel))

    def test_serie_05x_sem_manifesto_nao_bloqueia(self):
        rel = setup_gate.portao("0.5.5", None, canal="stable", artefatos_reais={})
        self.assertTrue(rel.ok, [f.codigo for f in rel.falhas])

    def test_arquivo_ausente_no_diretorio_bloqueia(self):
        m = manifesto_valido()
        reais = hashes_reais(m)
        del reais["garra-0.6.0-1.x86_64.rpm"]
        rel = avaliar(m, artefatos_reais=reais)
        self.assertFalse(rel.ok)
        self.assertIn("ARTEFATO_AUSENTE", codigos(rel))

    def test_hash_divergente_bloqueia(self):
        m = manifesto_valido()
        reais = hashes_reais(m)
        reais["garra_0.6.0_amd64.deb"] = "9" * 64
        rel = avaliar(m, artefatos_reais=reais)
        self.assertIn("HASH_DIVERGENTE", codigos(rel))

    def test_assinatura_nao_verificada_bloqueia(self):
        m = manifesto_valido()
        m["artefatos"][0]["assinatura"]["verificada"] = False
        rel = avaliar(m)
        self.assertIn("ASSINATURA_NAO_VERIFICADA", codigos(rel))

    def test_proveniencia_ausente_bloqueia_nomeando_o_pacote(self):
        m = manifesto_valido()
        del m["artefatos"][0]["proveniencia"]
        rel = avaliar(m)
        self.assertIn("PROVENIENCIA_AUSENTE", codigos(rel))
        self.assertIn("Garra_0.6.0_x64-setup.exe", rel.render())

    def test_proveniencia_de_outro_digest_bloqueia(self):
        # Atestacao de OUTRO arquivo (digest diferente do sha256 medido): o
        # pacote nao pode se apresentar como proveniente deste build.
        m = manifesto_valido()
        m["artefatos"][2]["proveniencia"]["sujeito_sha256"] = "0" * 64
        rel = avaliar(m)
        self.assertIn("PROVENIENCIA_NAO_VERIFICADA", codigos(rel))
        self.assertIn("Garra_0.6.0_amd64.AppImage", rel.render())

    def test_proveniencia_nao_verificada_bloqueia(self):
        m = manifesto_valido()
        m["artefatos"][5]["proveniencia"]["verificada"] = False
        rel = avaliar(m)
        self.assertIn("PROVENIENCIA_NAO_VERIFICADA", codigos(rel))

    def test_evidencia_sem_proveniencia_de_execucao_bloqueia(self):
        # A proveniencia do ARTEFATO prova o build; nao prova quem executou o
        # teste de aceite. Sem bloco de execucao a evidencia e so um JSON.
        m = manifesto_valido()
        del m["evidencias"][0]["proveniencia_execucao"]
        rel = avaliar(m)
        self.assertIn("EVIDENCIA_SEM_PROVENIENCIA", codigos(rel))

    def test_proveniencia_de_fonte_somada_invalida_bloqueia(self):
        # O gerador soma fontes de jobs distintos para o mesmo alvo (NSIS num
        # runner, MSI em outro); a lista carrega a proveniencia de cada fonte.
        # Validar so a primeira deixaria a execucao do segundo job sem prova.
        m = manifesto_valido()
        ev = m["evidencias"][0]
        ev["proveniencias_execucao"] = [
            dict(PROVENIENCIA_EXECUCAO),
            dict(PROVENIENCIA_EXECUCAO, job="smoke-windows-msi", run_id="abc"),
        ]
        rel = avaliar(m)
        self.assertIn("EVIDENCIA_PROVENIENCIA_INVALIDA", codigos(rel))

    def test_proveniencias_de_todas_as_fontes_validas_passam(self):
        m = manifesto_valido()
        ev = m["evidencias"][0]
        ev["proveniencias_execucao"] = [
            dict(PROVENIENCIA_EXECUCAO),
            dict(PROVENIENCIA_EXECUCAO, job="smoke-windows-msi", runner={"nome": "GitHub Actions 2", "os": "Windows", "arch": "X64"}),
        ]
        rel = avaliar(m)
        self.assertTrue(rel.ok, [f.codigo for f in rel.falhas])

    def test_evidencia_com_proveniencia_de_execucao_invalida_bloqueia(self):
        m = manifesto_valido()
        m["evidencias"][0]["proveniencia_execucao"]["run_id"] = "abc"
        rel = avaliar(m)
        self.assertIn("EVIDENCIA_PROVENIENCIA_INVALIDA", codigos(rel))

    def test_evidencia_com_proveniencia_manual_valida_passa(self):
        m = manifesto_valido()
        for ev in m["evidencias"]:
            ev["proveniencia_execucao"] = {
                "origem": "manual",
                "commit": SHA,
                "operador": "michel",
                "maquina": "vm-win11",
            }
        rel = avaliar(m)
        self.assertTrue(rel.ok, [f.codigo for f in rel.falhas])

    def test_assinatura_alternativa_aceita_com_sha_proveniencia_e_updater(self):
        # Decisao do dono (S13, 25/12/2026): sem certificado de SO, o pacote
        # pode ser aceito pela cadeia hash medido + proveniencia + .sig do
        # updater. A isencao e explicita no tipo; nao vale assinatura vazia.
        m = manifesto_valido()
        for a in m["artefatos"]:
            a["assinatura"] = {
                "verificada": True,
                "tipo": "sha256-proveniencia-updater",
                "aceite": "s13-2026-12-25",
            }
        latest = {
            "version": "0.6.0",
            "platforms": {
                alvo: {"signature": "sig", "url": f"https://example/{alvo}"}
                for alvo in m["atualizador"]["entradas"]
            },
        }
        rel = avaliar(m, latest_candidato=latest)
        self.assertTrue(rel.ok, [f.codigo for f in rel.falhas])

    def test_assinatura_alternativa_sem_updater_assinado_bloqueia(self):
        m = manifesto_valido()
        for a in m["artefatos"]:
            a["assinatura"] = {
                "verificada": True,
                "tipo": "sha256-proveniencia-updater",
                "aceite": "s13-2026-12-25",
            }
        rel = avaliar(m)
        self.assertFalse(rel.ok)
        self.assertIn("ASSINATURA_NAO_VERIFICADA", codigos(rel))

    def test_assinatura_alternativa_com_proveniencia_nao_verificada_bloqueia(self):
        m = manifesto_valido()
        for a in m["artefatos"]:
            a["assinatura"] = {
                "verificada": True,
                "tipo": "sha256-proveniencia-updater",
                "aceite": "s13-2026-12-25",
            }
            a["proveniencia"]["verificada"] = False
        latest = {
            "version": "0.6.0",
            "platforms": {
                alvo: {"signature": "sig", "url": f"https://example/{alvo}"}
                for alvo in m["atualizador"]["entradas"]
            },
        }
        rel = avaliar(m, latest_candidato=latest)
        self.assertIn("PROVENIENCIA_NAO_VERIFICADA", codigos(rel))
        self.assertIn("ASSINATURA_NAO_VERIFICADA", codigos(rel))

    def test_tipo_de_assinatura_desconhecido_nao_vira_isencao(self):
        m = manifesto_valido()
        m["artefatos"][0]["assinatura"] = {
            "verificada": True,
            "tipo": "assinatura-inventada",
        }
        rel = avaliar(m)
        self.assertIn("ASSINATURA_NAO_VERIFICADA", codigos(rel))

    def test_dmg_sem_notarizacao_bloqueia(self):
        m = manifesto_valido()
        for a in m["artefatos"]:
            if a["plataforma"] == "macos":
                a["assinatura"]["notarizacao"] = "none"
        rel = avaliar(m)
        self.assertIn("ASSINATURA_NAO_VERIFICADA", codigos(rel))

    def test_sha_curto_recusado(self):
        m = manifesto_valido()
        m["commit"] = m["commit"][:12]
        rel = avaliar(m)
        self.assertIn("COMMIT_INVALIDO", codigos(rel))

    def test_evidencia_de_outro_sha_bloqueia(self):
        m = manifesto_valido()
        m["evidencias"][0]["commit"] = SHA_ANTERIOR
        rel = avaliar(m)
        self.assertIn("EVIDENCIA_SHA_DIVERGENTE", codigos(rel))

    def test_evidencia_skipped_nao_aprova(self):
        m = manifesto_valido()
        m["evidencias"][1]["status"] = "skipped"
        rel = avaliar(m)
        self.assertIn("EVIDENCIA_NAO_EXECUTADA", codigos(rel))

    def test_evidencia_de_plataforma_sem_pacote_nao_prova(self):
        m = manifesto_valido()
        for ev in m["evidencias"]:
            if ev.get("plataforma"):
                ev["artefatos_sha256"] = []
        rel = avaliar(m)
        self.assertIn("EVIDENCIA_SEM_ARTEFATO", codigos(rel))

    def test_evidencia_de_plataforma_sem_pacote_nomeia_o_alvo(self):
        m = manifesto_valido()
        m["evidencias"][0]["artefatos_sha256"] = []
        rel = avaliar(m)
        self.assertIn("instalacao-limpa (windows)", rel.render())

    def test_evidencia_de_plataforma_com_pacote_de_outra_plataforma_nao_prova(self):
        """Instalar no Windows citando o AppImage do Linux prova outro alvo.

        O portao so exigia *algum* hash; a evidencia de `instalacao-limpa
        (windows)` que citasse apenas pacotes Linux passava, e a instalacao
        real no Windows ficava sem prova nenhuma.
        """
        m = manifesto_valido()
        hash_linux = next(
            a["sha256"] for a in m["artefatos"]
            if a["plataforma"] == "linux" and a["formato"] == "appimage"
        )
        ev = next(e for e in m["evidencias"] if e["id"] == "instalacao-limpa-windows")
        ev["artefatos_sha256"] = [hash_linux]
        rel = avaliar(m)
        self.assertIn("EVIDENCIA_PLATAFORMA_DIVERGENTE", codigos(rel))
        self.assertIn("instalacao-limpa (windows)", rel.render())

    def test_evidencia_de_plataforma_com_o_proprio_pacote_passa(self):
        # Linux tem uma arquitetura e tres formatos: a atualizacao e cobrada
        # por arquitetura, nao por formato (o `.rpm` grafico nao tem versao
        # publicada de onde atualizar).
        m = manifesto_valido()
        ev = next(e for e in m["evidencias"] if e["id"] == "atualizacao-linux")
        hash_linux = next(
            a["sha256"] for a in m["artefatos"] if a["plataforma"] == "linux"
        )
        ev["artefatos_sha256"] = [hash_linux]
        rel = avaliar(m)
        self.assertNotIn("EVIDENCIA_PLATAFORMA_DIVERGENTE", codigos(rel))
        self.assertTrue(rel.ok, rel.render())

    def test_evidencia_macos_so_de_uma_arquitetura_nao_prova_a_outra(self):
        """O DMG Apple Silicon instalado nao prova o DMG Intel, nem o inverso.

        A matriz promete os dois alvos; o portao comparava so a plataforma, e
        um relatorio `macos` citando um unico DMG aprovava ambos.
        """
        for testada, faltante in (("aarch64", "x86_64"), ("x86_64", "aarch64")):
            for tipo in ("instalacao-limpa", "atualizacao"):
                with self.subTest(testada=testada, tipo=tipo):
                    m = manifesto_valido()
                    ev = next(e for e in m["evidencias"] if e["id"] == f"{tipo}-macos")
                    ev["artefatos_sha256"] = [
                        a["sha256"] for a in m["artefatos"]
                        if a["plataforma"] == "macos" and a["arquitetura"] == testada
                    ]
                    rel = avaliar(m)
                    self.assertEqual(codigos(rel), {"EVIDENCIA_ARQUITETURA_AUSENTE"})
                    self.assertEqual(len(rel.falhas), 1)
                    self.assertIn(f"{tipo} (macos)", rel.render())
                    self.assertIn(f"macos/{faltante}", rel.render())

    def test_evidencia_nao_executada_nao_prova_arquitetura(self):
        m = manifesto_valido()
        ev = next(e for e in m["evidencias"] if e["id"] == "instalacao-limpa-macos")
        primeiro, segundo = ev["artefatos_sha256"]
        ev["artefatos_sha256"] = [primeiro]
        m["evidencias"].append(
            dict(ev, id="macos-pulada", artefatos_sha256=[segundo], status="skipped")
        )
        self.assertEqual(
            codigos(avaliar(m)),
            {"EVIDENCIA_NAO_EXECUTADA", "EVIDENCIA_ARQUITETURA_AUSENTE"},
        )

    def test_arquiteturas_provadas_em_evidencias_separadas_passam(self):
        """A uniao das evidencias cobre os alvos da plataforma.

        Robustez do portao: hoje o gerador so emite uma evidencia por tipo e
        plataforma, que cita todos os pacotes testados.
        """
        m = manifesto_valido()
        ev = next(e for e in m["evidencias"] if e["id"] == "instalacao-limpa-macos")
        primeiro, segundo = ev["artefatos_sha256"]
        ev["artefatos_sha256"] = [primeiro]
        m["evidencias"].append(
            dict(ev, id="instalacao-limpa-macos-2", artefatos_sha256=[segundo])
        )
        rel = avaliar(m)
        self.assertTrue(rel.ok, rel.render())

    def test_instalacao_limpa_cobra_cada_formato_prometido(self):
        """Instalar o `.deb` nao prova o `.rpm`: cada pacote e um instalador.

        A matriz promete os formatos um a um, mas bastava um pacote por
        arquitetura e um `.rpm`/`.msi` que ninguem instalou saia publicado.
        """
        for plataforma, formato in (
            ("windows", "exe-nsis"), ("windows", "msi"),
            ("linux", "appimage"), ("linux", "deb"), ("linux", "rpm"),
        ):
            with self.subTest(plataforma=plataforma, formato=formato):
                m = manifesto_valido()
                ev = next(
                    e for e in m["evidencias"] if e["id"] == f"instalacao-limpa-{plataforma}"
                )
                ev["artefatos_sha256"] = [
                    a["sha256"] for a in m["artefatos"]
                    if a["plataforma"] == plataforma and a["formato"] != formato
                ]
                rel = avaliar(m)
                detalhe = (
                    f"instalacao-limpa ({plataforma}): o pacote "
                    f"'{plataforma}/x86_64 {formato}' nao foi testado"
                )
                self.assertEqual(
                    [(f.codigo, f.detalhe) for f in rel.falhas],
                    [("EVIDENCIA_FORMATO_AUSENTE", detalhe)],
                )

    def test_formato_so_em_evidencia_nao_executada_nao_conta(self):
        m = manifesto_valido()
        ev = next(e for e in m["evidencias"] if e["id"] == "instalacao-limpa-windows")
        exe, msi = ev["artefatos_sha256"]
        ev["artefatos_sha256"] = [exe]
        m["evidencias"].append(
            dict(ev, id="windows-pulada", artefatos_sha256=[msi], status="skipped")
        )
        self.assertEqual(
            codigos(avaliar(m)),
            {"EVIDENCIA_NAO_EXECUTADA", "EVIDENCIA_FORMATO_AUSENTE"},
        )

    def test_tipo_cobrado_por_formato_existe_na_matriz(self):
        """Renomear o tipo na matriz desligaria a cobranca por formato em silencio."""
        matriz = json.loads(setup_gate.MATRIZ_PADRAO.read_text(encoding="utf-8"))
        self.assertTrue(setup_gate.EVIDENCIAS_POR_FORMATO)
        self.assertLessEqual(
            set(setup_gate.EVIDENCIAS_POR_FORMATO),
            set(matriz["evidencias"]["por_plataforma"]),
        )

    def test_formatos_provados_em_evidencias_separadas_passam(self):
        """Robustez do portao: hoje o gerador emite uma evidencia por alvo."""
        m = manifesto_valido()
        ev = next(e for e in m["evidencias"] if e["id"] == "instalacao-limpa-linux")
        primeiro, *resto = ev["artefatos_sha256"]
        ev["artefatos_sha256"] = [primeiro]
        m["evidencias"].append(
            dict(ev, id="instalacao-limpa-linux-2", artefatos_sha256=resto)
        )
        rel = avaliar(m)
        self.assertTrue(rel.ok, rel.render())

    def test_evidencia_de_plataforma_citando_pacote_proprio_e_alheio_passa(self):
        """Citar tambem o pacote de outra plataforma nao invalida a evidencia."""
        m = manifesto_valido()
        ev = next(e for e in m["evidencias"] if e["id"] == "atualizacao-linux")
        hash_windows = next(
            a["sha256"] for a in m["artefatos"] if a["plataforma"] == "windows"
        )
        ev["artefatos_sha256"] = list(ev["artefatos_sha256"]) + [hash_windows]
        rel = avaliar(m)
        self.assertNotIn("EVIDENCIA_PLATAFORMA_DIVERGENTE", codigos(rel))
        self.assertTrue(rel.ok, rel.render())

    def test_evidencia_apos_troca_de_artefato_nao_vale(self):
        m = manifesto_valido()
        m["artefatos"][2]["sha256"] = "8" * 64  # AppImage reconstruido
        reais = hashes_reais(m)
        rel = avaliar(m, artefatos_reais=reais)
        self.assertIn("EVIDENCIA_ANTIGA", codigos(rel))

    def test_rc_no_canal_estavel_bloqueia(self):
        m = manifesto_valido()
        m["versao"] = "0.6.0-rc1"
        rel = avaliar(m)
        self.assertIn("CANAL_INCOMPATIVEL", codigos(rel))

    def test_estavel_diverge_do_latest_json(self):
        m = manifesto_valido()
        rel = avaliar(m, latest_estavel="0.6.0-rc1")
        self.assertIn("CANAL_INCOMPATIVEL", codigos(rel))

    def test_rc_com_canal_estavel_contaminado_bloqueia(self):
        """Publicar RC nao pode deixar o latest.json estavel apontando para a RC.

        O gate so comparava o latest estavel quando `canal == "stable"`; num
        corte RC o valor do canal estavel era ignorado, entao um latest.json
        ja contaminado com `0.6.0-rc1` passava e o updater dos usuarios estaveis
        apontava para uma pre-release.
        """
        m = manifesto_valido()
        m["versao"] = "0.6.0-rc1"
        rel = avaliar(m, canal="rc", latest_estavel="0.6.0-rc1")
        self.assertIn("CANAL_INCOMPATIVEL", codigos(rel))

    def test_rc_com_canal_estavel_intacto_nao_bloqueia(self):
        """A guarda nova nao pode reprovar um corte RC com o canal estavel intacto."""
        m = manifesto_valido()
        m["versao"] = "0.6.0-rc1"
        rel = avaliar(m, canal="rc", latest_estavel="0.5.4")
        self.assertEqual(rel.falhas, [])

    def test_contrato_renomeado_nao_escapa(self):
        m = manifesto_valido()
        m["contrato"] = "garra-setup/v0.6.0-custom"
        rel = avaliar(m)
        self.assertIn("CONTRATO_INVALIDO", codigos(rel))

    def test_updater_sem_entrada_da_plataforma_bloqueia(self):
        m = manifesto_valido()
        m["atualizador"]["entradas"] = ["windows-x86_64"]
        rel = avaliar(m)
        self.assertIn("UPDATER_INCOMPLETO", codigos(rel))

    # --- metadados REAIS do updater (#2096) ------------------------------
    # `atualizador.entradas` e a declaracao do manifesto; quem serve o pacote
    # e o `latest.json` de verdade. Entrada sem `signature` ou sem `url` faz o
    # updater baixar algo que ele nao consegue verificar, e o portao aceitava
    # porque so olhava os nomes das chaves.

    @staticmethod
    def _plataformas(entradas):
        return {a: {"signature": "x", "url": f"https://example/{a}"} for a in entradas}

    @staticmethod
    def _latest(plataformas, versao="0.6.0"):
        return {"version": versao, "platforms": plataformas}

    def test_latest_json_real_com_metadados_completos_passa(self):
        m = manifesto_valido()
        rel = avaliar(
            m,
            latest_candidato=self._latest(
                self._plataformas(m["atualizador"]["entradas"])
            ),
        )
        self.assertTrue(rel.ok, [f.codigo for f in rel.falhas])

    def test_latest_json_real_sem_assinatura_bloqueia(self):
        m = manifesto_valido()
        plataformas = self._plataformas(m["atualizador"]["entradas"])
        del plataformas["darwin-x86_64"]["signature"]
        rel = avaliar(m, latest_candidato=self._latest(plataformas))
        self.assertIn("UPDATER_METADADOS_INVALIDOS", codigos(rel))

    def test_latest_json_real_com_url_vazia_bloqueia(self):
        m = manifesto_valido()
        plataformas = self._plataformas(m["atualizador"]["entradas"])
        plataformas["windows-x86_64"]["url"] = ""
        rel = avaliar(m, latest_candidato=self._latest(plataformas))
        self.assertIn("UPDATER_METADADOS_INVALIDOS", codigos(rel))

    def test_latest_json_real_sem_alvo_prometido_bloqueia(self):
        m = manifesto_valido()
        plataformas = self._plataformas(m["atualizador"]["entradas"])
        del plataformas["linux-x86_64"]
        rel = avaliar(m, latest_candidato=self._latest(plataformas))
        self.assertIn("UPDATER_METADADOS_INVALIDOS", codigos(rel))

    def test_rc_com_metadados_da_propria_rc_passa(self):
        """O latest.json do candidato aponta para a RC: isso nao e contaminacao.

        So o `latest.json` do canal ESTAVEL nao pode apontar para pre-release;
        confundir os dois bloquearia toda RC valida.
        """
        m = manifesto_valido()
        m["versao"] = "0.6.0-rc1"
        plataformas = self._plataformas(m["atualizador"]["entradas"])
        candidato = self._latest(plataformas, versao="0.6.0-rc1")
        rel = avaliar(
            m, canal="rc", latest_estavel="0.5.4", latest_candidato=candidato
        )
        self.assertEqual(rel.falhas, [])
        rel = avaliar(
            m, canal="rc", latest_estavel="0.6.0-rc1", latest_candidato=candidato
        )
        self.assertEqual(codigos(rel), {"CANAL_INCOMPATIVEL"})

    def test_metadados_de_outra_versao_bloqueiam(self):
        m = manifesto_valido()
        plataformas = self._plataformas(m["atualizador"]["entradas"])
        rel = avaliar(m, latest_candidato=self._latest(plataformas, versao="0.5.4"))
        self.assertEqual(codigos(rel), {"UPDATER_METADADOS_INVALIDOS"})

    def test_latest_json_com_alvo_fora_da_matriz_bloqueia(self):
        """Alvo EXTRA no `latest.json` tambem e promessa quebrada.

        O portao conferia so a direcao matriz -> manifesto/`latest.json`. Um
        alvo a mais no `latest.json` (ex.: `linux-aarch64`) nao tem pacote,
        assinatura nem evidencia, mas o updater passaria a oferecer update
        para essa plataforma — e o portao ficava verde.
        """
        m = manifesto_valido()
        plataformas = self._plataformas(m["atualizador"]["entradas"])
        plataformas["linux-aarch64"] = {
            "signature": "x",
            "url": "https://example/linux-aarch64",
        }
        rel = avaliar(m, latest_candidato=self._latest(plataformas))
        self.assertIn("UPDATER_ALVO_DESCONHECIDO", codigos(rel))
        detalhes = " ".join(
            f.detalhe for f in rel.falhas if f.codigo == "UPDATER_ALVO_DESCONHECIDO"
        )
        self.assertIn("linux-aarch64", detalhes)

    def test_cli_reprova_latest_do_candidato_ilegivel(self):
        with tempfile.TemporaryDirectory() as td:
            latest = Path(td) / "latest.json"
            for conteudo in (None, "{", "[]", "null"):
                if conteudo is not None:
                    latest.write_text(conteudo, encoding="utf-8")
                texto = io.StringIO()
                with contextlib.redirect_stdout(texto):
                    saida = setup_gate.main([
                        "--versao", "0.6.0", "--latest-candidato", str(latest),
                    ])
                self.assertEqual(saida, 1, conteudo)
                self.assertIn("LATEST_JSON_ILEGIVEL", texto.getvalue())

    def test_cli_le_os_metadados_do_latest_json(self):
        import hashlib as _hashlib

        m = manifesto_valido()
        with tempfile.TemporaryDirectory() as td:
            raiz = Path(td)
            art = raiz / "artefatos"
            art.mkdir()
            hashes = {}
            for a in m["artefatos"]:
                conteudo = ("bytes de " + a["nome"]).encode()
                (art / a["nome"]).write_bytes(conteudo)
                a["sha256"] = _hashlib.sha256(conteudo).hexdigest()
                a["proveniencia"]["sujeito_sha256"] = a["sha256"]
                hashes[a["nome"]] = a["sha256"]
            for ev in m["evidencias"]:
                ev["artefatos_sha256"] = sorted(
                    hashes[a["nome"]] for a in m["artefatos"]
                    if ev.get("plataforma") in (None, a["plataforma"])
                )
            manifesto = raiz / "setup-0.6.0.json"
            manifesto.write_text(json.dumps(m), encoding="utf-8")
            latest = raiz / "latest.json"
            latest.write_text(
                json.dumps({
                    "version": "0.6.0",
                    "platforms": self._plataformas(m["atualizador"]["entradas"]),
                }),
                encoding="utf-8",
            )
            texto = io.StringIO()
            with contextlib.redirect_stdout(texto):
                saida = setup_gate.main([
                    "--versao", "0.6.0", "--manifesto", str(manifesto),
                    "--artefatos", str(art), "--latest-candidato", str(latest),
                ])
            self.assertEqual(saida, 0, texto.getvalue())

            latest.write_text(
                json.dumps({"version": "0.6.0", "platforms": {}}), encoding="utf-8"
            )
            texto = io.StringIO()
            with contextlib.redirect_stdout(texto):
                saida = setup_gate.main([
                    "--versao", "0.6.0", "--manifesto", str(manifesto),
                    "--artefatos", str(art), "--latest-candidato", str(latest),
                ])
        self.assertEqual(saida, 1, texto.getvalue())
        self.assertIn("UPDATER_METADADOS_INVALIDOS", texto.getvalue())

    def test_promessa_de_idioma_sem_evidencia_bloqueia(self):
        m = manifesto_valido()
        m["promessas"]["idiomas"].append("de")
        rel = avaliar(m)
        self.assertIn("PROMESSA_NAO_COBERTA", codigos(rel))

    def test_promessa_de_retomada_sem_cobertura_bloqueia(self):
        # Os cenarios de retomada (cancelar, reiniciar, reboot) sao promessa da
        # v0.6.0 no plano §9; prometer um cenario sem evidencia dele nao pode
        # passar so porque o tipo "retomada" existe na lista de evidencias.
        m = manifesto_valido()
        next(e for e in m["evidencias"] if e["tipo"] == "retomada")["cobertura"] = [
            "cancelamento", "reinicio", "recuperacao",
        ]
        rel = avaliar(m)
        self.assertIn("PROMESSA_NAO_COBERTA", codigos(rel))
        self.assertIn("reboot", rel.render())

    def test_evidencia_de_retomada_sem_cobertura_nao_cobre_promessa(self):
        m = manifesto_valido()
        for ev in m["evidencias"]:
            if ev["tipo"] == "retomada":
                ev.pop("cobertura", None)
        m["promessas"]["retomada"] = ["cancelamento"]
        rel = avaliar(m)
        self.assertIn("PROMESSA_NAO_COBERTA", codigos(rel))

    def test_promessa_de_retomada_omitida_bloqueia(self):
        # Omitir a chave nao pode desligar a checagem de cobertura de retomada.
        m = manifesto_valido()
        m["promessas"].pop("retomada", None)
        rel = avaliar(m)
        self.assertIn("PROMESSA_AUSENTE", codigos(rel))

    def _evidencia_de(self, manifesto, tipo):
        return next(ev for ev in manifesto["evidencias"] if ev["tipo"] == tipo)

    def test_canais_cobertos_por_execucao_simulada_bloqueiam(self):
        # Plano 0368 §9: "comunicacao real pelos caminhos anunciados; fixtures
        # da UI nao substituem integracao externa". Uma execucao simulada nao
        # pode cobrir a promessa de canal.
        m = manifesto_valido()
        self._evidencia_de(m, "canais")["execucao"] = "simulado"
        rel = avaliar(m)
        self.assertIn("PROMESSA_SO_SIMULADA", codigos(rel))
        detalhes = " ".join(
            f.detalhe for f in rel.falhas if f.codigo == "PROMESSA_SO_SIMULADA"
        )
        self.assertIn("whatsapp", detalhes)

    def test_evidencia_de_canal_sem_execucao_declarada_bloqueia(self):
        # Ausencia de declaracao nao pode valer como execucao real: o portao
        # exige o campo e nao o presume.
        m = manifesto_valido()
        self._evidencia_de(m, "canais").pop("execucao", None)
        rel = avaliar(m)
        self.assertIn("EVIDENCIA_NATUREZA_AUSENTE", codigos(rel))
        self.assertIn("PROMESSA_SO_SIMULADA", codigos(rel))

    def test_canais_com_execucao_real_cobrem(self):
        m = manifesto_valido()
        self._evidencia_de(m, "canais")["execucao"] = "real"
        rel = avaliar(m)
        self.assertTrue(rel.ok, [f.codigo for f in rel.falhas])

    def test_mistura_real_e_simulada_cobre_so_o_real(self):
        # Uma evidencia real de telegram cobre telegram; whatsapp coberto so
        # por simulacao continua bloqueado.
        m = manifesto_valido()
        real = self._evidencia_de(m, "canais")
        real["execucao"] = "real"
        real["cobertura"] = ["telegram"]
        simulado = copy.deepcopy(real)
        simulado.update({"id": "canais-simulado", "execucao": "simulado",
                         "cobertura": ["telegram", "whatsapp"]})
        m["evidencias"].append(simulado)
        rel = avaliar(m)
        self.assertIn("PROMESSA_SO_SIMULADA", codigos(rel))
        detalhes = " ".join(
            f.detalhe for f in rel.falhas if f.codigo == "PROMESSA_SO_SIMULADA"
        )
        self.assertIn("whatsapp", detalhes)
        self.assertNotIn("telegram", detalhes)

    def test_execucao_declarada_com_valor_invalido_bloqueia(self):
        # "fixture"/"mock" nao sao vocabulario do contrato: valor inventado
        # nao pode virar cobertura por acidente.
        m = manifesto_valido()
        self._evidencia_de(m, "canais")["execucao"] = "fixture"
        rel = avaliar(m)
        self.assertIn("EVIDENCIA_NATUREZA_INVALIDA", codigos(rel))

    def test_modalidades_sem_natureza_de_execucao_declarada_bloqueia(self):
        # Modalidade local/online/cloud sem `execucao` nao pode ser presumida
        # real: a ausencia vira falha explicita, como em canais.
        m = manifesto_valido()
        self._evidencia_de(m, "modalidades").pop("execucao", None)
        rel = avaliar(m)
        self.assertIn("EVIDENCIA_NATUREZA_AUSENTE", codigos(rel))

    def test_cloud_coberto_so_por_execucao_simulada_bloqueia(self):
        # Plano 0368 §4: "link ou mock nao fecha #2090". Uma evidencia de
        # modalidades simulada cobre local/online, mas nao a promessa Cloud.
        m = manifesto_valido()
        self._evidencia_de(m, "modalidades")["execucao"] = "simulado"
        rel = avaliar(m)
        self.assertIn("PROMESSA_SO_SIMULADA", codigos(rel))
        detalhes = " ".join(
            f.detalhe for f in rel.falhas if f.codigo == "PROMESSA_SO_SIMULADA"
        )
        self.assertIn("cloud", detalhes)
        # local/online seguem cobertos pela mesma evidencia: so cloud bloqueia.
        self.assertNotIn("PROMESSA_NAO_COBERTA", codigos(rel))

    def test_cloud_ausente_da_cobertura_simulada_reprova_como_nao_coberto(self):
        # Simulado de local/online nao "contamina" cloud: o item nem foi
        # declarado coberto, entao a falha e de cobertura ausente.
        m = manifesto_valido()
        ev = self._evidencia_de(m, "modalidades")
        ev["execucao"] = "simulado"
        ev["cobertura"] = ["local", "online"]
        rel = avaliar(m)
        self.assertIn("PROMESSA_NAO_COBERTA", codigos(rel))
        detalhes = " ".join(
            f.detalhe for f in rel.falhas if f.codigo == "PROMESSA_NAO_COBERTA"
        )
        self.assertIn("cloud", detalhes)
        self.assertNotIn("PROMESSA_SO_SIMULADA", codigos(rel))

    def test_modalidades_com_execucao_real_cobrem(self):
        m = manifesto_valido()
        self._evidencia_de(m, "modalidades")["execucao"] = "real"
        rel = avaliar(m)
        self.assertTrue(rel.ok, [f.codigo for f in rel.falhas])

    def test_modalidades_com_execucao_invalida_bloqueia(self):
        m = manifesto_valido()
        self._evidencia_de(m, "modalidades")["execucao"] = "fixture"
        rel = avaliar(m)
        self.assertIn("EVIDENCIA_NATUREZA_INVALIDA", codigos(rel))

    def test_portao_le_manifesto_do_disco(self):
        m = manifesto_valido()
        with tempfile.TemporaryDirectory() as td:
            caminho = Path(td) / "setup-0.6.0.json"
            caminho.write_text(json.dumps(m), encoding="utf-8")
            rel = setup_gate.portao("0.6.0", caminho, canal="stable",
                                    artefatos_reais=hashes_reais(m),
                                    latest_estavel="0.6.0")
        self.assertTrue(rel.ok, [f.codigo for f in rel.falhas])

    def test_manifesto_invalido_nao_e_silencioso(self):
        with tempfile.TemporaryDirectory() as td:
            caminho = Path(td) / "setup-0.6.0.json"
            caminho.write_text("{nao-e-json", encoding="utf-8")
            rel = setup_gate.portao("0.6.0", caminho, canal="stable", artefatos_reais={})
        self.assertFalse(rel.ok)
        self.assertIn("MANIFESTO_INVALIDO", codigos(rel))

    def test_tag_com_prefixo_v_nao_escapa_do_portao(self):
        # O `release.yml` deriva VERSION da tag (`v0.6.0`). Um prefixo que o
        # parser nao entende nao pode virar "serie antiga, sem exigencia".
        for versao in ("v0.6.0", "V0.7.1", "v1.0.0-rc1"):
            rel = setup_gate.portao(versao, None, canal="stable", artefatos_reais={})
            self.assertIn("MANIFESTO_AUSENTE", codigos(rel), versao)

    def test_versao_ilegivel_bloqueia_em_vez_de_liberar(self):
        for versao in ("0.6.x", "", "latest", "seis", "0.6.0.1", "-1.0.0"):
            rel = setup_gate.portao(versao, None, canal="stable", artefatos_reais={})
            self.assertEqual(codigos(rel), {"VERSAO_INVALIDA"}, versao)

    def test_serie_05x_com_prefixo_v_segue_liberada(self):
        rel = setup_gate.portao("v0.5.9", None, canal="stable", artefatos_reais={})
        self.assertTrue(rel.ok, [f.codigo for f in rel.falhas])

    def test_manifesto_de_outra_versao_bloqueia(self):
        m = manifesto_valido()
        with tempfile.TemporaryDirectory() as td:
            caminho = Path(td) / "setup-0.6.0.json"
            caminho.write_text(json.dumps(m), encoding="utf-8")
            rel = setup_gate.portao("v0.6.1", caminho, canal="stable",
                                    artefatos_reais=hashes_reais(m))
            aceito = setup_gate.portao("v0.6.0", caminho, canal="stable",
                                       artefatos_reais=hashes_reais(m))
        self.assertIn("VERSAO_DIVERGENTE", codigos(rel))
        self.assertTrue(aceito.ok, [f.codigo for f in aceito.falhas])

    def test_latest_json_ilegivel_bloqueia_na_cli(self):
        m = manifesto_valido()
        with tempfile.TemporaryDirectory() as td:
            raiz = Path(td)
            manifesto = raiz / "setup-0.6.0.json"
            manifesto.write_text(json.dumps(m), encoding="utf-8")
            quebrado = raiz / "latest.json"
            quebrado.write_text("{nao-e-json", encoding="utf-8")
            for alvo in (quebrado, raiz / "nao-existe.json"):
                texto = io.StringIO()
                with contextlib.redirect_stdout(texto):
                    saida = setup_gate.main([
                        "--versao", "0.6.0", "--manifesto", str(manifesto),
                        "--latest-json", str(alvo),
                    ])
                self.assertEqual(saida, 1, alvo.name)
                self.assertIn("LATEST_JSON_ILEGIVEL", texto.getvalue(), alvo.name)

    def test_relatorio_nao_vaza_detalhe_de_segredo(self):
        m = manifesto_valido()
        m["artefatos"][0]["assinatura"]["identidade"] = "token=abc123"
        rel = avaliar(m)
        texto = rel.render()
        self.assertNotIn("abc123", texto)

    # --- matriz versionada do contrato (#2096) ---------------------------
    # O escopo prometido (plataformas, formatos, alvos do updater, evidencias)
    # mora num arquivo versionado do contrato, nao numa constante do codigo.
    # Sem a matriz, 0.6.0 nao passa: escopo implicito nao e escopo provado.

    def _portao_com_matriz(self, matriz_path, manifesto=None, versao="0.6.0"):
        m = manifesto or manifesto_valido()
        with tempfile.TemporaryDirectory() as td:
            caminho = Path(td) / "setup-0.6.0.json"
            caminho.write_text(json.dumps(m), encoding="utf-8")
            return setup_gate.portao(
                versao, caminho, canal="stable",
                artefatos_reais=hashes_reais(m),
                matriz_path=matriz_path,
            )

    def test_matriz_ausente_bloqueia_060(self):
        rel = self._portao_com_matriz(None)
        self.assertIn("MATRIZ_AUSENTE", codigos(rel))

    def test_matriz_ilegivel_ou_de_outro_contrato_bloqueia(self):
        with tempfile.TemporaryDirectory() as td:
            raiz = Path(td)
            quebrada = raiz / "quebrada.json"
            quebrada.write_text("{nao-e-json", encoding="utf-8")
            outro = raiz / "outro.json"
            outro.write_text(json.dumps({"contrato": "garra-setup/v0.5"}), encoding="utf-8")
            for alvo in (quebrada, outro):
                rel = self._portao_com_matriz(alvo)
                self.assertIn("MATRIZ_INVALIDA", codigos(rel), alvo.name)
            ausente = self._portao_com_matriz(raiz / "nao-existe.json")
            self.assertIn("MATRIZ_AUSENTE", codigos(ausente))

    def test_matriz_e_a_fonte_do_escopo(self):
        # Matriz sem rpm: o gate nao exige rpm (escopo vem do contrato
        # versionado, nao de constante escondida no codigo).
        m = manifesto_valido()
        m["artefatos"] = [a for a in m["artefatos"] if a["formato"] != "rpm"]
        vivos = {a["sha256"] for a in m["artefatos"]}
        for ev in m["evidencias"]:
            ev["artefatos_sha256"] = [h for h in ev["artefatos_sha256"] if h in vivos]
        matriz = {
            "contrato": "garra-setup/v0.6.0",
            "formatos": [
                {"plataforma": p, "arquitetura": a, "formatos": f}
                for (p, a), f in setup_gate.FORMATOS_OBRIGATORIOS.items()
                if "rpm" not in f
            ],
            "atualizador": {"entradas": list(setup_gate.UPDATER_ALVOS)},
            "evidencias": {
                "por_plataforma": list(setup_gate.EVIDENCIAS_POR_PLATAFORMA),
                "gerais": list(setup_gate.EVIDENCIAS_GERAIS),
            },
        }
        with tempfile.TemporaryDirectory() as td:
            caminho = Path(td) / "matriz.json"
            caminho.write_text(json.dumps(matriz), encoding="utf-8")
            rel = self._portao_com_matriz(caminho, manifesto=m)
        self.assertNotIn("ESCOPO_INCOMPLETO", codigos(rel))
        self.assertTrue(rel.ok, [f.codigo for f in rel.falhas])

    def test_matriz_versionada_do_repo_mantem_a_promessa_completa(self):
        # A matriz que vai junto no repositorio nao pode encolher a promessa:
        # todo formato documentado da v0.6.0 continua exigido.
        matriz, erro = setup_gate.carregar_matriz(setup_gate.MATRIZ_PADRAO)
        self.assertIsNone(erro, erro.render() if erro else None)
        self.assertEqual(matriz["contrato"], setup_gate.CONTRATO)
        exigidos = {
            (e["plataforma"], e["arquitetura"], f)
            for e in matriz["formatos"] for f in e["formatos"]
        }
        for (plataforma, arquitetura), formatos in setup_gate.FORMATOS_OBRIGATORIOS.items():
            for formato in formatos:
                self.assertIn((plataforma, arquitetura, formato), exigidos)
        self.assertTrue(set(setup_gate.UPDATER_ALVOS).issubset(set(matriz["atualizador"]["entradas"])))

    def test_chave_de_artefato_duplicada_bloqueia(self):
        # Duas entradas para a MESMA (plataforma, arquitetura, formato): o
        # indice guarda so a ultima e a encoberta sairia publicada sem
        # conferencia de hash/assinatura. Publicar dois .deb do mesmo alvo e
        # ambiguo para o usuario: o portao tem de nomear os dois.
        manifesto = manifesto_valido()
        duplicada = _artefato(
            "linux", "x86_64", "deb", "garraia-desktop-linux-x86_64.deb", "8" * 64
        )
        duplicada["assinatura"] = {"tipo": "sha256", "verificada": False}
        manifesto["artefatos"].append(duplicada)
        rel = avaliar(manifesto)
        self.assertIn("ARTEFATO_DUPLICADO", codigos(rel))
        detalhes = [f.detalhe for f in rel.falhas if f.codigo == "ARTEFATO_DUPLICADO"]
        self.assertEqual(len(detalhes), 1, detalhes)
        self.assertIn("linux/x86_64 deb", detalhes[0])
        self.assertIn("garra_0.6.0_amd64.deb", detalhes[0])
        self.assertIn("garraia-desktop-linux-x86_64.deb", detalhes[0])

    def test_chave_duplicada_com_assinatura_valida_tambem_bloqueia(self):
        # Assinatura verificada nos dois lados nao torna a duplicata legitima:
        # o usuario ainda receberia dois pacotes para o mesmo alvo.
        manifesto = manifesto_valido()
        manifesto["artefatos"].append(
            _artefato("linux", "x86_64", "deb", "garraia-desktop-linux-x86_64.deb", "9" * 64)
        )
        rel = avaliar(manifesto)
        self.assertIn("ARTEFATO_DUPLICADO", codigos(rel))


if __name__ == "__main__":
    unittest.main()
