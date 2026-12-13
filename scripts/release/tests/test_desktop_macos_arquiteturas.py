"""#2095 (S12): DMG do Garra Setup precisa existir para Apple Silicon **e** Intel.

A matriz do contrato (`release-setup/matriz-v0.6.0.json`) e o portao
(`scripts/release/setup_gate.py`) ja exigem `dmg` para `macos/x86_64`, mas o
fonte da `main` so produz o alvo `darwin-arm64`: o runtime Node privado recusa
qualquer outra plataforma, o script do macOS aborta em host != arm64 e nenhum
job de CI builda o DMG Intel. O resultado e uma promessa impossivel de cumprir
e um `docs/installation.md` que anuncia `garraia-desktop-macos-x86_64.dmg` sem
nenhum job que o produza.

Estes testes fixam o comportamento exigido: alvo `darwin-x64` no runtime Node,
host Intel aceito pelo script do desktop (com o nome estavel do pacote exposto
por funcao testavel) e jobs Intel em PR e na release.
"""

from __future__ import annotations

import json
import os
import re
import subprocess
import tempfile
from pathlib import Path

import yaml

REPO = Path(__file__).resolve().parents[3]
MAP = REPO / "scripts" / "desktop" / "macos-arch-map.sh"
BUILD_MACOS = REPO / "scripts" / "build-desktop-macos.sh"
NODE_RUNTIME = REPO / "scripts" / "desktop" / "node-runtime" / "build-node-runtime.sh"
DESKTOP_YML = REPO / ".github" / "workflows" / "desktop.yml"
RELEASE_YML = REPO / ".github" / "workflows" / "release.yml"
MATRIZ = REPO / "release-setup" / "matriz-v0.6.0.json"


def _stubs(tmp: Path, host: str) -> tuple[Path, Path]:
    """PATH falso: rustc com o host pedido, cargo que so registra a chamada."""
    shim = tmp / "bin"
    shim.mkdir()
    rustc = shim / "rustc"
    rustc.write_text("#!/usr/bin/env bash\necho 'host: %s'\n" % host, encoding="utf-8")
    rustc.chmod(0o755)
    marker = tmp / "cargo-chamado"
    cargo = shim / "cargo"
    cargo.write_text(
        "#!/usr/bin/env bash\necho \"$@\" >> %s\nexit 3\n" % marker, encoding="utf-8"
    )
    cargo.chmod(0o755)
    gpg = shim / "gpg"
    gpg.write_text("#!/usr/bin/env bash\nexit 0\n", encoding="utf-8")
    gpg.chmod(0o755)
    brew = shim / "brew"
    brew.write_text("#!/usr/bin/env bash\nexit 0\n", encoding="utf-8")
    brew.chmod(0o755)
    return shim, marker


def _rodar_build_macos(host: str) -> tuple[int, str, bool]:
    with tempfile.TemporaryDirectory() as td:
        tmp = Path(td)
        shim, marker = _stubs(tmp, host)
        env = dict(os.environ)
        env["PATH"] = f"{shim}:{env.get('PATH', '')}"
        proc = subprocess.run(
            ["bash", str(BUILD_MACOS)],
            cwd=REPO,
            env=env,
            capture_output=True,
            text=True,
            timeout=120,
        )
        return proc.returncode, proc.stdout + proc.stderr, marker.exists()


# --------------------------------------------------------------------------
# 1. Runtime Node privado: o artefato darwin-x64 e oficial e tem o mesmo layout.
# --------------------------------------------------------------------------
def test_runtime_node_aceita_darwin_x64_e_layout_unix():
    # Comportamento real: a validacao de plataforma acontece ANTES do keys-dir;
    # se `darwin-x64` fosse invalido o erro seria "plataforma invalida".
    with tempfile.TemporaryDirectory() as td:
        proc = subprocess.run(
            [
                "bash",
                str(NODE_RUNTIME),
                "--platform",
                "darwin-x64",
                "--out",
                str(Path(td) / "out"),
                "--keys-dir",
                str(Path(td) / "sem-chaves"),
            ],
            cwd=REPO,
            capture_output=True,
            text=True,
            timeout=60,
        )
    saida = proc.stdout + proc.stderr
    assert "plataforma invalida" not in saida.lower(), saida
    assert "keys-dir nao existe" in saida, (
        "darwin-x64 nao chegou a validacao de keys-dir: " + saida
    )


