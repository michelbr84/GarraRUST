"""Pacote .rpm grafico do Linux no build/CI do desktop (#2094, S11).

A promessa da #2094 e `.AppImage`, `.deb` **e** `.rpm` graficos. O `.rpm` da CLI
(`garraia-linux-<arch>.rpm`, nfpm) nao satisfaz: e outro produto. O
`setup_gate.py` ja exige `rpm` para `linux/x86_64`; se o build nunca produzir o
arquivo, o portao da v0.6.0 reprova para sempre por um pacote que o script nao
gera.

Estes testes leem os arquivos que o CI executa (`scripts/build-desktop-linux.sh`,
`.github/workflows/desktop.yml`) e o `tauri.conf.json`, reprovando quando:

- o bundler deixa de pedir `rpm` ou o script deixa de estagiar o nome estavel;
- o job de PR deixa de instalar `rpmbuild` (o bundler falha sem ele);
- a verificacao de conteudo do `.rpm` some (propriedade do sidecar);
- o pacote grafico deixa de reconciliar com o pacote `garraia` da CLI
  (Provides/Conflicts/Obsoletes).
"""

from __future__ import annotations

import json
import re
import unittest
from pathlib import Path

import yaml

REPO_ROOT = Path(__file__).resolve().parents[3]
SCRIPT = REPO_ROOT / "scripts" / "build-desktop-linux.sh"
DESKTOP_WF = REPO_ROOT / ".github" / "workflows" / "desktop.yml"
TAURI_CONF = REPO_ROOT / "crates" / "garraia-desktop" / "src-tauri" / "tauri.conf.json"


def _job_steps(job: str) -> list[dict]:
    dados = yaml.safe_load(DESKTOP_WF.read_text(encoding="utf-8"))
    return list(((dados.get("jobs") or {}).get(job) or {}).get("steps") or [])


def _runs(steps: list[dict]) -> list[str]:
    return [str(s.get("run") or "") for s in steps]


class BuildScriptRpm(unittest.TestCase):
    def setUp(self) -> None:
        self.script = SCRIPT.read_text(encoding="utf-8")

    def test_bundler_pede_rpm(self):
        self.assertIn(
            "--bundles deb appimage rpm",
            self.script,
            "build-desktop-linux.sh nao pede o bundle rpm ao Tauri",
        )

    def test_estagia_nome_estavel(self):
        self.assertIn(
            "garraia-desktop-linux-$arch.rpm",
            self.script,
            "o .rpm nao e estagiado com o nome estavel (URL permanente + manifesto)",
        )

    def test_falha_alto_sem_rpm(self):
        self.assertRegex(
            self.script,
            r"nenhum \.rpm encontrado",
            "sem guarda, um bundler que saia 0 sem .rpm deixa o script verde",
        )
        self.assertIn("target/release/bundle/rpm/", self.script)


class WorkflowRpm(unittest.TestCase):
    def test_job_instala_rpmbuild(self):
        passos = _runs(_job_steps("build-linux-bundles"))
        instala = [p for p in passos if "apt-get install" in p]
        self.assertEqual(len(instala), 1, "esperado um unico passo de instalacao")
        self.assertRegex(
            instala[0],
            r"(?m)\brpm\b",
            "o job nao instala o pacote rpm (rpmbuild) — o bundle rpm falha",
        )

    def test_verifica_conteudo_do_rpm(self):
        passos = _job_steps("build-linux-bundles")
        verifica = [
            str(s.get("run") or "")
            for s in passos
            if "Verify" in str(s.get("name") or "")
        ]
        self.assertTrue(verifica, "o job perdeu o passo de verificacao dos bundles")
        corpo = "\n".join(verifica)
        self.assertIn("garraia-desktop-linux-x86_64.rpm", corpo)
        self.assertIn("rpm -qlp", corpo)
        self.assertIn("/usr/bin/garraia", corpo)
        self.assertIn("/usr/lib/garraia-desktop/node/bin/node", corpo)


