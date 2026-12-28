"""Ligação do gerador de evidências do Setup no workflow de release (#2096, S13).

`setup_evidence.py` só vale como fonte da evidência se a release 0.6.0 de fato
o executar sobre os relatórios reais, depois de encenar os artefatos e antes do
manifesto — que consome `release-setup/evidencias-<versao>.json`. Nada que não
rode no workflow impede a publicação: o manifesto leria um arquivo ausente.

Estes testes leem o próprio `.github/workflows/release.yml` (o arquivo que o
GitHub executa) e reprovam quando o passo some, quando ele não aponta para o
mesmo caminho que o manifesto consome, quando troca a ordem (antes do staging
ou depois do manifesto) ou quando engole a falha com `|| true`.
"""

from __future__ import annotations

import re
import unittest
from pathlib import Path

import yaml

REPO_ROOT = Path(__file__).resolve().parents[3]
WORKFLOW = REPO_ROOT / ".github" / "workflows" / "release.yml"
GERADOR = "scripts/release/setup_evidence.py"
STAGING = "scripts/release/stage_setup_artifacts.py"
MANIFESTO = "scripts/release/setup_manifest.py"


def _passos() -> list[dict]:
    dados = yaml.safe_load(WORKFLOW.read_text(encoding="utf-8"))
    release = (dados.get("jobs") or {}).get("release") or {}
    return list(release.get("steps") or [])


def _script(step: dict) -> str:
    return str(step.get("run") or "")


class LigacaoDoGeradorDeEvidencias(unittest.TestCase):
    def test_gerador_roda_no_job_de_publicacao(self):
        scripts = [_script(s) for s in _passos()]
        self.assertTrue(
            any(GERADOR in s for s in scripts),
            f"release.yml nao executa {GERADOR} no job de publicacao",
        )

    def test_gerador_e_um_unico_passo(self):
        passos = [s for s in _passos() if GERADOR in _script(s)]
        self.assertEqual(len(passos), 1, "o gerador deve aparecer em um unico passo")
        self.assertFalse(
            any(str(s.get("continue-on-error") or "").lower() == "true" for s in passos),
            "o gerador nao pode ser tolerante a falha: evidencia ausente tem de reprovar",
        )
        corpo = _script(passos[0])
        self.assertNotIn("|| true", corpo, "falha do gerador nao pode ser engolida")

    def test_gerador_recebe_entradas_do_corte(self):
        passos = [s for s in _passos() if GERADOR in _script(s)]
        self.assertEqual(len(passos), 1, "o gerador deve aparecer em um unico passo")
        corpo = _script(passos[0])
        self.assertIn("--relatorios", corpo)
        self.assertIn("--commit \"${COMMIT_SHA}\"", corpo)
        self.assertIn("release-setup/matriz-v0.6.0.json", corpo)
        # Os hashes sao medidos do staging encenado, nunca de `release/` misto.
        self.assertIn("--artefatos release-setup/artefatos", corpo)
        self.assertIn("--saida \"release-setup/evidencias-${VERSION}.json\"", corpo)

    def test_saida_do_gerador_e_a_entrada_do_manifesto(self):
        passos = _passos()
        corpo_gerador = "".join(_script(s) for s in passos if GERADOR in _script(s))
        corpo_manifesto = "".join(
            _script(s) for s in passos if MANIFESTO in _script(s)
        )
        self.assertIn(
            '--evidencias "release-setup/evidencias-${VERSION}.json"', corpo_manifesto
        )
        self.assertIn('--saida "release-setup/evidencias-${VERSION}.json"', corpo_gerador)

    def test_ordem_staging_gerador_manifesto(self):
        passos = _passos()

        def indices(agulha: str) -> list[int]:
            return [i for i, s in enumerate(passos) if agulha in _script(s)]

        staging = indices(STAGING)
        gerador = indices(GERADOR)
        manifesto = indices(MANIFESTO)
        self.assertEqual(len(staging), 1, "esperado um unico passo de staging")
        self.assertEqual(len(gerador), 1, "esperado um unico passo do gerador")
        self.assertEqual(len(manifesto), 1, "esperado um unico passo do manifesto")
        self.assertLess(staging[0], gerador[0], "gerador roda depois do staging")
        self.assertLess(gerador[0], manifesto[0], "gerador roda antes do manifesto")

    def test_gerador_restrito_a_serie_06(self):
        passos = [s for s in _passos() if GERADOR in _script(s)]
        self.assertEqual(len(passos), 1, "o gerador deve aparecer em um unico passo")
        corpo = _script(passos[0])
        # A guarda real e o literal do compare de versao (`sort -V`), nao a
        # mencao "0.6.0" no comentario/echo: trocar o piso por outro valor
        # faria a serie antiga rodar o gerador sem o teste perceber.
        piso = re.search(
            r"printf '%s\\n([0-9][0-9.]*)\\n' \"\$VERSION\" \| sort -V \| head -1",
            corpo,
        )
        self.assertIsNotNone(piso, "passo do gerador sem compare de versao (sort -V)")
        self.assertEqual(piso.group(1), "0.6.0", "o piso da serie tem de ser 0.6.0")
        self.assertIn("exit 0", corpo, "a serie antiga sai sem gerar evidencias")


