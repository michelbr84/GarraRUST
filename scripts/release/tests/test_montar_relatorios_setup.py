"""Montagem do diretorio de relatorios do Setup a partir do contrato (#2096, S13).

O passo "montar os relatorios no ref `evidencias/setup`" era manual: baixar os
artifacts do `desktop.yml`, regravar `idiomas`/`retomada` (e agora
`modalidades`/`canais`) no SHA candidato e juntar tudo num diretorio. Um
coletor descartavel exigia 11 chaves fixas e aceitava o conjunto sem
`modalidades` e `canais` — o `setup_evidence.py` do `release.yml` exige as 4
gerais da matriz e reprovaria o corte depois, com a tag ja gasta.

Este teste amarra a lista exigida a duas fontes que o produto le:
`release-setup/matriz-v0.6.0.json` (gerais) e os `--saida` do
`.github/workflows/desktop.yml` (relatorios por plataforma).
"""

from __future__ import annotations

import importlib.util
import io
import json
import re
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[3]
RELEASE_DIR = REPO_ROOT / "scripts" / "release"
MATRIZ = REPO_ROOT / "release-setup" / "matriz-v0.6.0.json"
DESKTOP_WF = REPO_ROOT / ".github" / "workflows" / "desktop.yml"

SHA = "a" * 40
OUTRO = "b" * 40

GERAIS = ("idiomas", "modalidades", "canais", "retomada")
# A promessa versionada e' quem o portao le no corte; o montador local tem de
# cobrar a mesma cobertura, seno o conjunto so reprova no job release.
PROMESSAS = json.loads(
    (REPO_ROOT / "release-setup" / "promessas-v0.6.0.json").read_text(encoding="utf-8")
)


def _carregar(nome: str):
    caminho = RELEASE_DIR / f"{nome}.py"
    spec = importlib.util.spec_from_file_location(f"_rel_{nome}", caminho)
    modulo = importlib.util.module_from_spec(spec)
    assert spec.loader is not None
    sys.modules[spec.name] = modulo
    spec.loader.exec_module(modulo)
    return modulo


montar_mod = _carregar("montar_relatorios_setup")


def relatorio(
    chave: str,
    commit: str,
    status: str = "success",
    cobertura: list[str] | None = None,
    execucao: str | None = "real",
) -> dict:
    execucao_dados: dict = {
        "tipo": chave,
        "status": status,
        "cobertura": list(cobertura if cobertura is not None else PROMESSAS.get(chave, ["x"])),
    }
    # `canais` e `modalidades` declaram a natureza em `execucao`; ausencia e'
    # caso de recusa e precisa ser representavel no fixture.
    if chave in ("canais", "modalidades") and execucao is not None:
        execucao_dados["execucao"] = execucao
    return {"commit": commit, "plataforma": None, "execucoes": [execucao_dados]}


def escrever(raiz: Path, chave: str, dados: dict, subdir: str = "p-1") -> Path:
    destino = raiz / subdir
    destino.mkdir(parents=True, exist_ok=True)
    caminho = destino / f"{chave}.json"
    caminho.write_text(json.dumps(dados), encoding="utf-8")
    return caminho


def saidas_do_workflow() -> set[str]:
    """Nomes de relatorio que o desktop.yml grava em relatorios-do-setup/<v>.

    Dois formatos no workflow: caminho literal e o laco
    `foreach ($tipo in @("instalacao-limpa", "atualizacao"))` que escreve
    `<plataforma>-$tipo.json`. Ignorar o laco esconderia dois relatorios
    exigidos e a conferencia passaria com 11 em vez de 13.
    """
    texto = DESKTOP_WF.read_text(encoding="utf-8")
    nomes = set(
        re.findall(r"relatorios-do-setup/[^/\"]+/([a-z0-9-]+)\.json", texto)
    )
    for laco in re.finditer(r'foreach \(\$tipo in @\(([^)]*)\)\)', texto):
        tipos = re.findall(r'"([a-z0-9-]+)"', laco.group(1))
        trecho = texto[laco.end():laco.end() + 2000]
        for plataforma in set(
            re.findall(r"relatorios-do-setup/[^/\"]+/([a-z0-9]+)-\$tipo\.json", trecho)
        ):
            nomes.update(f"{plataforma}-{tipo}" for tipo in tipos)
    return nomes


