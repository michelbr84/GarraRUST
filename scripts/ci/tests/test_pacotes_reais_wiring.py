"""Testes de ligacao das sondas reais de pacotes ao CI (#2094, S11).

As duas sondas de host do `garraia-desktop-core`
(`sonda_real_le_pacotes_deste_host`, `listagem_real_do_host_alimenta_o_preparo`)
sao `#[ignore]` de proposito — e um `#[ignore]` que nenhum workflow executa
equivale a teste inexistente: o caminho real do gerenciador de pacotes
(Apt/dnf no host) nunca era exercitado pelo CI.

Estes testes leem `.github/workflows/ci.yml` e reprovam quando o job que roda
sondas reais nao existe, deixou de citar os dois nomes, perdeu o `--ignored`
ou trocou o runner Linux por um que nao tem gerenciador declarado.
"""

from __future__ import annotations

from pathlib import Path

SCRIPT = Path(__file__).resolve()

SONDA_PACOTES = "sonda_real_le_pacotes_deste_host"
SONDA_LISTAGEM = "listagem_real_do_host_alimenta_o_preparo"


def _workflow() -> dict:
    import yaml

    caminho = SCRIPT.parents[3] / ".github" / "workflows" / "ci.yml"
    return yaml.safe_load(caminho.read_text(encoding="utf-8"))


def _texto_do_job(job: dict) -> str:
    """Serializa o job inteiro para procurar comandos e nomes de teste."""

    partes = [str(job.get("name", ""))]
    for passo in job.get("steps", []) or []:
        partes.append(str(passo.get("name", "")))
        partes.append(str(passo.get("run", "")))
        partes.append(str(passo.get("with", "")))
        partes.append(str(passo.get("env", "")))
    return "\n".join(partes)


def _jobs_com_sondas_reais() -> list[tuple[str, dict]]:
    jobs = _workflow().get("jobs", {})
    return [(jid, job) for jid, job in jobs.items() if SONDA_PACOTES in _texto_do_job(job)]


def test_ha_job_executando_as_duas_sondas_reais_de_pacotes() -> None:
    achados = _jobs_com_sondas_reais()
    assert achados, "nenhum job do CI executa as sondas reais de pacotes"
    sobrando = [(jid, job) for jid, job in achados if SONDA_LISTAGEM not in _texto_do_job(job)]
    assert not sobrando, f"job sem a sonda de listagem: {[jid for jid, _ in sobrando]}"


def test_job_das_sondas_roda_os_testes_ignorados_do_pacote() -> None:
    achados = _jobs_com_sondas_reais()
    assert achados, "nenhum job executa as sondas: as asserções abaixo seriam vazias"
    for jid, job in achados:
        texto = _texto_do_job(job)
        assert "garraia-desktop-core" in texto, f"{jid}: sonda de pacote de outro crate"
        vistas: set[str] = set()
        for passo in job.get("steps", []) or []:
            run = str(passo.get("run", ""))
            for nome in (SONDA_PACOTES, SONDA_LISTAGEM):
                if nome not in run:
                    continue
                vistas.add(nome)
                # O `--ignored` tem de estar no MESMO passo que invoca a sonda:
                # um `--ignored` no job inteiro deixaria o passo novo pular o
                # teste e sair verde por não ter rodado nada.
                assert "--ignored" in run, f"{jid}: passo de {nome} sem --ignored"
        faltando = {SONDA_PACOTES, SONDA_LISTAGEM} - vistas
        assert not faltando, f"{jid}: sondas sem passo de execução: {sorted(faltando)}"


def test_job_das_sondas_nao_puxa_o_chaveiro_real() -> None:
    achados = _jobs_com_sondas_reais()
    assert achados, "nenhum job executa as sondas"
    """O job de pacotes nao deve arrastar a sonda de cofre (outro backend/SO)."""

    for jid, job in achados:
        texto = _texto_do_job(job)
        assert "integracao_chaveiro_real" not in texto, (
            f"{jid}: sonda de cofre exige chaveiro do SO e nao pertence a este job"
        )


def test_job_das_sondas_roda_em_linux() -> None:
    achados = _jobs_com_sondas_reais()
    assert achados, "nenhum job executa as sondas"
    for jid, job in achados:
        runners = job.get("runs-on")
        if isinstance(runners, list):
            alvos = " ".join(str(r) for r in runners)
        else:
            alvos = str(runners)
        # `${{ matrix.os }}` só vale se a matriz for Linux de fato.
        matriz = (job.get("strategy") or {}).get("matrix") or {}
        valores = " ".join(str(v) for v in matriz.get("os", []))
        efetivo = valores if "matrix" in alvos else alvos
        assert "ubuntu" in efetivo, f"{jid}: sonda de gerenciador Linux em runner sem Apt: {efetivo}"
        assert "windows" not in efetivo and "macos" not in efetivo, (
            f"{jid}: sonda de pacotes Linux não roda em {efetivo}"
        )
