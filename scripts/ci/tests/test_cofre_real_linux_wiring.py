"""Ligacao do chaveiro real do SO no Linux ao CI (#2087, S04).

O teste `integracao_chaveiro_real_ida_e_volta` e `#[ignore]` de proposito e so
roda com `GARRA_COFRE_INTEGRACAO=1`. Ate esta fatia o job `cofre-real` o
executava apenas em Windows e macOS, com um comentario justificando a ausencia
do Linux ("o runner nao tem sessao D-Bus com o servico"). Resultado: a prova
real do backend Linux (Secret Service por D-Bus) nunca rodava em CI — um
`#[ignore]` sem executor equivale a teste inexistente, a mesma classe de lacuna
que o job `cofre-real` fechou para Windows/macOS.

Estes testes leem o workflow e o script chamado por ele e reprovam quando:

- o job `cofre-real-linux` desaparece ou deixa de chamar o script versionado;
- o script deixa de abrir uma sessao D-Bus PRIVADA (herdar
  `DBUS_SESSION_BUS_ADDRESS` apontaria para o chaveiro de quem roda);
- o script deixa de usar `XDG_DATA_HOME`/`XDG_RUNTIME_DIR` temporarios;
- o script perde `--ignored`/`GARRA_COFRE_INTEGRACAO=1` ou o gate que reprova
  quando o teste nao executa (`0 passed`/`ignored` continuaria verde);
- o job sai do agregado `regression-watch`.
"""

from __future__ import annotations

from pathlib import Path

SCRIPT = Path(__file__).resolve()
RAIZ = SCRIPT.parents[3]
WF = RAIZ / ".github" / "workflows" / "ci.yml"
SCRIPT_CI = RAIZ / "scripts" / "ci" / "cofre-real-linux.sh"

JOB = "cofre-real-linux"
TESTE_REAL = "integracao_chaveiro_real"


def _workflow() -> dict:
    import yaml

    return yaml.safe_load(WF.read_text(encoding="utf-8"))


def _job() -> dict:
    jobs = _workflow().get("jobs", {})
    assert JOB in jobs, f"job `{JOB}` ausente do CI: a prova Linux nao roda"
    return jobs[JOB]


def _texto_do_job(job: dict) -> str:
    partes = [str(job.get("name", ""))]
    for passo in job.get("steps", []) or []:
        partes.append(str(passo.get("name", "")))
        partes.append(str(passo.get("run", "")))
        partes.append(str(passo.get("with", "")))
        partes.append(str(passo.get("env", "")))
    return "\n".join(partes)


def test_job_linux_chama_o_script_versionado() -> None:
    texto = _texto_do_job(_job())
    assert "scripts/ci/cofre-real-linux.sh" in texto, "o job nao chama o script versionado"


def test_job_roda_em_runner_linux_com_chaveiro_instalavel() -> None:
    job = _job()
    runner = str(job.get("runs-on", ""))
    assert runner.startswith("ubuntu"), f"runner sem Secret Service declarado: {runner}"
    texto = _texto_do_job(job)
    assert "gnome-keyring" in texto, "o job nao instala o backend Secret Service"


def test_script_abre_sessao_privada_e_nao_herda_o_barramento_de_quem_roda() -> None:
    texto = SCRIPT_CI.read_text(encoding="utf-8")
    assert "dbus-run-session" in texto, "script sem barramento de sessao proprio"
    assert "GARRA_COFRE_SESSAO_PRIVADA" in texto, (
        "script sem marca explicita: um DBUS_SESSION_BUS_ADDRESS herdado usaria "
        "o chaveiro real de quem roda"
    )
    assert "mktemp -d" in texto, "script sem diretorios temporarios"
    for var in ("XDG_DATA_HOME", "XDG_RUNTIME_DIR"):
        assert var in texto, f"script sem {var}: o chaveiro cairia no do usuario"


def test_script_executa_o_teste_real_e_reprova_quando_ele_nao_roda() -> None:
    texto = SCRIPT_CI.read_text(encoding="utf-8")
    assert TESTE_REAL in texto, "script nao invoca o teste real do chaveiro"
    assert "--ignored" in texto, "sem --ignored o teste #[ignore] nao executa"
    assert "GARRA_COFRE_INTEGRACAO=1" in texto, "sem o guard o teste nao roda"
    # Um `--ignored` que nao casa o filtro sai 0 com `0 passed`; o script tem de
    # conferir o resultado, senao o job fica verde sem ter exercitado o cofre.
    assert "1 passed" in texto, "script nao confere que o teste executou"
    assert "0 ignored" in texto, "script nao reprova teste pulado como ignored"


def test_job_entra_no_agregado_de_regressao() -> None:
    jobs = _workflow().get("jobs", {})
    watch = jobs.get("regression-watch", {})
    needs = watch.get("needs", []) or []
    assert JOB in needs, f"`{JOB}` fora do needs de regression-watch"
