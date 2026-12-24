#!/usr/bin/env python3
"""Tests para `scripts/setup/check_ipc_contract.py` — o contrato UI->IPC do Setup.

Escrito em `unittest` (stdlib) e standalone, no mesmo molde de
`scripts/security/tests/test_ledger_anchors.py`: roda com
`python3 scripts/setup/tests/test_ipc_contract.py` em qualquer runner, sem
`pip install`, para o job novo do Linux nao ganhar superficie de supply-chain.

Motivacao (defeito real): em `5e12838c` o CI do desktop reprovou porque
`ui/setup.js` chamava um comando que nao existia no `invoke_handler` — o
erro so aparece no compile do crate `garraia-desktop` + `src-tauri`, que as
maquinas sem `webkit2gtk`/`libsoup` nao compilam. Este gate le os dois lados
como texto e reprova em segundos, em qualquer SO.

Cada teste abaixo foi escrito para MORRER se o comportamento correspondente
sair do checker; o caso do comentario (`// setup_x,`) passa a verde se o
parser parar de remover comentario antes de comparar.
"""

from __future__ import annotations

import pathlib
import subprocess
import sys
import tempfile
import textwrap
import unittest

RAIZ_REPO = pathlib.Path(__file__).resolve().parents[3]
SCRIPT = RAIZ_REPO / "scripts" / "setup" / "check_ipc_contract.py"


def _escrever(base: pathlib.Path, relativo: str, conteudo: str) -> None:
    destino = base / relativo
    destino.parent.mkdir(parents=True, exist_ok=True)
    destino.write_text(textwrap.dedent(conteudo), encoding="utf-8")


def _montar(base: pathlib.Path, handler: str, arquivos_ui: dict[str, str]) -> None:
    _escrever(
        base,
        "crates/garraia-desktop/src-tauri/src/lib.rs",
        "fn run() {\n"
        "    tauri::Builder::default()\n"
        "        .invoke_handler(tauri::generate_handler![\n"
        f"{handler}"
        "        ])\n"
        "        .run(tauri::generate_context!())\n"
        "        .expect(\"erro\");\n"
        "}\n",
    )
    for nome, corpo in arquivos_ui.items():
        _escrever(base, f"crates/garraia-desktop/ui/{nome}", corpo)


def _rodar(base: pathlib.Path) -> subprocess.CompletedProcess:
    return subprocess.run(
        [sys.executable, str(SCRIPT), "--raiz", str(base)],
        capture_output=True,
        text=True,
        timeout=120,
    )


