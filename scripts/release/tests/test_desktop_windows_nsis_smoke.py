"""O `.exe` NSIS do Windows tem de ser INSTALADO e desinstalado no CI (#2093, S10).

A #2093 promete instalar em máquina limpa com `.exe` NSIS **e** `.msi`. O que
existia ate aqui:

- `build-installer.ps1` exige que o bundler produza o `-setup.exe` e o job de PR
  confere que o arquivo nao esta vazio;
- `smoke-windows` instala, roda `garraia whatsapp self-test` e desinstala — mas
  **so o MSI**;
- `update-windows` faz upgrade 0.4.9 -> 0.4.10 e desinstalacao — tambem **so o MSI**.

Ou seja: um NSIS quebrado (nao instala, instala sem o sidecar/node, nao registra
versao ou deixa lixo ao desinstalar) passava por todos os checks e so apareceria
no usuario. Estes testes leem o workflow que o CI executa e reprovam se o job
NSIS sumir ou perder uma das assercoes de aceite.

O teste NAO executa Windows: a prova de execucao real e o proprio job rodando
no runner windows-latest do PR. Aqui se trava a regressao estrutural.
"""

from __future__ import annotations

import re
import unittest
from pathlib import Path

import yaml

REPO_ROOT = Path(__file__).resolve().parents[3]
DESKTOP_WF = REPO_ROOT / ".github" / "workflows" / "desktop.yml"
JOB = "smoke-windows-nsis"


def _job(name: str = JOB) -> dict:
    dados = yaml.safe_load(DESKTOP_WF.read_text(encoding="utf-8"))
    jobs = (dados.get("jobs") or {})
    if name not in jobs:
        raise AssertionError(f"desktop.yml nao tem o job {name!r}")
    return jobs[name]


def _steps(name: str = JOB) -> list[dict]:
    return list(_job(name).get("steps") or [])


def _step_containing(needle: str, name: str = JOB) -> dict:
    for passo in _steps(name):
        corpo = str(passo.get("run") or "")
        if needle in corpo:
            return passo
    raise AssertionError(f"nenhum passo do job {name!r} contem {needle!r}")


class JobNsisExiste(unittest.TestCase):
    def test_job_existe_e_depende_do_build(self) -> None:
        job = _job()
        needs = job.get("needs")
        if isinstance(needs, str):
            needs = [needs]
        self.assertIn(
            "build-installer",
            needs or [],
            "o job NSIS precisa reutilizar o artefato do build-installer",
        )

    def test_roda_em_windows_com_teto(self) -> None:
        job = _job()
        self.assertEqual(job.get("runs-on"), "windows-latest")
        teto = job.get("timeout-minutes")
        self.assertIsInstance(teto, int, "job NSIS sem timeout-minutes")
        self.assertLessEqual(teto, 45, "job NSIS com teto folgado demais para um smoke")

    def test_baixa_o_artefato_do_build(self) -> None:
        corpo = DESKTOP_WF.read_text(encoding="utf-8")
        self.assertIn("garraia-desktop-windows-pr", corpo)
        passos = [s for s in _steps() if str(s.get("uses") or "").startswith("actions/download-artifact")]
        self.assertTrue(passos, "o job NSIS nao baixa o artefato garraia-desktop-windows-pr")
        with_ = passos[0].get("with") or {}
        self.assertEqual(with_.get("name"), "garraia-desktop-windows-pr")


