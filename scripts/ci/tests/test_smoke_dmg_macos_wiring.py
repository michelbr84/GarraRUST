"""Contrato do smoke real de DMG macOS (#2095, S12).

Antes desta sonda o CI só provava que o `.dmg` existia e tinha tamanho > 0:
nenhum job montava o disco, abria o `.app` ou conferia versão/arquitetura.
Um DMG corrompido, com `.app` de outro productName ou sem o sidecar `garraia`
passava verde. Estes testes reprovam quando o smoke some do workflow, roda
antes do build, perde a montagem somente-leitura ou deixa de conferir os
campos que sustentam o aceite (versão, arquitetura, sidecar, resources).
"""

from __future__ import annotations

import os
import re
import shutil
import subprocess
from pathlib import Path

SCRIPT = Path(__file__).resolve()
RAIZ = SCRIPT.parents[3]
SMOKE = RAIZ / "scripts" / "ci" / "smoke-dmg-macos.sh"
WORKFLOWS = RAIZ / ".github" / "workflows"

JOBS_DESKTOP = ("build-macos-bundles", "build-macos-intel-bundles")
JOBS_RELEASE = ("build-macos-desktop", "build-macos-intel-desktop")

CONVITE = "scripts/ci/smoke-dmg-macos.sh"


def _workflow(nome: str) -> dict:
    import yaml

    return yaml.safe_load((WORKFLOWS / nome).read_text(encoding="utf-8"))


def _indices(workflow: dict, job_id: str) -> tuple[int, int]:
    """(índice do passo que faz o build, índice do passo que roda o smoke)."""

    job = workflow.get("jobs", {}).get(job_id)
    assert job, f"{job_id}: job ausente do workflow"
    build = smoke = -1
    for i, passo in enumerate(job.get("steps", []) or []):
        run = str(passo.get("run", ""))
        if "build-desktop-macos.sh" in run:
            build = i
        if CONVITE in run:
            smoke = i
    return build, smoke


def test_o_script_do_smoke_existe_e_e_executavel() -> None:
    assert SMOKE.is_file(), f"smoke ausente: {SMOKE}"
    assert os.access(SMOKE, os.X_OK), "smoke de DMG sem bit de execução"


def test_jobs_de_pr_montam_o_dmg_depois_do_build() -> None:
    workflow = _workflow("desktop.yml")
    for job_id in JOBS_DESKTOP:
        build, smoke = _indices(workflow, job_id)
        assert build >= 0, f"{job_id}: passo de build do DMG sumiu"
        assert smoke > build, f"{job_id}: smoke precisa rodar DEPOIS do build"


def test_jobs_de_release_montam_o_dmg_depois_do_build() -> None:
    workflow = _workflow("release.yml")
    for job_id in JOBS_RELEASE:
        build, smoke = _indices(workflow, job_id)
        assert build >= 0, f"{job_id}: passo de build do DMG sumiu"
        assert smoke > build, f"{job_id}: smoke precisa rodar DEPOIS do build"


def test_desktop_yml_dispara_quando_o_smoke_muda() -> None:
    workflow = _workflow("desktop.yml")
    # `on:` é lido como True pelo YAML 1.1 — pega o primeiro gatilho por push/PR.
    gatilhos = workflow.get(True) or workflow.get("on") or {}
    paths = str(gatilhos)
    assert CONVITE in paths, "mudanca no smoke nao dispara o Desktop Installer"


def test_o_smoke_confere_conteudo_e_nao_so_tamanho() -> None:
    texto = SMOKE.read_text(encoding="utf-8")
    for marcador in (
        "hdiutil attach",
        "-readonly",
        "hdiutil detach",
        "CFBundleShortVersionString",
        "Contents/MacOS/garraia",
        "Contents/Resources/node/bin/node",
        "lipo -archs",
    ):
        assert marcador in texto, f"smoke nao confere {marcador!r}"


def test_contrato_de_ambiente_incompleto_fora_do_macos() -> None:
    """Sem hdiutil (Linux) o smoke tem de sair 2 — nunca 0 nem 1."""

    if shutil.which("hdiutil"):
        # em macOS o caminho real é exercitado pelo workflow
        return
    proc = subprocess.run(
        ["bash", str(SMOKE), "/naoexiste/garraia-desktop-macos-aarch64.dmg"],
        capture_output=True,
        text=True,
        timeout=60,
    )
    assert proc.returncode == 2, f"rc={proc.returncode} fora do contrato: {proc.stderr}"
    assert "hdiutil" in (proc.stdout + proc.stderr).lower()


def _confere_piso_no_smoke(texto: str) -> None:
    for marcador in (
        "LSMinimumSystemVersion",
        'bundle"]["macOS"]["minimumSystemVersion',
        "tauri.conf.json",
        "EXPECTED_MACOS_MIN",
    ):
        assert marcador in texto, f"smoke não confere {marcador!r}"
    assert (
        '[ "$piso" = "$esperado_piso" ]' in texto
    ), "smoke lê o piso mas não reprova quando diverge do tauri.conf"