class LigacaoDosRelatoriosDoSetup(unittest.TestCase):
    """O relatorio de evidencia carrega o commit TESTADO, que e o proprio
    commit do checkout do tag na release. Nenhum commit pode conter o seu
    proprio SHA, entao um diretorio versionado no commit do tag nunca
    satisfaz `--commit $SHA`: `_validar_evidencias` recusa toda entrada. Os
    relatorios vivos precisam vir de um ref dedicado, fora do commit do tag,
    antes do gerador — e a busca nao pode mover o commit da release."""

    REF = "evidencias/setup"
    DESTINO = "relatorios-do-setup"

    def _busca(self) -> list[dict]:
        return [
            s
            for s in _passos()
            if "git fetch" in _script(s) and self.REF in _script(s)
        ]

    def test_relatorios_vem_de_ref_dedicado(self):
        passos = self._busca()
        self.assertEqual(
            len(passos),
            1,
            f"release.yml nao busca os relatorios do Setup do ref '{self.REF}'",
        )
        self.assertFalse(
            any(str(s.get("continue-on-error") or "").lower() == "true" for s in passos),
            "busca dos relatorios nao pode ser tolerante a falha",
        )
        corpo = _script(passos[0])
        self.assertNotIn("|| true", corpo, "falha da busca nao pode ser engolida")
        self.assertIn(self.DESTINO, corpo, "a busca precisa de destino proprio")
        self.assertIn("git restore", corpo, "a busca deve extrair o diretorio do ref")

    def test_ordem_busca_gerador(self):
        passos = _passos()
        busca = [
            i
            for i, s in enumerate(passos)
            if "git fetch" in _script(s) and self.REF in _script(s)
        ]
        gerador = [i for i, s in enumerate(passos) if GERADOR in _script(s)]
        self.assertEqual(len(busca), 1, "esperado um unico passo de busca")
        self.assertEqual(len(gerador), 1, "esperado um unico passo do gerador")
        self.assertLess(busca[0], gerador[0], "a busca roda antes do gerador")

    def test_gerador_le_o_diretorio_buscado(self):
        corpo = "".join(_script(s) for s in _passos() if GERADOR in _script(s))
        self.assertIn(
            f'--relatorios "{self.DESTINO}/v${{VERSION}}"',
            corpo,
            "o gerador tem de ler o diretorio que a busca preencheu, por versao",
        )
        self.assertNotIn(
            "--relatorios evidencias-brutos",
            corpo,
            "o diretorio versionado no commit do tag nao pode conter o proprio SHA",
        )

    def test_busca_restrita_a_serie_06(self):
        passos = self._busca()
        self.assertEqual(len(passos), 1, "esperado um unico passo de busca")
        corpo = _script(passos[0])
        piso = re.search(
            r"printf '%s\\n([0-9][0-9.]*)\\n' \"\$VERSION\" \| sort -V \| head -1",
            corpo,
        )
        self.assertIsNotNone(piso, "passo de busca sem compare de versao (sort -V)")
        self.assertEqual(piso.group(1), "0.6.0", "o piso da serie tem de ser 0.6.0")
        self.assertIn("exit 0", corpo, "a serie antiga sai sem buscar relatorios")

    def test_busca_nao_move_o_commit_da_release(self):
        passos = self._busca()
        self.assertEqual(len(passos), 1, "esperado um unico passo de busca")
        corpo = _script(passos[0])
        for proibido in ("git commit", "git push", "git reset", "git checkout"):
            self.assertNotIn(
                proibido,
                corpo,
                f"a busca nao pode movimentar o commit da release ({proibido})",
            )


