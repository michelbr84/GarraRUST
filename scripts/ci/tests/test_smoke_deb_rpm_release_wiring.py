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
- o job `release` deixa de exigir os dois smokes (falha vira publicacao).
"""

from __future__ import annotations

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


def test_release_exige_os_dois_smokes_antes_de_publicar() -> None:
    release = _workflow().get("jobs", {}).get("release", {})
    assert release, "job `release` ausente do release.yml"
    needs = release.get("needs", [])
    needs = [needs] if isinstance(needs, str) else list(needs)
    if_release = str(release.get("if", ""))
    for nome in JOBS:
        assert nome in needs, f"release sem `{nome}` em `needs`: falha nao bloqueia a publicacao"
        assert f"needs.{nome}.result == 'success'" in if_release, (
            f"release nao exige `{nome}` com sucesso na condicao de publicacao"
        )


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