def test_o_smoke_confere_o_piso_macos_do_artefato() -> None:
    """#2095: o Info.plist não pode sair com o default do Tauri (10.13).

    O Node embutido carrega só em macOS 13.5+ (medido no DMG da v0.5.5), então
    o smoke tem de comparar `LSMinimumSystemVersion` do `.app` montado com o
    valor declarado em `tauri.conf.json` — e reprovar quando diverge.
    """

    _confere_piso_no_smoke(SMOKE.read_text(encoding="utf-8"))


def test_mutante_sem_a_comparacao_do_piso_morre() -> None:
    """Retirar a comparação do piso reprova este contrato (mutante)."""

    texto = SMOKE.read_text(encoding="utf-8")
    mutante = texto.replace('[ "$piso" = "$esperado_piso" ]', '[ "$piso" = "$piso" ]')
    assert mutante != texto, "âncora da comparação do piso mudou: mutante não aplica"
    try:
        _confere_piso_no_smoke(mutante)
    except AssertionError as erro:
        assert "reprova quando diverge" in str(erro), f"mutante morreu por outro motivo: {erro}"
    else:
        raise AssertionError("mutante sem a comparação do piso passou no contrato")


def _confere_instalacao_no_smoke(texto: str) -> None:
    for marcador in (
        "Instalacao-limpa",
        "ditto",
        'unset NODE_PATH',
        "whatsapp",
        "self-test",
        "node_origin",
    ):
        assert marcador in texto, f"smoke não prova instalação: falta {marcador!r}"
    assert (
        '[ "$origem" = "privado" ]' in texto
    ), "smoke lê `node_origin` mas não reprova quando o sidecar usa Node do PATH"
    assert (
        '[ "$estado" = "ok" ]' in texto
    ), "smoke roda o self-test mas não reprova quando o sidecar instalado falha"


def test_o_smoke_executa_o_sidecar_da_copia_instalada() -> None:
    """#2095: montar o DMG só prova conteúdo; o produto é a cópia instalada.

    A decisão de 22/12 remove o teste em Mac físico, então o que o CI pode
    provar precisa ser provado: copiar o `.app` para fora do disco somente
    leitura (como o usuário faz ao arrastar do DMG), esconder todo Node global
    do PATH e rodar `garraia whatsapp self-test --json` da cópia instalada,
    exigindo `node_origin == privado` e `self_test == ok`.
    """

    _confere_instalacao_no_smoke(SMOKE.read_text(encoding="utf-8"))


def test_mutante_sem_a_exigencia_de_node_privado_morre() -> None:
    """Retirar a comparação de `node_origin` reprova este contrato (mutante)."""

    texto = SMOKE.read_text(encoding="utf-8")
    mutante = texto.replace('[ "$origem" = "privado" ]', '[ "$origem" = "$origem" ]')
    assert mutante != texto, "âncora da exigência de Node privado mudou: mutante não aplica"
    try:
        _confere_instalacao_no_smoke(mutante)
    except AssertionError as erro:
        assert "Node do PATH" in str(erro), f"mutante morreu por outro motivo: {erro}"
    else:
        raise AssertionError("mutante sem a exigência de Node privado passou no contrato")


def test_registro_da_assinatura_traz_o_valor_e_vale_no_sed_do_macos() -> None:
    """O log da assinatura tem de sair preenchido no runner macOS.

    `\\|` em regex basica e extensao GNU: no sed BSD a expressao nao casa e a
    linha some sem erro. O filtro e extraido do script e executado de verdade
    sobre uma saida de `codesign -dv`.
    """

    texto = SMOKE.read_text(encoding="utf-8")
    achado = re.search(r"codesign -dv [^|]*\|\s*sed (-\S+) '([^']+)'", texto)
    assert achado, "filtro da saida de `codesign -dv` sumiu do smoke"
    opcoes, expressao = achado.groups()
    assert "E" in opcoes, "use `sed -E`: alternancia em regex basica nao vale no BSD"
    assert "\\|" not in expressao, "`\\|` e extensao GNU, nao casa no sed do macOS"

    amostra = (
        "Identifier=org.garraia.desktop\n"
        "Signature=adhoc\n"
        "Authority=Developer ID Application: Exemplo\n"
        "TeamIdentifier=not set\n"
    )
    proc = subprocess.run(
        ["sed", opcoes, expressao],
        input=amostra,
        capture_output=True,
        text=True,
        timeout=60,
        check=True,
    )
    assert [linha.strip() for linha in proc.stdout.splitlines()] == [
        "Signature=adhoc",
        "Authority=Developer ID Application: Exemplo",
        "TeamIdentifier=not set",
    ]
