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


def run(nome, status="completed", conclusion="success", quando="2026-12-09T01:00:00Z", app=15368):
    return {"name": nome, "status": status, "conclusion": conclusion, "completed_at": quando, "started_at": quando,
            "app": {"id": app}}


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


def test_commit_status_nao_conta_nem_apaga_reprovacao():
    # Qualquer identidade com escrita cria um status com o nome de um check obrigatorio.
    forjado = [{"context": "Format Check", "state": "success", "updated_at": "2026-12-09T09:00:00Z"}]
    r = vc.latest_results([run("Format Check", conclusion="failure")], forjado)
    assert vc.evaluate(["Format Check"], r)[0] == "fail"
    r = vc.latest_results([], forjado)
    assert vc.evaluate(["Format Check"], r) == ("wait", ["Format Check: missing"])


def test_check_run_de_outro_app_nao_conta():
    runs = [run("Format Check", conclusion="failure"),
            run("Format Check", conclusion="success", quando="2026-12-09T09:00:00Z", app=999999)]
    assert vc.evaluate(["Format Check"], vc.latest_results(runs))[0] == "fail"
    assert vc.evaluate(["Format Check"], vc.latest_results([run("Format Check", app=999999)]))[0] == "wait"


def test_origem_fixada_na_regra_e_respeitada():
    regras = [{"type": "required_status_checks", "parameters": {"required_status_checks": [
        {"context": "Format Check", "integration_id": 15368}, {"context": "Externo", "integration_id": 4242},
        {"context": "Sem fixacao"}]}}]
    fontes = vc.required_sources(regras)
    assert fontes == {"Format Check": 15368, "Externo": 4242, "Sem fixacao": 15368}
    r = vc.latest_results([run("Externo", app=4242), run("Externo", conclusion="failure", app=15368,
                                                          quando="2026-12-09T09:00:00Z")], sources=fontes)
    assert r["Externo"] == ("completed", "success")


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


def test_so_push_de_tag_v_publica():
    assert vc.tag_problem("push", "refs/tags/v0.5.5") is None
    assert vc.tag_problem("push", "refs/tags/v0.5.5-rc1") is None
    for evento, ref in (("workflow_dispatch", "refs/heads/main"), ("workflow_dispatch", "refs/tags/v0.5.5"),
                        ("push", "refs/heads/main"), ("push", "refs/tags/x0.5.5"), ("", "")):
        assert vc.tag_problem(evento, ref) is not None, (evento, ref)


def test_aprovacoes_nao_contam_o_autor_e_seguem_o_ultimo_review():
    rv = lambda quem, estado, t: {"user": {"login": quem}, "state": estado, "submitted_at": t}
    reviews = [
        rv("autor", "APPROVED", "1"),
        rv("ana", "APPROVED", "1"),
        rv("ana", "COMMENTED", "2"),
        rv("bia", "APPROVED", "1"),
        rv("bia", "CHANGES_REQUESTED", "3"),
        rv("caio", "CHANGES_REQUESTED", "1"),
        rv("caio", "APPROVED", "4"),
        rv("davi", "APPROVED", "1"),
        rv("davi", "DISMISSED", "2"),
    ]
    assert vc.approvers(reviews, "autor") == ["ana", "caio"]
    assert vc.required_approvals(REGRAS) == 0
    regras = [dict(r) for r in REGRAS]
    regras[2] = {"type": "pull_request", "parameters": {"required_approving_review_count": 1}}
    assert vc.required_approvals(regras) == 1
    assert vc.required_approvals([]) == 0


def test_o_commit_tem_de_ser_o_merge_de_um_pr_na_branch():
    pr = {"number": 7, "merged_at": "x", "merge_commit_sha": "abc", "base": {"ref": "maint/v0.5"}}
    assert vc.merged_pr_for([pr], "abc", "maint/v0.5") is pr
    assert vc.merged_pr_for([pr], "abc", "main") is None
    assert vc.merged_pr_for([pr], "def", "maint/v0.5") is None
    assert vc.merged_pr_for([dict(pr, merged_at=None)], "abc", "maint/v0.5") is None
    assert vc.merged_pr_for([], "abc", "main") is None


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
    # Quem publica: espera a aprovacao do environment `release`, confere que o
    # commit e o aprovado pela trava e confere os checksums antes de subir.
    rel = jobs["release"]
    assert rel.get("environment") == "release"
    texto = " ".join(str(p.get("run", "")) for p in rel["steps"])
    assert "needs.verify-release-commit.outputs.sha" in str(rel) or "APPROVED_SHA" in texto
    assert "sha256sum -c" in texto


def test_deploy_yml_tambem_passa_pela_trava():
    import yaml

    wf = yaml.safe_load((REPO / ".github" / "workflows" / "deploy.yml").read_text(encoding="utf-8"))
    jobs = wf["jobs"]
    assert "verify-release-commit" in jobs
    for nome, job in jobs.items():
        if nome == "verify-release-commit":
            continue
        needs = job.get("needs") or []
        needs = [needs] if isinstance(needs, str) else needs
        assert "verify-release-commit" in needs, nome
        assert job.get("environment") == "release", nome
