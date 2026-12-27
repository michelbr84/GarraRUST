"""Ligacao do `.deb`/`.rpm` do desktop publicado ao gerenciador real (#2094, S11).

O `desktop.yml` roda `smoke-deb-dpkg.sh` e `smoke-rpm-dnf.sh` sobre os bundles da
PR: instalam pelo `apt`/`dnf` num conteiner descartavel, conferem dono e
integridade, provam que o pacote grafico substitui o pacote da CLI ja publicado
e que a remocao preserva `~/.garraia`. Mas esses scripts vivem SO no
`desktop.yml`: o `release.yml` constroi o `.deb`/`.rpm` do desktop no job
`build-linux-desktop`, confere que existem e os publica — nenhum passo do
release instala os pacotes que vao para o ar. Um `.deb`/`.rpm` quebrado so no
build da tag (dependencia que mudou, arquivo que saiu do pacote, `.desktop` que
deixou de pertencer ao pacote) passa verde ate o usuario instalar.

Estes testes leem o `release.yml` e reprovam quando:

- os jobs de instalacao real do `.deb`/`.rpm` do release somem;
- algum deles deixa de depender de `build-linux-desktop` ou chama o script
  versionado;
- o job deixa de baixar o artefato `garraia-desktop-linux` (o pacote que vai ser
  publicado, nao o da PR) ou o pacote da CLI publicado com SHA-256 conferido;
- o job deixa de rodar num conteiner descartavel com `apt`/`dnf`;
- o job `release` publica um pacote que os smokes reprovaram, ou passa a travar
  quando o build best-effort do desktop nem gerou pacote.
"""

from __future__ import annotations

import re
from pathlib import Path

SCRIPT = Path(__file__).resolve()
RAIZ = SCRIPT.parents[3]
WF = RAIZ / ".github" / "workflows" / "release.yml"

JOBS = {
    "smoke-deb-dpkg-release": {
        "script": "scripts/ci/smoke-deb-dpkg.sh",
        "cli": "garraia-linux-x86_64.deb",
        "imagem": "ubuntu:",
    },
    "smoke-rpm-dnf-release": {
        "script": "scripts/ci/smoke-rpm-dnf.sh",
        "cli": "garraia-linux-x86_64.rpm",
        "imagem": "fedora:",
    },
}


def _workflow() -> dict:
    import yaml

    return yaml.safe_load(WF.read_text(encoding="utf-8"))


def _job(nome: str) -> dict:
    jobs = _workflow().get("jobs", {})
    assert nome in jobs, f"job `{nome}` ausente do release.yml: o pacote publicado nao e instalado"
    return jobs[nome]


def _texto_do_job(job: dict) -> str:
    partes = [str(job.get("name", ""))]
    for passo in job.get("steps", []) or []:
        partes.append(str(passo.get("name", "")))
        partes.append(str(passo.get("run", "")))
        if isinstance(passo.get("with"), dict):
            partes.extend(f"{k}: {v}" for k, v in passo["with"].items())
        else:
            partes.append(str(passo.get("with", "")))
        partes.append(str(passo.get("env", "")))
    return "\n".join(partes)


def test_jobs_existem_dependem_do_build_e_chamam_o_script_versionado() -> None:
    for nome, cfg in JOBS.items():
        job = _job(nome)
        needs = job.get("needs", [])
        needs = [needs] if isinstance(needs, str) else list(needs)
        assert "build-linux-desktop" in needs, (
            f"{nome}: sem o build do desktop como dependencia ({needs!r})"
        )
        assert cfg["script"] in _texto_do_job(job), (
            f"{nome}: o job nao chama o script versionado {cfg['script']}"
        )


def _artefatos_baixados(job: dict) -> list[str]:
    nomes = []
    for passo in job.get("steps", []) or []:
        with_ = passo.get("with")
        if isinstance(with_, dict):
            nome = with_.get("name")
            if isinstance(nome, str):
                nomes.append(nome)
    return nomes