def test_runtime_node_darwin_x64_usa_tarball_e_layout_node_bin_node():
    texto = NODE_RUNTIME.read_text(encoding="utf-8")
    bloco = re.search(r"case \"\$PLATFORM\" in(.*?)\nesac", texto, re.S)
    assert bloco, "case de plataforma do build-node-runtime.sh sumiu"
    corpo = bloco.group(1)
    trecho = re.search(r"darwin-x64\)(.*?);;", corpo, re.S)
    assert trecho, "build-node-runtime.sh nao mapeia darwin-x64"
    mapeamento = trecho.group(1)
    assert 'NODE_TAG="darwin-x64"' in mapeamento
    assert 'ARCHIVE_EXT="tar.gz"' in mapeamento
    assert 'OUT_NODE_REL="node/bin/node"' in mapeamento


# --------------------------------------------------------------------------
# 2. build-desktop-macos.sh: host Intel aceito, host desconhecido recusado.
# --------------------------------------------------------------------------
def test_host_intel_segue_para_o_build_em_vez_de_abortar():
    rc, saida, chamou_cargo = _rodar_build_macos("x86_64-apple-darwin")
    assert "so suporta arm64" not in saida, saida
    assert chamou_cargo, "o script abortou antes do cargo build em host x86_64: " + saida
    assert rc == 3, f"cargo stub deveria encerrar com 3; rc={rc}\n{saida}"


def test_host_apple_silicon_continua_aceito():
    rc, saida, chamou_cargo = _rodar_build_macos("aarch64-apple-darwin")
    assert "so suporta arm64" not in saida, saida
    assert chamou_cargo, saida
    assert rc == 3, saida


def test_host_desconhecido_recusa_antes_de_compilar():
    rc, saida, chamou_cargo = _rodar_build_macos("riscv64-apple-darwin")
    assert not chamou_cargo, "host desconhecido chegou ao cargo build: " + saida
    assert rc != 0
    assert "ERRO" in saida


def test_mapa_de_arquitetura_produz_alvo_do_runtime_e_nome_estavel():
    # Chamadas separadas para nao misturar falhas: valida uma por vez.
    def chamar(funcao: str, arch: str, esperado: str) -> None:
        p = subprocess.run(
            ["bash", "-c", f'source "{MAP}"; {funcao} "{arch}"'],
            capture_output=True,
            text=True,
        )
        assert p.returncode == 0, (funcao, arch, p.stderr)
        assert p.stdout.strip() == esperado, (funcao, arch, p.stdout)

    chamar("node_platform_for_arch", "arm64", "darwin-arm64")
    chamar("node_platform_for_arch", "aarch64", "darwin-arm64")
    chamar("node_platform_for_arch", "x86_64", "darwin-x64")
    chamar("stage_arch_for_host", "arm64", "aarch64")
    chamar("stage_arch_for_host", "aarch64", "aarch64")
    chamar("stage_arch_for_host", "x86_64", "x86_64")
    chamar("dmg_stage_name", "x86_64", "garraia-desktop-macos-x86_64.dmg")
    chamar("dmg_stage_name", "aarch64", "garraia-desktop-macos-aarch64.dmg")

    p = subprocess.run(
        ["bash", "-c", f'source "{MAP}"; node_platform_for_arch "riscv64"'],
        capture_output=True,
        text=True,
    )
    assert p.returncode != 0, "arquitetura desconhecida deveria falhar"


def test_script_estagia_dmg_com_nome_estavel():
    texto = BUILD_MACOS.read_text(encoding="utf-8")
    assert "macos-arch-map.sh" in texto, "o script nao usa o mapa testavel"
    assert 'dmg_stage_name "$stage_arch"' in texto, (
        "o DMG staged nao recebe o nome estavel garraia-desktop-macos-<arch>.dmg"
    )
    assert "garraia-desktop-macos-$arch.app.tar.gz" not in texto, (
        "o .app.tar.gz do updater ainda usa $arch cru em vez da arquitetura estavel"
    )


# --------------------------------------------------------------------------
# 3. PR: job Intel constroi e o smoke Intel monta o DMG em runner Intel.
# --------------------------------------------------------------------------
def _jobs(caminho: Path) -> dict:
    return yaml.safe_load(caminho.read_text(encoding="utf-8"))["jobs"]