class SmokeLinuxExecutaRpm(unittest.TestCase):
    """O `.rpm` precisa ser EXTRAIDO e executado, nao so listado.

    `rpm -qlp` prova o manifesto; nao prova que o layout extraido funciona. O
    `.deb` e o AppImage sao extraidos no `smoke-linux` e o self-test roda a
    partir da arvore; sem o mesmo tratamento, um `.rpm` com caminho relativo
    quebrado (sidecar procurando o Node em outro prefixo) passa verde em PR e
    so falha na maquina do usuario de Fedora/openSUSE.
    """

    def setUp(self) -> None:
        self.passos = _job_steps("smoke-linux")
        self.corpo = "\n".join(_runs(self.passos))

    def test_smoke_linux_extrai_o_rpm(self):
        self.assertIn(
            "rpm2cpio",
            self.corpo,
            "smoke-linux nao extrai o .rpm (so o build-linux-bundles lista o manifesto)",
        )
        self.assertIn("garraia-desktop-linux-x86_64.rpm", self.corpo)

    def test_self_test_roda_a_partir_do_rpm_extraido(self):
        # A extracao tem de alimentar o mesmo assert_selftest do .deb: sidecar
        # extraido do .rpm, nao o do .deb reaproveitado.
        self.assertRegex(
            self.corpo,
            r"assert_selftest\s+\"?\$?\{?r[a-z]*_?sidecar",
            "o self-test do .rpm nao roda a partir do sidecar extraido do proprio .rpm",
        )

    def test_script_versionado_so_roda_depois_do_checkout(self):
        # O job comeca so com o artefato baixado: sem `actions/checkout`, o
        # `scripts/ci/extract-rpm-payload.sh` nao existe no runner e o smoke
        # morre com exit 127 antes de provar o .rpm.
        checkout_visto = False
        for passo in self.passos:
            if str(passo.get("uses") or "").startswith("actions/checkout@"):
                checkout_visto = True
            if re.search(r"(?m)(^|\s)scripts/", str(passo.get("run") or "")):
                self.assertTrue(
                    checkout_visto,
                    f"passo {passo.get('name')!r} chama scripts/ sem checkout antes",
                )

    def test_smoke_instala_rpm2cpio(self):
        instalacoes = [
            str(s.get("run") or "")
            for s in self.passos
            if "apt-get install" in str(s.get("run") or "")
        ]
        self.assertTrue(
            instalacoes, "smoke-linux nao instala as ferramentas de extracao"
        )
        corpo = "\n".join(instalacoes)
        self.assertRegex(corpo, r"(?m)\brpm\b", "falta o pacote rpm (rpm2cpio)")
        self.assertRegex(corpo, r"(?m)\bcpio\b", "falta o cpio")


class ReconciliaComCli(unittest.TestCase):
    def test_rpm_declara_o_pacote_da_cli(self):
        conf = json.loads(TAURI_CONF.read_text(encoding="utf-8"))
        rpm = ((conf.get("bundle") or {}).get("linux") or {}).get("rpm") or {}
        self.assertIn("garraia", rpm.get("provides") or [], "rpm sem Provides: garraia")
        self.assertIn("garraia", rpm.get("conflicts") or [], "rpm sem Conflicts: garraia")
        self.assertIn(
            "garraia",
            rpm.get("obsoletes") or [],
            "rpm sem Obsoletes: garraia — upgrade do pacote CLI deixa dois donos",
        )


class ReleasePublicaRpm(unittest.TestCase):
    """Sem a entrada em `files:`, o .rpm produzido nunca chega a release.

    O `softprops/action-gh-release` roda com `fail_on_unmatched_files: false`;
    um asset ausente da lista e omitido em silencio, e o manifesto/gate da
    v0.6.0 reprovaria com o pacote existindo so no runner.
    """

    def test_rpm_do_desktop_entra_nos_assets(self):
        texto = (REPO_ROOT / ".github" / "workflows" / "release.yml").read_text(
            encoding="utf-8"
        )
        self.assertIn("release/garraia-desktop-linux-x86_64.rpm", texto)
        self.assertIn("release/garraia-desktop-linux-x86_64.deb", texto)


if __name__ == "__main__":
    unittest.main()