def test_job_baixa_o_pacote_do_release_e_o_da_cli_publicado_com_sha() -> None:
    for nome, cfg in JOBS.items():
        job = _job(nome)
        texto = _texto_do_job(job)
        assert "garraia-desktop-linux" in _artefatos_baixados(job), (
            f"{nome}: o artefato tem de ser o `garraia-desktop-linux` do release, "
            "nao o bundle da PR"
        )
        assert cfg["cli"] in texto, f"{nome}: sem o pacote da CLI publicado nao ha troca"
        assert "sha256sum -c" in texto, (
            f"{nome}: sem conferir o SHA-256 o insumo da troca nao e confiavel"
        )
        assert "releases/download/v0.5.5" in texto, (
            f"{nome}: a troca tem de partir de uma release publicada e fixa, nao de 'latest'"
        )


def test_job_roda_num_conteiner_descartavel_da_distro_certa() -> None:
    for nome, cfg in JOBS.items():
        texto = _texto_do_job(_job(nome))
        assert "docker run --rm" in texto, (
            f"{nome}: a instalacao real nao pode mexer no runner do CI"
        )
        assert cfg["imagem"] in texto, (
            f"{nome}: o conteiner tem de ser uma distro com {cfg['imagem'][:-1]}"
        )


def _publica(
    if_release: str, evento: str = "push", publish: bool = False, **resultados: str
) -> bool:
    """Avalia o `if` do job `release` com os resultados dados (o resto e success)."""

    def valor(m: re.Match[str]) -> str:
        return repr(resultados.get(m.group(1).replace("-", "_"), "success"))

    expr = re.sub(r"needs\.([\w-]+)\.result", valor, if_release)
    expr = expr.replace("github.event_name", repr(evento)).replace("inputs.publish", repr(publish))
    expr = expr.replace("always()", "True").replace("&&", " and ").replace("||", " or ")
    # Fonte fechada: o `if` do proprio release.yml, ja sem chamadas.
    return bool(eval(" ".join(expr.split()), {"__builtins__": {}}))  # noqa: S307


def test_release_exige_os_dois_smokes_antes_de_publicar() -> None:
    release = _workflow().get("jobs", {}).get("release", {})
    assert release, "job `release` ausente do release.yml"
    needs = release.get("needs", [])
    needs = [needs] if isinstance(needs, str) else list(needs)
    if_release = str(release.get("if", ""))
    assert _publica(if_release), "com tudo verde a release tem de publicar"
    for nome in JOBS:
        assert nome in needs, f"release sem `{nome}` em `needs`: falha nao bloqueia a publicacao"
        for ruim in ("failure", "cancelled", "skipped"):
            assert not _publica(if_release, **{nome.replace("-", "_"): ruim}), (
                f"release publica com `{nome}` = {ruim}: o pacote saiu e nao foi provado"
            )


def test_build_do_desktop_que_falha_nao_segura_a_release() -> None:
    """Best-effort do build (docs/releasing.md): sem pacote nao ha o que instalar."""
    if_release = str(_workflow()["jobs"]["release"]["if"])
    for ruim in ("failure", "cancelled"):
        assert _publica(
            if_release,
            build_linux_desktop=ruim,
            smoke_deb_dpkg_release="skipped",
            smoke_rpm_dnf_release="skipped",
        ), f"build do desktop = {ruim} travou a release da CLI"
        assert not _publica(
            if_release, build_linux_desktop=ruim, build_linux_x86_64="failure"
        ), "o binario Linux da CLI continua obrigatorio"


def test_staging_sem_publish_nao_roda_o_job_de_publicacao() -> None:
    """#2413: dispatch sem `publish` constroi, mas o job que publica nao roda."""
    if_release = str(_workflow()["jobs"]["release"]["if"])
    assert not _publica(if_release, evento="workflow_dispatch"), "staging chegou ao job release"
    assert _publica(if_release, evento="push"), "o push de tag tem de publicar"


def test_artefato_do_desktop_do_release_e_o_mesmo_que_o_smoke_baixa() -> None:
    jobs = _workflow().get("jobs", {})
    build = jobs.get("build-linux-desktop", {})
    nomes = [
        passo.get("with", {}).get("name")
        for passo in (build.get("steps", []) or [])
        if isinstance(passo.get("with"), dict)
    ]
    assert "garraia-desktop-linux" in nomes, (
        "o build do desktop do release nao publica o artefato `garraia-desktop-linux`"
    )