class LigacaoDasEvidenciasDoDesktop(unittest.TestCase):
    """Quem executa o teste de aceite tem de emitir o relatorio real (#2096, S13).

    O portao exige, por plataforma, `instalacao-limpa` e `atualizacao` amarradas
    ao SHA do candidato. Os jobs `smoke-windows-nsis`, `update-windows` e
    `update-macos` de `desktop.yml` executam exatamente esses caminhos; sem um
    passo que chame `setup_evidence_report.py` depois do teste, nenhum relatorio
    nasce e o portao reprova por ausencia — que foi o estado antes desta
    ligacao. Emitir `success` antes de o teste passar seria a unica coisa
    inaceitavel: o emissor roda depois do passo de aceite e nunca engole falha.
    """

    DESKTOP = REPO_ROOT / ".github" / "workflows" / "desktop.yml"
    EMISSOR = "scripts/release/setup_evidence_report.py"
    STAGING = "scripts/release/stage_setup_artifacts.py"

    def _passos(self, job: str) -> list[dict]:
        dados = yaml.safe_load(self.DESKTOP.read_text(encoding="utf-8"))
        return list(((dados.get("jobs") or {}).get(job) or {}).get("steps") or [])

    def _job_com_emissor(self, marca: str) -> str:
        dados = yaml.safe_load(self.DESKTOP.read_text(encoding="utf-8"))
        jobs = dados.get("jobs") or {}
        achados = [
            nome
            for nome, job in jobs.items()
            if marca in "".join(str(s.get("run") or "") for s in job.get("steps") or [])
        ]
        self.assertEqual(
            len(achados), 1, f"esperado um unico job com '{marca}' (achei {achados})"
        )
        return achados[0]

    def test_windows_emite_instalacao_limpa_e_atualizacao(self):
        # O emissor existe em mais de um job; windows tem DOIS jobs que provam
        # formatos distintos: `smoke-windows` instala o .msi e
        # `smoke-windows-nsis` instala o .exe e faz o upgrade da release
        # publicada. Cada fonte cita só o pacote que ela executou — o gerador
        # soma as fontes do mesmo run (#2424), como o portao exige para
        # `msi` + `exe-nsis` na evidência `windows/instalacao-limpa`.
        dados = yaml.safe_load(self.DESKTOP.read_text(encoding="utf-8"))
        jobs = dados["jobs"]
        com_windows = [
            nome
            for nome, job in jobs.items()
            if "--plataforma windows" in "".join(
                str(s.get("run") or "") for s in job.get("steps") or []
            )
        ]
        self.assertEqual(
            sorted(com_windows),
            ["smoke-windows", "smoke-windows-nsis"],
            "o MSI e o NSIS provam windows por jobs distintos",
        )
        passos = self._passos("smoke-windows-nsis")
        emissor = "".join(str(s.get("run") or "") for s in passos)
        self.assertIn(STAGING, emissor, "os hashes saem do staging, nunca de bundles/")
        self.assertIn("--plataforma windows", emissor)
        self.assertIn("windows-$tipo.json", emissor)
        self.assertIn('@("instalacao-limpa", "atualizacao")', emissor, "os dois tipos por plataforma")
        self.assertIn('--commit "${{ github.sha }}"', emissor, "evidencia amarrada ao SHA")
        self.assertIn("--execucao real", emissor)
        self.assertNotIn("|| true", emissor, "falha do emissor nao pode ser engolida")
        self.assertFalse(
            any(
                str(s.get("continue-on-error") or "").lower() == "true" for s in passos
            ),
            "o emissor nao pode ser tolerante a falha",
        )
        # O emissor vem depois do passo que instala/atualiza: `success` antes do
        # teste seria evidencia inventada.
        aceite = next(
            i for i, s in enumerate(passos) if "bundles/garraia-desktop-windows-x86_64-setup.exe" in str(s.get("run") or "")
        )
        emite = next(
            i for i, s in enumerate(passos) if self.EMISSOR in str(s.get("run") or "")
        )
        self.assertGreater(emite, aceite, "relatorio tem de vir depois do teste real")

    def test_smoke_windows_cita_so_o_msi(self):
        # A evidencia `windows/instalacao-limpa` promete `exe-nsis` E `msi`.
        # O NSIS prova o .exe no `smoke-windows-nsis`; sem esta fonte o .msi
        # nunca é citado e o portao reprova `EVIDENCIA_FORMATO_AUSENTE` mesmo
        # com o MSI instalado limpo. A fonte aqui cita SÓ o .msi: pacote
        # reivindicado por duas fontes reprova por ambiguidade.
        passos = self._passos("smoke-windows")
        emissor = next(
            (
                str(s.get("run") or "")
                for s in passos
                if "windows-msi.json" in str(s.get("run") or "")
            ),
            "",
        )
        self.assertTrue(emissor, "smoke-windows precisa emitir a fonte do .msi")
        self.assertIn(self.EMISSOR, emissor)
        self.assertIn(STAGING, emissor, "os hashes saem do staging, nunca de bundles/")
        self.assertIn("--tipo instalacao-limpa", emissor)
        self.assertIn("--plataforma windows", emissor)
        self.assertIn('--commit "${{ github.sha }}"', emissor)
        self.assertIn("--execucao real", emissor)
        self.assertIn("--artefato $msiStaged.Name", emissor, "cita o .msi encenado")
        self.assertIn("-Filter \"*.msi\"", emissor, "o pacote vem do staging, por extensao")
        self.assertNotIn("*-setup.exe", emissor, "esta fonte não cita o pacote do outro job")
        self.assertNotIn("|| true", emissor, "falha do emissor nao pode ser engolida")
        self.assertFalse(
            any(
                str(s.get("continue-on-error") or "").lower() == "true"
                for s in passos
            ),
            "smoke-windows: passos não podem ser tolerantes a falha",
        )
        # Sem checkout os scripts do emissor não existem no runner.
        self.assertTrue(
            any("actions/checkout" in str(s.get("uses") or "") for s in passos),
            "smoke-windows precisa de checkout para ter os scripts do emissor",
        )
        # Depois do passo que instala o MSI — `success` antes seria inventado.
        aceite = next(
            i
            for i, s in enumerate(passos)
            if "SMOKE WINDOWS OK" in str(s.get("run") or "")
        )
        emite = next(
            i
            for i, s in enumerate(passos)
            if "windows-msi.json" in str(s.get("run") or "")
        )
        self.assertGreater(emite, aceite, "relatorio tem de vir depois do teste real")

    def test_windows_prova_upgrade_real_antes_da_evidencia(self):
        # `atualizacao` só pode ser afirmada se o job REALMENTE atualizou. O
        # smoke já instala limpo e faz um upgrade de v0.5.3; este passo mede o
        # salto desde a ESTÁVEL publicada (v0.5.6) e troca pelo pacote do run
        # (/S), conferindo a versão registrada contra o pacote — não basta
        # citar um tipo.
        passos = self._passos("smoke-windows-nsis")
        upgrade = [
            s for s in passos if "releases/download/v0.5.6/" in str(s.get("run") or "")
        ]
        self.assertEqual(
            len(upgrade), 1, "um passo instala a release publicada e atualiza para o pacote do run"
        )
        corpo = str(upgrade[0].get("run") or "")
        self.assertIn("garraia-desktop-windows-x86_64-setup.exe", corpo)
        self.assertRegex(corpo, r"Invoke-Bounded \$old\s+@\('/S'\)", "instala a publicada em /S")
        self.assertRegex(corpo, r"Invoke-Bounded \$new\s+@\('/S'\)", "troca pelo pacote do run")
        self.assertIn(
            "VersionInfo.ProductVersion", corpo, "confere a versao registrada contra o pacote"
        )
        self.assertIn("smoke-marker.txt", corpo, "a sessao do usuario tem de sobreviver")
        # O job chega aqui com o pacote do run ja instalado: o ponto de partida
        # tem de ser medido entre as duas instalacoes.
        partida = corpo.find('-ne "0.5.6"')
        self.assertGreater(partida, corpo.index("Invoke-Bounded $old"), "confere que o v0.5.6 ficou instalado")
        self.assertLess(partida, corpo.index("Invoke-Bounded $new"), "antes de atualizar")
        emite = next(
            i for i, s in enumerate(passos) if self.EMISSOR in str(s.get("run") or "")
        )
        indice_upgrade = passos.index(upgrade[0])
        self.assertGreater(emite, indice_upgrade, "a evidencia vem depois do upgrade real")

    def test_macos_emite_atualizacao(self):
        passos = self._passos("update-macos")
        emissor = next(
            (str(s.get("run") or "") for s in passos if self.EMISSOR in str(s.get("run") or "")),
            "",
        )
        self.assertTrue(emissor, "update-macos precisa emitir a evidencia")
        self.assertIn(self.EMISSOR, emissor)
        self.assertIn("--plataforma macos", emissor)
        self.assertIn("--tipo atualizacao", emissor)
        self.assertIn('--commit "${{ github.sha }}"', emissor)
        self.assertNotIn("|| true", emissor, "falha do emissor nao pode ser engolida")

    def test_macos_emite_instalacao_limpa(self):
        # #2096/S13 exige instalacao-limpa E atualizacao por plataforma. O
        # smoke do DMG monta o pacote num runner virgem e copia o .app para um
        # caminho novo — e a instalacao limpa do macOS; update-macos cobre a
        # atualizacao. Sem o emissor aqui o portao reprova macos por ausencia
        # de instalacao-limpa mesmo com o smoke verde.
        com_macos = [
            nome
            for nome, job in (yaml.safe_load(self.DESKTOP.read_text(encoding="utf-8"))["jobs"]).items()
            if '--tipo instalacao-limpa --plataforma macos' in "".join(
                str(s.get("run") or "") for s in job.get("steps") or []
            )
        ]
        # A matriz promete macos aarch64 E x86_64; o gerador soma as fontes
        # distintas do mesmo alvo (#2424), e o portao reprova a arquitetura sem
        # pacote testado. Cada smoke do DMG emite o seu: arm64 em `smoke-macos`,
        # Intel em `smoke-macos-intel`.
        self.assertEqual(
            sorted(com_macos),
            ["smoke-macos", "smoke-macos-intel"],
            "cada arquitetura do DMG prova a propria instalacao limpa",
        )
        passos = self._passos("smoke-macos")
        emissor = next(
            (str(s.get("run") or "") for s in passos if self.EMISSOR in str(s.get("run") or "")),
            "",
        )
        self.assertTrue(emissor, "smoke-macos precisa emitir a evidencia")
        self.assertIn(STAGING, emissor, "os hashes saem do staging, nunca de bundles/")
        self.assertIn("--tipo instalacao-limpa", emissor)
        self.assertIn("--plataforma macos", emissor)
        self.assertIn('--commit "${{ github.sha }}"', emissor)
        self.assertIn("--execucao real", emissor)
        self.assertNotIn("|| true", emissor, "falha do emissor nao pode ser engolida")
        self.assertFalse(
            any(str(s.get("continue-on-error") or "").lower() == "true" for s in passos),
            "o emissor nao pode ser tolerante a falha",
        )
        # Depois do passo que monta/copia/self-test do .app — nunca antes.
        aceite = next(
            i
            for i, s in enumerate(passos)
            if "SMOKE MACOS OK" in str(s.get("run") or "")
        )
        emite = next(
            i for i, s in enumerate(passos) if self.EMISSOR in str(s.get("run") or "")
        )
        self.assertGreater(emite, aceite, "relatorio tem de vir depois do smoke real")

    def test_macos_intel_emite_instalacao_limpa(self):
        # O gate exige pacote testado por arquitetura: o DMG arm64 provado em
        # `smoke-macos` nao prova o x86_64. `smoke-macos-intel` monta e executa
        # o DMG Intel num runner Intel; aqui o resultado real vira relatorio
        # amarrado ao SHA, como o do arm64.
        passos = self._passos("smoke-macos-intel")
        emissores = [
            str(s.get("run") or "") for s in passos if self.EMISSOR in str(s.get("run") or "")
        ]
        self.assertEqual(len(emissores), 1, "smoke-macos-intel precisa de um unico emissor")
        emissor = emissores[0]
        self.assertIn(STAGING, emissor, "os hashes saem do staging, nunca de bundles/")
        self.assertIn("--tipo instalacao-limpa", emissor)
        self.assertIn("--plataforma macos", emissor)
        self.assertIn("macos-intel-instalacao-limpa.json", emissor)
        self.assertIn('--commit "${{ github.sha }}"', emissor, "evidencia amarrada ao SHA")
        self.assertIn("--execucao real", emissor)
        self.assertNotIn("|| true", emissor, "falha do emissor nao pode ser engolida")
        self.assertFalse(
            any(str(s.get("continue-on-error") or "").lower() == "true" for s in passos),
            "o emissor nao pode ser tolerante a falha",
        )
        # Checkout antes: sem os scripts do repo no runner o emissor nem existe.
        checklist = next(
            i for i, s in enumerate(passos) if str(s.get("uses") or "").startswith("actions/checkout@")
        )
        self.assertLess(checklist, 3, "checkout tem de ser um dos primeiros passos")
        aceite = next(
            i for i, s in enumerate(passos) if "SMOKE MACOS INTEL OK" in str(s.get("run") or "")
        )
        emite = next(i for i, s in enumerate(passos) if self.EMISSOR in str(s.get("run") or ""))
        self.assertGreater(emite, aceite, "relatorio tem de vir depois do smoke real")