class ContratoOkTest(unittest.TestCase):
    def test_toda_chamada_da_ui_esta_no_handler(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            base = pathlib.Path(tmp)
            _montar(
                base,
                "            setup::setup_escolhas_ler,\n"
                "            setup::setup_checkpoint_gravar,\n",
                {"setup.js": "invoke('setup_escolhas_ler');\n"
                             "await invoke(\"setup_checkpoint_gravar\", {});\n"},
            )
            r = _rodar(base)
            self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
            self.assertIn("2", r.stdout)  # 2 comandos da UI conferidos

    def test_comando_de_plugin_nao_e_exigido_do_handler(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            base = pathlib.Path(tmp)
            _montar(
                base,
                "            setup::setup_escolhas_ler,\n",
                {"setup.js": "invoke('plugin:updater|download');\n"
                             "invoke('setup_escolhas_ler');\n"},
            )
            r = _rodar(base)
            self.assertEqual(r.returncode, 0, r.stdout + r.stderr)


class DivergenciaTest(unittest.TestCase):
    def test_ui_chamando_comando_ausente_reprova_e_nomeia_o_comando(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            base = pathlib.Path(tmp)
            _montar(
                base,
                "            setup::setup_escolhas_ler,\n",
                {"setup.js": "invoke('setup_escolhas_ler');\n"
                             "invoke('setup_restaurar_backup');\n"},
            )
            r = _rodar(base)
            self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
            self.assertIn("setup_restaurar_backup", r.stdout)
            # O comando tem de aparecer como AUSENTE do handler, nao como entrada
            # ilegivel — senao a reprovacao certa passaria pelo motivo errado.
            self.assertIn("ausentes do invoke_handler", r.stdout)
            self.assertNotIn("ilegivel", r.stdout)

    def test_entrada_comentada_no_handler_nao_conta_como_registrada(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            base = pathlib.Path(tmp)
            _montar(
                base,
                "            setup::setup_escolhas_ler,\n"
                "            // setup::setup_restaurar_backup,\n"
                "            // #2085: pendente de costura\n"
                "            setup::setup_instalacao_preparar,\n",
                {"setup.js": "invoke('setup_restaurar_backup');\n"
                             "invoke('setup_instalacao_preparar');\n"},
            )
            r = _rodar(base)
            self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
            self.assertIn("setup_restaurar_backup", r.stdout)
            self.assertIn("ausentes do invoke_handler", r.stdout)

    def test_nome_citado_em_comentario_na_ui_nao_conta_como_chamada(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            base = pathlib.Path(tmp)
            _montar(
                base,
                "            setup::setup_escolhas_ler,\n",
                {"setup.js": "// invoke('comando_fantasma') era o bug do 5e12838c\n"
                             "invoke('setup_escolhas_ler');\n"},
            )
            r = _rodar(base)
            self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
            self.assertNotIn("comando_fantasma", r.stdout)


class ColetaVaziaTest(unittest.TestCase):
    def test_sem_arquivos_de_ui_falha_fechado(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            base = pathlib.Path(tmp)
            _montar(base, "            setup::setup_escolhas_ler,\n", {})
            r = _rodar(base)
            self.assertEqual(r.returncode, 2, r.stdout + r.stderr)

    def test_sem_entradas_no_handler_falha_fechado(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            base = pathlib.Path(tmp)
            _montar(base, "", {"setup.js": "invoke('setup_escolhas_ler');\n"})
            r = _rodar(base)
            self.assertEqual(r.returncode, 2, r.stdout + r.stderr)

    def test_arquivos_de_ui_sem_nenhum_invoke_falha_fechado(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            base = pathlib.Path(tmp)
            _montar(
                base,
                "            setup::setup_escolhas_ler,\n",
                {"ws.js": "const x = 1;\n"},  # .js existe, zero chamadas
            )
            r = _rodar(base)
            self.assertEqual(r.returncode, 2, r.stdout + r.stderr)

    def test_raiz_sem_crate_do_desktop_falha_fechado(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            r = _rodar(pathlib.Path(tmp))
            self.assertEqual(r.returncode, 2, r.stdout + r.stderr)


def _handler_do_lib() -> str:
    """Registro real do `invoke_handler` em lib.rs, sem comentarios."""
    lib = (RAIZ_REPO / "crates/garraia-desktop/src-tauri/src/lib.rs").read_text(
        encoding="utf-8"
    )
    pos = lib.find("generate_handler!")
    if pos < 0:
        raise AssertionError("lib.rs sem generate_handler!")
    abre = lib.find("[", pos)
    fecha = lib.find("]", abre)
    if not (0 <= abre < fecha):
        raise AssertionError("bloco generate_handler! ilegivel")
    bloco = lib[abre + 1 : fecha]
    # Comentarios nao registram comando; remover evita falso positivo de
    # uma linha comentada explicando a remocao.
    linhas = [l.split("//", 1)[0] for l in bloco.splitlines()]
    return "\n".join(linhas)


class ComandosNuvemLegadosTest(unittest.TestCase):
    """O fluxo Cloud antigo nao volta ao `invoke_handler` (#2090).

    `setup_nuvem_iniciar/retorno/vincular/cancelar` eram o protocolo manual
    anterior a `setup_nuvem_login/estado/confirmar/concluir/renovar/desconectar`.
    Nenhuma tela os chamava, mas a webview podia invoca-los (inclusive
    `setup_nuvem_vincular` com conta/instancia escolhidas por ela). Foram
    removidos como o `setup_nuvem_vincular_confirmada` da #2267; este teste
    le o handler real do repositorio e reprova se algum voltar.
    """

    LEGADOS = (
        "setup_nuvem_iniciar",
        "setup_nuvem_retorno",
        "setup_nuvem_vincular",
        "setup_nuvem_cancelar",
    )

    def _handler_real(self) -> str:
        return _handler_do_lib()

    def test_comandos_legados_ausentes_do_handler(self) -> None:
        handler = self._handler_real()
        presentes = [c for c in self.LEGADOS if f"::{c}," in handler or f"::{c} " in handler]
        self.assertEqual(presentes, [], f"comandos legados ainda registrados: {presentes}")

    def test_handler_real_tem_o_fluxo_atual(self) -> None:
        # Controle positivo: o leitor acima realmente enxerga o handler; sem
        # ele a ausencia dos legados seria verdadeira por leitura vazia.
        handler = self._handler_real()
        self.assertIn("::setup_nuvem_login,", handler)


class ComandosSemChamadorDaTelaTest(unittest.TestCase):
    """`setup_checkpoint_gravar` nao volta ao `invoke_handler` (#2084/#2092).

    O comando deixava a webview gravar `setup-checkpoint.json` inteiro (so
    bloqueando promocao a `validado`/`concluido`). Nenhuma tela o chamava:
    quem grava o checkpoint e a casca, nos comandos que conferem evidencia
    (`conversa_validar`, `preparar_atualizacao`, `escolhas_gravar`). Expor
    escrita de checkpoint a pagina sem uso legitimo e superficie a mais; foi
    removido como `setup_nuvem_vincular_confirmada` (#2267) e os legados
    Cloud (#2379). Este teste le o handler real e reprova se voltar.
    """

    def _handler_real(self) -> str:
        return _handler_do_lib()

    def test_checkpoint_gravar_da_tela_ausente_do_handler(self) -> None:
        handler = self._handler_real()
        self.assertNotIn("::setup_checkpoint_gravar,", handler)
        self.assertNotIn("::setup_checkpoint_gravar ", handler)

    def test_handler_real_ainda_le_o_checkpoint(self) -> None:
        # Controle positivo: a leitura continua registrada (retomada na tela).
        self.assertIn("::setup_checkpoint_ler,", self._handler_real())


if __name__ == "__main__":
    unittest.main(verbosity=2)