class ChavesExigidasTest(unittest.TestCase):
    def test_exige_gerais_da_matriz_alem_dos_relatorios_do_workflow(self):
        matriz = json.loads(MATRIZ.read_text(encoding="utf-8"))
        chaves = montar_mod.chaves_exigidas(matriz)
        self.assertEqual(len(chaves), len(set(chaves)), "chave repetida na lista")
        for geral in GERAIS:
            self.assertIn(geral, chaves, f"faltou evidencia geral '{geral}'")
        do_workflow = saidas_do_workflow()
        self.assertTrue(do_workflow, "nenhum --saida encontrado no desktop.yml")
        for chave in do_workflow:
            self.assertIn(chave, chaves, f"workflow grava '{chave}' e o coletor nao exige")
        self.assertEqual(
            set(chaves),
            do_workflow | set(GERAIS),
            "lista exigida diverge de (workflow + gerais da matriz)",
        )

    def test_matriz_sem_gerais_recusa(self):
        matriz = json.loads(MATRIZ.read_text(encoding="utf-8"))
        matriz["evidencias"].pop("gerais")
        with self.assertRaises(ValueError):
            montar_mod.chaves_exigidas(matriz)


class MontarTest(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.raiz = Path(self._tmp.name)
        self.artefatos = self.raiz / "artefatos"
        self.manuais = self.raiz / "manuais"
        self.destino = self.raiz / "relatorios"
        self.artefatos.mkdir()
        self.manuais.mkdir()

    def tearDown(self):
        self._tmp.cleanup()

    def _encher(self, commit: str = SHA, gerais_commit: str | None = None):
        for chave in sorted(saidas_do_workflow()):
            escrever(self.artefatos, chave, relatorio(chave, commit))
        for chave in GERAIS:
            escrever(self.manuais, chave, relatorio(chave, gerais_commit or commit))

    def _saida(self, *argv) -> tuple[int, str]:
        buf = io.StringIO()
        with redirect_stdout(buf):
            rc = montar_mod.main(list(argv))
        return rc, buf.getvalue()

    def test_monta_quando_artefatos_cobrem_plataformas_e_manuais_cobrem_gerais(self):
        self._encher()
        rc, saida = self._saida(
            "--artefatos", str(self.artefatos),
            "--manuais", str(self.manuais),
            "--commit", SHA,
            "--destino", str(self.destino),
        )
        self.assertEqual(rc, 0, saida)
        arquivos = sorted(p.name for p in self.destino.glob("*.json"))
        esperado = sorted(f"{c}.json" for c in montar_mod.chaves_exigidas(
            json.loads(MATRIZ.read_text(encoding="utf-8"))
        ))
        self.assertEqual(arquivos, esperado)
        self.assertIn("idiomas", saida)
        self.assertIn("manuais", saida)

    def test_recusa_relatorio_geral_de_outro_commit_e_nao_escreve_nada(self):
        self._encher(gerais_commit=OUTRO)
        rc, saida = self._saida(
            "--artefatos", str(self.artefatos),
            "--manuais", str(self.manuais),
            "--commit", SHA,
            "--destino", str(self.destino),
        )
        self.assertEqual(rc, 1, saida)
        self.assertIn("OUTRO_COMMIT", saida)
        self.assertFalse(self.destino.exists(), "recusa escreveu parcial")

    def test_recusa_duas_copias_da_mesma_chave(self):
        self._encher()
        escrever(self.artefatos, "linux-atualizacao", relatorio("linux-atualizacao", SHA), "p-9")
        rc, saida = self._saida(
            "--artefatos", str(self.artefatos),
            "--manuais", str(self.manuais),
            "--commit", SHA,
            "--destino", str(self.destino),
        )
        self.assertEqual(rc, 1, saida)
        self.assertIn("DUPLICADO linux-atualizacao", saida)
        self.assertFalse(self.destino.exists())

    def test_recusa_chave_ausente_nomeando_o_relatorio(self):
        self._encher()
        (self.manuais / "p-1" / "modalidades.json").unlink()
        rc, saida = self._saida(
            "--artefatos", str(self.artefatos),
            "--manuais", str(self.manuais),
            "--commit", SHA,
            "--destino", str(self.destino),
        )
        self.assertEqual(rc, 1, saida)
        self.assertIn("AUSENTE modalidades", saida)
        self.assertFalse(self.destino.exists())

    def test_recusa_execucao_que_nao_foi_success(self):
        self._encher()
        escrever(self.manuais, "canais", relatorio("canais", SHA, status="failure"))
        rc, saida = self._saida(
            "--artefatos", str(self.artefatos),
            "--manuais", str(self.manuais),
            "--commit", SHA,
            "--destino", str(self.destino),
        )
        self.assertEqual(rc, 1, saida)
        self.assertIn("STATUS_NAO_SUCCESS canais", saida)
        self.assertFalse(self.destino.exists())

    def test_commit_que_nao_e_sha_inteiro_e_uso_invalido(self):
        self._encher()
        rc, saida = self._saida(
            "--artefatos", str(self.artefatos),
            "--manuais", str(self.manuais),
            "--commit", SHA[:8],
            "--destino", str(self.destino),
        )
        self.assertEqual(rc, 2, saida)

    def _montar_em(self, destino: Path) -> int:
        with redirect_stderr(io.StringIO()):
            rc, _ = self._saida(
                "--artefatos", str(self.artefatos),
                "--manuais", str(self.manuais),
                "--commit", SHA,
                "--destino", str(destino),
            )
        return rc

    def test_destino_que_toca_as_entradas_recusa_sem_apagar(self):
        # O destino e' recriado do zero: se for uma das entradas (ou contiver
        # uma, ou estiver dentro), a montagem apagaria os proprios relatorios.
        self._encher()
        antes = sorted(self.raiz.rglob("*"))
        for destino in (self.manuais, self.artefatos, self.raiz,
                        self.manuais / "p-1", self.manuais / "novo"):
            with self.subTest(destino=destino):
                self.assertEqual(self._montar_em(destino), 2)
                self.assertEqual(sorted(self.raiz.rglob("*")), antes)

    def test_destino_com_conteudo_alheio_recusa_sem_apagar(self):
        self._encher()
        self.destino.mkdir()
        alheio = self.destino / "anotacoes.txt"
        alheio.write_text("nao apagar", encoding="utf-8")
        self.assertEqual(self._montar_em(self.destino), 2)
        self.assertEqual(alheio.read_text(encoding="utf-8"), "nao apagar")

    def test_destino_que_e_arquivo_recusa(self):
        self._encher()
        self.destino.write_text("nao apagar", encoding="utf-8")
        self.assertEqual(self._montar_em(self.destino), 2)
        self.assertEqual(self.destino.read_text(encoding="utf-8"), "nao apagar")

    def test_remontagem_substitui_o_conjunto_anterior(self):
        self._encher()
        self.assertEqual(self._montar_em(self.destino), 0)
        velho = self.destino / "idiomas.json"
        velho.write_text("{}", encoding="utf-8")
        self.assertEqual(self._montar_em(self.destino), 0)
        self.assertEqual(json.loads(velho.read_text(encoding="utf-8"))["commit"], SHA)

    def test_recusa_modalidades_sem_cobrir_toda_a_promessa(self):
        # Cobertura parcial passava no montador e so reprovava no job release,
        # depois da tag (PROMESSA_NAO_COBERTA do portao): o conjunto local
        # parecia completo com `modalidades` so em `local`.
        self._encher()
        escrever(
            self.manuais,
            "modalidades",
            relatorio("modalidades", SHA, cobertura=["local"], execucao="real"),
        )
        rc, saida = self._saida(
            "--artefatos", str(self.artefatos),
            "--manuais", str(self.manuais),
            "--commit", SHA,
            "--destino", str(self.destino),
        )
        self.assertEqual(rc, 1, saida)
        self.assertIn("PROMESSA_NAO_COBERTA modalidades", saida)
        self.assertIn("online", saida)
        self.assertFalse(self.destino.exists(), "recusa escreveu parcial")

    def test_recusa_canais_cobertos_so_por_execucao_simulada(self):
        self._encher()
        escrever(
            self.manuais,
            "canais",
            relatorio("canais", SHA, cobertura=list(PROMESSAS["canais"]), execucao="simulado"),
        )
        rc, saida = self._saida(
            "--artefatos", str(self.artefatos),
            "--manuais", str(self.manuais),
            "--commit", SHA,
            "--destino", str(self.destino),
        )
        self.assertEqual(rc, 1, saida)
        self.assertIn("PROMESSA_SO_SIMULADA canais", saida)
        self.assertFalse(self.destino.exists())

    def test_recusa_canais_sem_campo_execucao(self):
        self._encher()
        escrever(
            self.manuais,
            "canais",
            relatorio("canais", SHA, cobertura=list(PROMESSAS["canais"]), execucao=None),
        )
        rc, saida = self._saida(
            "--artefatos", str(self.artefatos),
            "--manuais", str(self.manuais),
            "--commit", SHA,
            "--destino", str(self.destino),
        )
        self.assertEqual(rc, 1, saida)
        self.assertIn("EVIDENCIA_NATUREZA_AUSENTE canais", saida)
        self.assertFalse(self.destino.exists())

    def test_aceita_modalidades_simuladas_cobrindo_local_e_online(self):
        # Paridade com o portao: modalidade simulada cobre local/online; so o
        # item de integracao externa (`cloud`, fora da promessa) ficaria de fora.
        self._encher()
        escrever(
            self.manuais,
            "modalidades",
            relatorio(
                "modalidades", SHA,
                cobertura=list(PROMESSAS["modalidades"]), execucao="simulado",
            ),
        )
        self.assertEqual(self._montar_em(self.destino), 0)

    def test_promessas_ausente_e_uso_invalido(self):
        self._encher()
        with redirect_stderr(io.StringIO()):
            rc, _ = self._saida(
                "--artefatos", str(self.artefatos),
                "--manuais", str(self.manuais),
                "--commit", SHA,
                "--destino", str(self.destino),
                "--promessas", str(self.raiz / "nao-existe.json"),
            )
        self.assertEqual(rc, 2)
        self.assertFalse(self.destino.exists())

    def test_promessas_omitida_recusa_em_vez_de_desligar_a_cobertura(self):
        # Sem arquivo de promessas nao ha como saber o que cobrir: recusar e'
        # melhor que aceitar um conjunto com cobertura arbitraria.
        self._encher()
        anterior = montar_mod.PROMESSAS_PADRAO
        montar_mod.PROMESSAS_PADRAO = self.raiz / "ausente.json"
        try:
            with redirect_stderr(io.StringIO()):
                rc, _ = self._saida(
                    "--artefatos", str(self.artefatos),
                    "--manuais", str(self.manuais),
                    "--commit", SHA,
                    "--destino", str(self.destino),
                )
        finally:
            montar_mod.PROMESSAS_PADRAO = anterior
        self.assertEqual(rc, 2)
        self.assertFalse(self.destino.exists())

    def _separar(self, chave: str, partes: dict[str, dict]) -> None:
        """Troca `<chave>.json` por um relatorio por item, como o emissor grava."""
        (self.manuais / "p-1" / f"{chave}.json").unlink()
        for item, extra in partes.items():
            dados = relatorio(chave, SHA, **{"cobertura": [item], **extra})
            escrever(self.manuais, f"{chave}-{item}", dados)

    def _montar(self) -> tuple[int, str]:
        return self._saida(
            "--artefatos", str(self.artefatos),
            "--manuais", str(self.manuais),
            "--commit", SHA,
            "--destino", str(self.destino),
        )

    def test_modalidades_em_um_relatorio_por_modo_monta_e_o_gerador_aceita(self):
        # `setup_modalidades.py` roda um modo por invocacao e grava
        # modalidades-local.json e modalidades-online.json; o gerador do corte
        # soma os dois. O montador nao pode exigir um arquivo que ninguem emite.
        self._encher()
        self._separar("modalidades", {"local": {}, "online": {}})
        rc, saida = self._montar()
        self.assertEqual(rc, 0, saida)
        nomes = {p.stem for p in self.destino.glob("modalidades*.json")}
        self.assertEqual(nomes, {"modalidades-local", "modalidades-online"})

        gerador = _carregar("setup_evidence")
        gerais = self.raiz / "so-gerais"
        gerais.mkdir()
        proveniencia = {
            "origem": "manual", "commit": SHA, "operador": "teste", "maquina": "teste",
        }
        for nome in nomes:
            dados = json.loads((self.destino / f"{nome}.json").read_text(encoding="utf-8"))
            dados["proveniencia_execucao"] = proveniencia
            (gerais / f"{nome}.json").write_text(json.dumps(dados), encoding="utf-8")
        with self.assertRaises(gerador.ErroEvidencia) as ctx:
            gerador.coletar(
                gerais, commit=SHA, artefatos=self.artefatos,
                matriz=json.loads(MATRIZ.read_text(encoding="utf-8")),
                promessas=PROMESSAS,
            )
        # As outras evidencias faltam de proposito; `modalidades` nao.
        self.assertIn("evidencia ausente para", str(ctx.exception))
        self.assertNotIn("modalidades", str(ctx.exception))

    def test_relatorio_por_item_faltando_nomeia_o_item(self):
        self._encher()
        self._separar("modalidades", {"local": {}})
        rc, saida = self._montar()
        self.assertEqual(rc, 1, saida)
        self.assertIn("PROMESSA_NAO_COBERTA modalidades: online", saida)
        self.assertFalse(self.destino.exists())

    def test_fontes_da_mesma_evidencia_que_o_gerador_recusa_reprovam_aqui(self):
        casos = {
            "COBERTURA_REPETIDA": {"local": {}, "online": {"cobertura": ["local", "online"]}},
            "NATUREZA_DIVERGENTE": {"local": {}, "online": {"execucao": "simulado"}},
        }
        for codigo, partes in casos.items():
            with self.subTest(codigo=codigo):
                self._encher()
                self._separar("modalidades", partes)
                rc, saida = self._montar()
                self.assertEqual(rc, 1, saida)
                self.assertIn(f"{codigo} modalidades", saida)
                self.assertFalse(self.destino.exists())

    def test_duas_execucoes_no_mesmo_relatorio_reprovam(self):
        # Juntar os dois modos a mao num arquivo so: o gerador recusa.
        self._encher()
        dados = relatorio("modalidades", SHA, cobertura=["local"])
        dados["execucoes"] += relatorio("modalidades", SHA, cobertura=["online"])["execucoes"]
        escrever(self.manuais, "modalidades", dados)
        rc, saida = self._montar()
        self.assertEqual(rc, 1, saida)
        self.assertIn("EXECUCAO_REPETIDA modalidades", saida)

    def test_parte_de_outro_commit_ou_repetida_recusa(self):
        self._encher()
        self._separar("modalidades", {"local": {}, "online": {}})
        escrever(
            self.manuais, "modalidades-online",
            relatorio("modalidades", OUTRO, cobertura=["online"]),
        )
        rc, saida = self._montar()
        self.assertEqual(rc, 1, saida)
        self.assertIn("OUTRO_COMMIT modalidades", saida)
        escrever(
            self.manuais, "modalidades-online",
            relatorio("modalidades", SHA, cobertura=["online"]), "p-2",
        )
        rc, saida = self._montar()
        self.assertEqual(rc, 1, saida)
        self.assertIn("DUPLICADO modalidades-online", saida)

    def test_remontagem_troca_relatorio_unico_por_relatorios_por_item(self):
        self._encher()
        self.assertEqual(self._montar_em(self.destino), 0)
        self._separar("modalidades", {"local": {}, "online": {}})
        self.assertEqual(self._montar_em(self.destino), 0)
        self.assertFalse((self.destino / "modalidades.json").exists())
        self.assertEqual(self._montar_em(self.destino), 0)


if __name__ == "__main__":
    unittest.main()
