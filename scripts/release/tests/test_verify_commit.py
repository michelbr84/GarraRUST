"""Testes da trava de release (`scripts/release/verify_commit.py`). Puros: sem rede."""

from __future__ import annotations

import importlib.util
import sys
from pathlib import Path

MODULE_PATH = Path(__file__).resolve().parents[1] / "verify_commit.py"
_spec = importlib.util.spec_from_file_location("verify_commit", MODULE_PATH)
assert _spec and _spec.loader
vc = importlib.util.module_from_spec(_spec)
sys.modules["verify_commit"] = vc
_spec.loader.exec_module(vc)

REPO = Path(__file__).resolve().parents[3]

REGRAS = [
    {"type": "deletion"},
    {"type": "non_fast_forward"},
    {"type": "pull_request", "parameters": {"required_approving_review_count": 0}},
    {
        "type": "required_status_checks",
        "parameters": {"required_status_checks": [{"context": "Format Check"}, {"context": "Test (ubuntu-latest)"}]},
    },
]


def test_so_main_e_maint_sao_origem_de_release():
    assert vc.is_release_branch("main")
    assert vc.is_release_branch("maint/v0.5")
    for nome in ("release/v0.5.5", "security/v0.5.5", "mainline", "feat/maint/x", "maint"):
        assert not vc.is_release_branch(nome), nome


def test_branch_sem_alguma_protecao_nao_serve():
    assert vc.rules_problem(REGRAS) is None
    for falta in ("deletion", "non_fast_forward", "pull_request", "required_status_checks"):
        regras = [r for r in REGRAS if r["type"] != falta]
        assert falta in (vc.rules_problem(regras) or ""), falta
    sem_checks = [r for r in REGRAS if r["type"] != "required_status_checks"] + [
        {"type": "required_status_checks", "parameters": {"required_status_checks": []}}
    ]
    assert vc.rules_problem(sem_checks) == "nenhum check obrigatorio"
    assert vc.rules_problem([]) is not None


def test_checks_obrigatorios_vem_das_regras_sem_repeticao():
    regras = REGRAS + [
        {"type": "required_status_checks", "parameters": {"required_status_checks": [{"context": "Format Check"}, {"context": "Analyze (rust)"}]}}
    ]
    assert vc.required_contexts(regras) == ["Format Check", "Test (ubuntu-latest)", "Analyze (rust)"]


def run(nome, status="completed", conclusion="success", quando="2026-12-09T01:00:00Z"):
    return {"name": nome, "status": status, "conclusion": conclusion, "completed_at": quando, "started_at": quando}


def test_vale_o_resultado_mais_recente_de_cada_check():
    runs = [
        run("Format Check", conclusion="failure", quando="2026-12-09T01:00:00Z"),
        run("Format Check", conclusion="success", quando="2026-12-09T02:00:00Z"),
        run("Test (ubuntu-latest)", conclusion="success", quando="2026-12-09T03:00:00Z"),
        run("Test (ubuntu-latest)", status="in_progress", conclusion=None, quando="2026-12-09T04:00:00Z"),
    ]
    r = vc.latest_results(runs, [])
    assert r["Format Check"] == ("completed", "success")
    assert r["Test (ubuntu-latest)"] == ("in_progress", None)


def test_status_antigo_tambem_conta():
    r = vc.latest_results([], [{"context": "legacy", "state": "pending", "updated_at": "1"}])
    assert r["legacy"] == ("in_progress", None)
    r = vc.latest_results([], [{"context": "legacy", "state": "failure", "updated_at": "1"}])
    assert vc.evaluate(["legacy"], r)[0] == "fail"


def test_veredito():
    obrig = ["Format Check", "Test (ubuntu-latest)"]
    ok = vc.latest_results([run("Format Check"), run("Test (ubuntu-latest)", conclusion="skipped")], [])
    assert vc.evaluate(obrig, ok) == ("ok", [])
    falha = vc.latest_results([run("Format Check", conclusion="failure"), run("Test (ubuntu-latest)", status="in_progress", conclusion=None)], [])
    assert vc.evaluate(obrig, falha)[0] == "fail", "falha reprova na hora, mesmo com outro check rodando"
    falta = vc.latest_results([run("Format Check")], [])
    veredito, itens = vc.evaluate(obrig, falta)
    assert veredito == "wait" and itens == ["Test (ubuntu-latest): missing"]
    for ruim in ("cancelled", "timed_out", "action_required", "stale", None):
        r = vc.latest_results([run("Format Check", conclusion=ruim), run("Test (ubuntu-latest)")], [])
        assert vc.evaluate(obrig, r)[0] == "fail", ruim


def test_release_yml_depende_da_trava_em_todo_job():
    import yaml

    wf = yaml.safe_load((REPO / ".github" / "workflows" / "release.yml").read_text(encoding="utf-8"))
    jobs = wf["jobs"]
    assert "verify-release-commit" in jobs
    trava = jobs["verify-release-commit"]
    passos = " ".join(str(p.get("run", "")) for p in trava["steps"])
    assert "scripts/release/verify_commit.py" in passos

    def depende(nome, vistos=()):
        needs = jobs[nome].get("needs") or []
        needs = [needs] if isinstance(needs, str) else needs
        return "verify-release-commit" in needs or any(depende(n, vistos + (nome,)) for n in needs if n not in vistos)

    for nome in jobs:
        if nome != "verify-release-commit":
            assert depende(nome), f"{nome} roda sem a trava"
    # Jobs com `always()` rodam mesmo com dependencia reprovada: eles precisam
    # exigir o sucesso da trava explicitamente.
    for nome, job in jobs.items():
        cond = str(job.get("if", ""))
        if "always()" in cond:
            assert "needs.verify-release-commit.result == 'success'" in cond, nome