class LigacaoDasEvidenciasLinux(unittest.TestCase):
    """O linux promete tres formatos graficos e nenhum job emitia relatorio.

    `smoke-linux` extrai e EXECUTA .deb, AppImage e .rpm num runner virgem — e a
    instalacao-limpa do linux; `update-linux` troca um .deb publicado (v0.4.9)
    pelo deste run — a atualizacao. Sem esses dois relatorios o portao reprova
    linux por ausencia (`EVIDENCIA_FORMATO_AUSENTE` para appimage/deb/rpm), que
    era o estado antes desta ligacao.
    """

    DESKTOP = REPO_ROOT / ".github" / "workflows" / "desktop.yml"
    EMISSOR = "scripts/release/setup_evidence_report.py"
    STAGING = "scripts/release/stage_setup_artifacts.py"

    def _jobs(self) -> dict:
        return yaml.safe_load(self.DESKTOP.read_text(encoding="utf-8"))["jobs"]

    def _passos(self, job: str) -> list[dict]:
        return list((self._jobs().get(job) or {}).get("steps") or [])

    def _emissor(self, job: str) -> tuple[int, str]:
        passos = self._passos(job)
        achados = [
            (i, str(s.get("run") or ""))
            for i, s in enumerate(passos)
            if self.EMISSOR in str(s.get("run") or "")
        ]
        self.assertEqual(len(achados), 1, f"{job} precisa de um unico passo emissor")
        return achados[0]

    def test_somente_smoke_linux_e_update_linux_provam_linux(self):
        com_linux = [
            nome
            for nome, job in self._jobs().items()
            if "--plataforma linux" in "".join(
                str(s.get("run") or "") for s in job.get("steps") or []
            )
        ]
        self.assertEqual(sorted(com_linux), ["smoke-linux", "update-linux"])

    def test_smoke_linux_cita_os_tres_formatos(self):
        indice, emissor = self._emissor("smoke-linux")
        self.assertIn(STAGING, emissor, "os hashes saem do staging, nunca de bundles/")
        self.assertIn("--tipo instalacao-limpa", emissor)
        self.assertIn("--plataforma linux", emissor)
        self.assertIn("linux-instalacao-limpa.json", emissor)
        self.assertIn('--commit "${{ github.sha }}"', emissor)
        self.assertIn("--execucao real", emissor)
        self.assertNotIn("|| true", emissor, "falha do emissor nao pode ser engolida")
        # Um --artefato por formato prometido: a matriz pede appimage, deb e rpm.
        laço = re.search(r"for extensao in ([^\n;]+);", emissor)
        self.assertIsNotNone(laço, "o passo precisa encenar cada formato prometido")
        formatos_encenados = laço.group(1) if laço else ""
        for extensao in ("deb", "AppImage", "rpm"):
            self.assertIn(extensao, formatos_encenados, f"formato {extensao} fora da evidencia")
        self.assertIn("--artefato", emissor)
        # Depois do passo que executa os tres pacotes.
        aceite = next(
            i
            for i, s in enumerate(self._passos("smoke-linux"))
            if "SMOKE LINUX OK" in str(s.get("run") or "")
        )
        self.assertGreater(indice, aceite, "relatorio tem de vir depois do teste real")

    def test_update_linux_emite_atualizacao_do_deb(self):
        indice, emissor = self._emissor("update-linux")
        self.assertIn("--tipo atualizacao", emissor)
        self.assertIn("--plataforma linux", emissor)
        self.assertIn('--commit "${{ github.sha }}"', emissor)
        self.assertIn(STAGING, emissor)
        self.assertNotIn("|| true", emissor)
        passos = self._passos("update-linux")
        # Sem checkout o emissor (e o staging) nem existem no runner.
        self.assertTrue(
            any(
                "actions/checkout" in str(s.get("uses") or "") for s in passos
            ),
            "update-linux precisa de checkout para ter os scripts do emissor",
        )
        aceite = next(
            i
            for i, s in enumerate(passos)
            if "UPDATE OK" in str(s.get("run") or "")
        )
        self.assertGreater(indice, aceite, "a evidencia vem depois do upgrade real")

    def test_relatorios_linux_saem_do_runner(self):
        # O relatorio nasce num runner descartavel: sem upload depois do
        # emissor ele some com o job e o portao segue sem evidencia linux.
        nomes = []
        for job, arquivo in (
            ("smoke-linux", "linux-instalacao-limpa.json"),
            ("update-linux", "linux-atualizacao.json"),
        ):
            with self.subTest(job=job):
                indice, _ = self._emissor(job)
                uploads = [
                    s.get("with") or {}
                    for s in self._passos(job)[indice + 1 :]
                    if "actions/upload-artifact" in str(s.get("uses") or "")
                    and str((s.get("with") or {}).get("path") or "").endswith(arquivo)
                ]
                self.assertEqual(len(uploads), 1, f"{job}: {arquivo} sem upload")
                self.assertEqual(uploads[0].get("if-no-files-found"), "error")
                nomes.append(uploads[0].get("name"))
        # Nome repetido no mesmo run faz o segundo upload falhar.
        self.assertEqual(len(set(nomes)), 2)

    def test_emissores_linux_nao_toleram_falha(self):
        for job in ("smoke-linux", "update-linux"):
            passos = self._passos(job)
            emissores = [
                s for s in passos if self.EMISSOR in str(s.get("run") or "")
            ]
            self.assertFalse(
                any(
                    str(s.get("continue-on-error") or "").lower() == "true"
                    for s in emissores
                ),
                f"{job}: o emissor nao pode ser tolerante a falha",
            )


if __name__ == "__main__":
    unittest.main()