def test_desktop_yml_constroi_dmg_intel_em_runner_intel():
    jobs = _jobs(DESKTOP_YML)
    intel = [
        (nome, job)
        for nome, job in jobs.items()
        if "macos-15-intel" in str(job.get("runs-on", ""))
        and "build-desktop-macos.sh" in str(job)
    ]
    assert intel, "desktop.yml nao tem job que builde o DMG Intel em runner Intel"
    nome, job = intel[0]
    texto = str(job)
    assert "upload-artifact" in texto, f"job {nome} nao publica artefato"
    assert job.get("continue-on-error") in (None, False)


def test_desktop_yml_smoke_intel_consome_o_artefato_intel():
    jobs = _jobs(DESKTOP_YML)
    smoke = [
        (nome, job)
        for nome, job in jobs.items()
        if "smoke" in nome and "macos-15-intel" in str(job.get("runs-on", ""))
    ]
    assert smoke, "nenhum smoke do macOS roda em runner Intel"
    nome, job = smoke[0]
    assert "hdiutil" in str(job), f"{nome} nao monta o DMG"
    assert "self-test" in str(job), f"{nome} nao roda o self-test do sidecar"
    assert job.get("continue-on-error") in (None, False)


def test_desktop_yml_smoke_intel_depende_do_build_certo():
    jobs = _jobs(DESKTOP_YML)
    builds = {
        n: j for n, j in jobs.items()
        if "build-desktop-macos.sh" in str(j) and "macos-15-intel" in str(j.get("runs-on"))
    }
    assert builds, "build Intel ausente"
    build_name = next(iter(builds))
    smoke = {
        n: j for n, j in jobs.items()
        if "smoke" in n and "macos-15-intel" in str(j.get("runs-on"))
    }
    assert smoke, "smoke Intel ausente"
    smoke_name, smoke_job = next(iter(smoke.items()))
    assert smoke_job.get("needs") == build_name, (
        f"{smoke_name} deveria depender de {build_name}, nao {smoke_job.get('needs')}"
    )


# --------------------------------------------------------------------------
# 4. Release: o DMG Intel e construido e publicado.
# --------------------------------------------------------------------------
def test_release_yml_builda_desktop_macos_intel():
    jobs = _jobs(RELEASE_YML)
    intel = [
        (n, j) for n, j in jobs.items()
        if "macos-15-intel" in str(j.get("runs-on"))
        and "build-desktop-macos.sh" in str(j)
    ]
    assert intel, "release.yml nao builda o desktop macOS Intel"
    nome, job = intel[0]
    assert job.get("continue-on-error") in (None, False)
    assert job.get("environment") == "release", (
        "o job Intel precisa do environment release (chave do updater)"
    )


def test_release_yml_publica_o_dmg_intel():
    texto = RELEASE_YML.read_text(encoding="utf-8")
    assert "garraia-desktop-macos-intel" in texto, (
        "release.yml nao copia o artefato Intel para release/"
    )
    # O release job precisa esperar o build Intel (best-effort no needs, fora do if).
    jobs = _jobs(RELEASE_YML)
    release = jobs["release"]
    assert "build-macos-intel-desktop" in release.get("needs", []), (
        "o job release nao lista o build Intel em needs"
    )
    assert "build-macos-intel-desktop" not in str(release.get("if", "")), (
        "o build Intel virou gate do release; o padrao dos irmaos e best-effort"
    )


# --------------------------------------------------------------------------
# 5. O manifesto reconhece os nomes estaveis dos dois DMGs (glue com #2096).
# --------------------------------------------------------------------------
def test_manifesto_classifica_dmg_das_duas_arquiteturas():
    import importlib.util
    import sys

    modulo = REPO / "scripts" / "release" / "setup_manifest.py"
    spec = importlib.util.spec_from_file_location("setup_manifest", modulo)
    assert spec and spec.loader
    mod = importlib.util.module_from_spec(spec)
    sys.modules["setup_manifest"] = mod
    spec.loader.exec_module(mod)
    assert mod.classificar("garraia-desktop-macos-x86_64.dmg") == (
        "macos", "x86_64", "dmg",
    )
    assert mod.classificar("garraia-desktop-macos-aarch64.dmg") == (
        "macos", "aarch64", "dmg",
    )


def test_matriz_exige_dmg_para_as_duas_arquiteturas_macos():
    dados = json.loads(MATRIZ.read_text(encoding="utf-8"))
    macos = {
        f["arquitetura"]: f["formatos"]
        for f in dados["formatos"]
        if f["plataforma"] == "macos"
    }
    assert set(macos) == {"aarch64", "x86_64"}
    assert all("dmg" in v for v in macos.values())