class InstalaEDesinstalaOExe(unittest.TestCase):
    def test_instala_o_setup_exe_em_silencio(self) -> None:
        passo = _step_containing("garraia-desktop-windows-x86_64-setup.exe")
        corpo = str(passo.get("run") or "")
        # A flag tem de estar na INVOCACAO do setup.exe. Um `/S` solto no corpo
        # (o do uninstall.exe, por exemplo) nao prova que a instalacao e
        # silenciosa — sem isso o setup abre UI e trava o runner.
        self.assertRegex(
            corpo,
            r"Invoke-Bounded\s+\$setup\s+@\('/S'\)",
            "o job nao instala o .exe NSIS em modo silencioso (/S) na invocacao do setup",
        )

    def test_acha_a_instalacao_pelo_registro(self) -> None:
        corpo = str(_step_containing("garraia-desktop-windows-x86_64-setup.exe").get("run") or "")
        self.assertIn(
            "Uninstall",
            corpo,
            "sem ler o registro de desinstalacao o job depende de um caminho fixo "
            "que muda com o installMode do NSIS",
        )
        self.assertRegex(
            corpo,
            r"HKCU:|HKLM:",
            "o registro de desinstalacao tem de ser procurado em HKCU e HKLM",
        )

    def test_confere_versao_registrada_contra_o_pacote(self) -> None:
        corpo = str(_step_containing("garraia-desktop-windows-x86_64-setup.exe").get("run") or "")
        self.assertIn(
            "DisplayVersion",
            corpo,
            "o job nao confere a versao que o instalador registrou",
        )
        self.assertIn(
            "VersionInfo",
            corpo,
            "a versao registrada tem de ser comparada com a do proprio setup.exe, "
            "nao com um literal que envelhece",
        )
        # A comparacao tem de ser uma condicao que usa os dois valores; um
        # `if ($false)` ou uma versao hardcoded deixa o check sem efeito.
        self.assertRegex(
            corpo,
            r"if\s*\(\(TresCampos\s+\$versaoRegistrada\)\s*-ne\s*\(TresCampos\s+\$versaoPacote\)\)",
            "o job nao compara de fato a versao registrada com a do pacote",
        )

    def test_roda_self_test_do_pacote_instalado(self) -> None:
        corpo = str(_step_containing("garraia-desktop-windows-x86_64-setup.exe").get("run") or "")
        self.assertIn("whatsapp', 'self-test", corpo.replace('"', "'"))
        self.assertIn("node_origin", corpo)
        self.assertIn("privado", corpo)
        self.assertIn(
            "node\\node.exe",
            corpo,
            "o self-test tem de provar que o node privado veio no pacote NSIS",
        )

    def test_desinstala_com_o_uninstaller_e_preserva_dado_do_usuario(self) -> None:
        corpo = str(_step_containing("garraia-desktop-windows-x86_64-setup.exe").get("run") or "")
        self.assertIn("uninstall.exe", corpo, "o job nao executa o uninstall.exe do NSIS")
        self.assertRegex(
            corpo,
            r"\$desinstalador\s*=\s*Join-Path\s+\$dirExe\s+[\"']uninstall\.exe[\"']",
            "o desinstalador invocado nao e o uninstall.exe do proprio diretorio instalado",
        )
        self.assertIn(
            "smoke-marker.txt",
            corpo,
            "o job nao prova que o dado do usuario sobrevive a desinstalacao",
        )
        self.assertRegex(
            corpo,
            r"Test-Path\s+\(Join-Path\s+\$userData\s+[\"']smoke-marker\.txt[\"']\)",
            "o smoke NSIS nao verifica o marcador depois de desinstalar",
        )

    def test_upgrade_from_published_release_is_exercised(self) -> None:
        corpo = str(
            _step_containing("garraia-desktop-windows-x86_64-setup.exe").get("run") or ""
        )
        # O criterio da S10 exige atualizar DE UMA VERSAO SUPORTADA preservando
        # dado do usuario. Instalar o build atual do zero nao prova upgrade: o
        # .msi tem o job `update-windows`, o .exe nao tinha nada.
        self.assertRegex(
            corpo,
            r"releases/download/v\d+\.\d+\.\d+/garraia-desktop-windows-x86_64-setup\.exe",
            "o smoke NSIS nao baixa um setup.exe de release publicada para testar upgrade",
        )
        self.assertRegex(
            corpo,
            r"Invoke-WebRequest[^\n]*releases/download/v\d+\.\d+\.\d+/garraia-desktop-windows-x86_64-setup\.exe[^\n]*-OutFile",
            "o instalador antigo tem de ser baixado para disco (-OutFile) para ser executado",
        )
        # A fase de upgrade tem de vir DEPOIS do smoke de instalacao limpa
        # (senao o "antigo" instalado em cima do build do PR inverteria a ordem).
        pos_uninstall_ok = corpo.find("UNINSTALL OK")
        pos_antigo = corpo.find("releases/download/v")
        self.assertGreater(pos_antigo, -1)
        self.assertGreater(
            pos_antigo,
            pos_uninstall_ok,
            "a fase de upgrade aparece antes do smoke de instalacao limpa",
        )

    def test_upgrade_preserva_marcador_do_usuario(self) -> None:
        corpo = str(
            _step_containing("garraia-desktop-windows-x86_64-setup.exe").get("run") or ""
        )
        # O marcador tem de ser recriado ANTES de instalar o pacote novo sobre o
        # antigo e conferido DEPOIS — duas verificacoes de Test-Path no mesmo
        # passo (uninstall e upgrade). Uma so nao prova nada do upgrade.
        self.assertGreaterEqual(
            len(
                re.findall(
                    r"Test-Path\s+\(Join-Path\s+\$userData\s+[\"']smoke-marker\.txt[\"']\)",
                    corpo,
                )
            ),
            2,
            "o marcador do usuario nao e verificado depois do upgrade",
        )
        pos_antigo = corpo.find("releases/download/v")
        pos_upgrade_install = corpo.rfind("Invoke-Bounded $setup")
        self.assertGreater(pos_upgrade_install, pos_antigo, "o pacote novo nao e instalado depois do antigo")
        # O marcador tem de ser recriado entre instalar o antigo e instalar o
        # novo sobre ele; senao o "preservado" nao prova nada do upgrade.
        self.assertNotEqual(
            corpo.find("Set-Content", pos_antigo, pos_upgrade_install),
            -1,
            "o marcador do upgrade precisa ser criado entre o instalador antigo e o novo",
        )

    def test_upgrade_confere_versao_e_uma_unica_entrada(self) -> None:
        corpo = str(
            _step_containing("garraia-desktop-windows-x86_64-setup.exe").get("run") or ""
        )
        # Depois do upgrade a versao registrada tem de ser a do pacote novo
        # (duas comparacoes TresCampos: instalacao limpa e pos-upgrade).
        self.assertGreaterEqual(
            corpo.count("(TresCampos $versaoRegistrada) -ne (TresCampos $versaoPacote)"),
            2,
            "o upgrade nao recompara a versao registrada com a do pacote",
        )
        # Coexistencia: se o installMode mudou entre as versoes, ficam DUAS
        # instalacoes registradas — o job tem de detectar, nao passar.
        self.assertRegex(
            corpo,
            r"if\s*\(\s*\$entradasAposUpgrade\.Count\s*-ne\s*1\s*\)",
            "o job nao detecta coexistencia de duas entradas apos o upgrade NSIS",
        )
        self.assertIn(
            "UPGRADE NSIS OK",
            corpo,
            "o job nao emite a linha de aceite do upgrade",
        )

    def test_uninstall_wait_covers_the_whole_install_tree(self) -> None:
        """A espera do uninstaller tem de cobrir o diretorio, nao so o garraia.exe.

        Medido no run 51037156900 (job 157621990385, head 1a667d53): depois de
        `uninstall.exe /S` o laco parava assim que `garraia.exe` sumia e a
        assercao de `bridge-whatsapp` reprovava 3 s depois — o uninstaller do
        NSIS se relanca de %TEMP% e apaga arquivo por arquivo, e o proprio
        runner terminou um processo `Un...` orfao no cleanup. Esperar so o exe
        julga o diretorio no meio da limpeza.
        """
        corpo = str(
            _step_containing("garraia-desktop-windows-x86_64-setup.exe").get("run") or ""
        )
        trecho = corpo[corpo.find('Fase "desinstalar (uninstall.exe') :]
        self.assertTrue(trecho, "nao achei a fase de desinstalacao NSIS")
        antes = trecho[: trecho.find("ainda presente apos desinstalar (NSIS)")]
        linhas = [l.strip() for l in antes.splitlines() if l.strip()]
        laco = [l for l in linhas if l.startswith("while") or l.startswith("for")]
        self.assertTrue(laco, "a fase de desinstalacao NSIS nao tem laco de espera")
        condicao = laco[-1]
        self.assertIn(
            "bridge-whatsapp",
            condicao,
            "o laco de espera do uninstaller nao aguarda `bridge-whatsapp` sumir",
        )
        self.assertIn(
            "uninstall.exe",
            condicao,
            "o laco de espera nao aguarda o proprio uninstaller terminar",
        )
        self.assertIn(
            "garraia.exe",
            condicao,
            "o laco de espera nao aguarda `garraia.exe` sumir",
        )
        self.assertIn(
            "AddSeconds(",
            antes,
            "a espera do uninstaller nao tem teto explicito",
        )

    def test_uninstall_wait_covers_the_uninstall_registry_entry(self) -> None:
        """A espera tem de cobrir a entrada de desinstalacao, nao so o diretorio.

        Medido no run 51230783870 (job 158268979881, head a8601dc3): 2 s depois
        de `uninstall.exe /S` o diretorio inteiro ja nao existia (as tres
        assercoes de arquivo passaram), mas a chave
        `...\\Uninstall\\garraia-desktop` ainda estava no registro e a assercao
        reprovou como "entrada de desinstalacao orfa". O uninstaller do NSIS
        apaga o registro DEPOIS dos arquivos; julgar a chave no instante em que
        o diretorio some mede o meio da limpeza. O mesmo laco limitado tem de
        aguardar as entradas sumirem antes da assercao.
        """
        corpo = str(
            _step_containing("garraia-desktop-windows-x86_64-setup.exe").get("run") or ""
        )
        trecho = corpo[corpo.find('Fase "desinstalar (uninstall.exe') :]
        self.assertTrue(trecho, "nao achei a fase de desinstalacao NSIS")
        antes = trecho[: trecho.find("ainda presente apos desinstalar (NSIS)")]
        linhas = [l.strip() for l in antes.splitlines() if l.strip()]
        laco = [l for l in linhas if l.startswith("while") or l.startswith("for")]
        self.assertTrue(laco, "a fase de desinstalacao NSIS nao tem laco de espera")
        condicao = laco[-1]
        self.assertIn(
            "EntradasDesinstalacao",
            condicao,
            "o laco de espera do uninstaller nao aguarda a entrada de desinstalacao sumir",
        )
        self.assertIn(
            "HKCU:",
            antes,
            "a espera da entrada de desinstalacao nao procura em HKCU",
        )
        self.assertIn(
            "HKLM:",
            antes,
            "a espera da entrada de desinstalacao nao procura em HKLM",
        )

    def test_tem_teto_proprio_por_passo(self) -> None:
        # #2096 acrescentou ao job um segundo executor (o passo que emite a
        # evidencia do Setup). A regra que importa nao e "existe um passo", e
        # sim: cada passo que executa algo tem teto proprio, o passo do aceite
        # NSIS tem teto menor que o job, e a soma dos tetos cabe no teto do job
        # (senao um travamento morre sem log).
        executores = [
            s
            for s in _steps()
            if str(s.get("run") or "").strip()
            and not str(s.get("uses") or "").startswith("actions/")
        ]
        self.assertGreaterEqual(len(executores), 1, "o job NSIS precisa de passo de execucao")
        for passo in executores:
            self.assertGreater(
                int(passo.get("timeout-minutes") or 0),
                0,
                f"passo '{passo.get('name')}' sem teto proprio",
            )
        aceite = _step_containing("garraia-desktop-windows-x86_64-setup.exe")
        teto_passo = int(aceite.get("timeout-minutes") or 0)
        self.assertGreater(teto_passo, 0, "o passo NSIS nao tem teto proprio")
        teto_job = int(_job().get("timeout-minutes") or 0)
        soma = sum(int(s.get("timeout-minutes") or 0) for s in _steps())
        self.assertLess(
            soma,
            teto_job,
            "a soma dos tetos dos passos tem de caber no teto do job, "
            "senao um travamento morre sem log",
        )
        self.assertLess(teto_passo, teto_job)


if __name__ == "__main__":
    unittest.main()
