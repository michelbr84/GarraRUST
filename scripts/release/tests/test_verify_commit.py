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


# --- criterios proprios da release (decisao do proprietario, 2026-12-10) -----------------------

import io  # noqa: E402
from contextlib import redirect_stderr, redirect_stdout  # noqa: E402

import pytest  # noqa: E402

MAC = "Unit tests (macos-latest)"


def mac_run(conclusion="success", status="completed", id_=900):
    r = run(MAC, status=status, conclusion=conclusion)
    r["id"] = id_
    return r


@pytest.mark.parametrize("r,job,notas,esperado", [
    (None, None, [], "CONFIGURATION_FAILURE"),
    ({"status": "queued", "conclusion": None}, None, [], "PENDING"),
    ({"status": "in_progress", "conclusion": None}, None, [], "PENDING"),
    ({"status": "completed", "conclusion": "success"}, None, [], "PASS"),
    ({"status": "completed", "conclusion": "failure"}, None, [], "CODE_FAILURE"),
    ({"status": "completed", "conclusion": "timed_out"}, None, [], "CODE_FAILURE"),
    ({"status": "completed", "conclusion": "cancelled"}, {"runner_name": "", "steps": []},
     ["The job was not acquired by Runner of type hosted even after multiple attempts"], "INFRASTRUCTURE_UNAVAILABLE"),
    ({"status": "completed", "conclusion": "cancelled"}, {"runner_name": "", "steps": []}, [], "NOT_TESTED"),
    ({"status": "completed", "conclusion": "cancelled"}, {"runner_name": "GitHub Actions 7", "steps": [{"n": 1}]},
     ["The job was not acquired by Runner of type hosted even after multiple attempts"], "NOT_TESTED"),
    ({"status": "completed", "conclusion": "skipped"}, None, [], "CONFIGURATION_FAILURE"),
    ({"status": "completed", "conclusion": "neutral"}, None, [], "CONFIGURATION_FAILURE"),
])
def test_classes_do_macos_na_release(r, job, notas, esperado):
    assert vc.classify_macos(r, job, notas)[0] == esperado


def test_release_exige_os_proprios_checks_mesmo_que_a_branch_os_remova():
    exigidos = vc.release_required(["Format Check"])
    assert set(vc.RELEASE_CHECKS) <= set(exigidos)
    assert not set(vc.MACOS_CHECKS) & set(exigidos)  # macOS e classificado a parte, nunca so "passou"
    assert vc.release_required(["Format Check", MAC]) == exigidos


def test_veredito_da_release_por_classe_macos():
    ok = ("ok", [])
    todos = {n: ("PASS", "") for n in vc.MACOS_CHECKS}
    assert vc.release_verdict(ok, todos) == ("ok", [], "")
    sem_runner = {**todos, MAC: ("INFRASTRUCTURE_UNAVAILABLE", "x")}
    v, _, nota = vc.release_verdict(ok, sem_runner)
    assert v == "ok" and MAC in nota and "pending" in nota
    for classe in ("CODE_FAILURE", "CONFIGURATION_FAILURE", "NOT_TESTED"):
        v, itens, _ = vc.release_verdict(ok, {**todos, MAC: (classe, "x")})
        assert v == "fail" and classe in itens[0]
    assert vc.release_verdict(ok, {**todos, MAC: ("PENDING", "queued")})[0] == "wait"
    v, itens, _ = vc.release_verdict(("fail", ["Secret Scan (gitleaks): failure"]), todos)
    assert v == "fail" and itens[0].startswith("SECURITY_FAILURE")
    v, itens, _ = vc.release_verdict(("fail", ["Test (ubuntu-latest): failure"]), todos)
    assert itens[0].startswith("CODE_FAILURE")


class FakeApi:
    """API minima do GitHub para rodar o `main` da trava de ponta a ponta, sem rede."""

    def __init__(self, sha, regras, check_runs, jobs=None, anotacoes=None,
                 head=None, commits=None, tag_sha=None):
        self.sha, self.regras, self.check_runs = sha, regras, check_runs
        self.jobs, self.anotacoes = jobs or {}, anotacoes or {}
        self.head = head  # commit apontado pelo ref de branch (staging)
        self.commits = commits  # commits que existem no remoto; None = qualquer
        self.tag_sha = tag_sha  # commit apontado pela tag no push; None = self.sha

    def get(self, path):
        if path.startswith("/repos/o/r/git/ref/tags/"):
            return {"object": {"type": "commit", "sha": self.tag_sha or self.sha}}
        if path.startswith("/repos/o/r/git/ref/heads/"):
            if self.head is None:
                raise vc.urllib.error.HTTPError(path, 404, "Not Found", None, None)
            return {"object": {"type": "commit", "sha": self.head}}
        if path.startswith("/repos/o/r/commits/") and "/check-runs" not in path:
            sha = path.rsplit("/", 1)[1]
            if self.commits is not None and sha not in self.commits:
                raise vc.urllib.error.HTTPError(path, 404, "Not Found", None, None)
            return {"sha": sha}
        if path.startswith("/repos/o/r/compare/"):
            return {"status": "identical" if path.endswith("...main") else "diverged"}
        if path.startswith("/repos/o/r/rules/branches/"):
            return self.regras
        if path.startswith("/repos/o/r/actions/jobs/"):
            return self.jobs[int(path.rsplit("/", 1)[1])]
        raise AssertionError(path)

    def paged(self, path, chave=None):
        if path == "/repos/o/r/branches":
            return [{"name": "main"}]
        if path.endswith("/pulls"):
            return [{"number": 7, "merged_at": "x", "merge_commit_sha": self.sha, "base": {"ref": "main"},
                     "user": {"login": "dev"}}]
        if path.endswith("/reviews"):
            return []
        if path.endswith("/check-runs"):
            return self.check_runs
        if path.endswith("/annotations"):
            return [{"message": m} for m in self.anotacoes.get(int(path.split("/")[-2]), [])]
        raise AssertionError(path)


def rodar_trava(monkeypatch, tmp_path, check_runs, jobs=None, anotacoes=None):
    sha = "c" * 40
    monkeypatch.setattr(vc, "Api", lambda token: FakeApi(sha, REGRAS, check_runs, jobs, anotacoes))
    monkeypatch.setenv("GH_TOKEN", "fake")
    out = tmp_path / "out.txt"
    monkeypatch.setenv("GITHUB_OUTPUT", str(out))
    monkeypatch.delenv("GITHUB_STEP_SUMMARY", raising=False)
    err, sai = io.StringIO(), io.StringIO()
    with redirect_stderr(err), redirect_stdout(sai):
        rc = vc.main(["--repo", "o/r", "--sha", sha, "--ref", "refs/tags/v9.9.9", "--event", "push",
                      "--wait-minutes", "0", "--poll-seconds", "0"])
    return rc, err.getvalue(), out.read_text() if out.exists() else ""


def gerais_verdes():
    return [run(n) for n in dict.fromkeys(["Format Check", "Test (ubuntu-latest)", *vc.RELEASE_CHECKS])]


def macs(**por_nome):
    return [dict(run(n, conclusion=por_nome.get(n, "success")), id=900 + i) for i, n in enumerate(vc.MACOS_CHECKS)]


def test_falha_real_de_macos_nao_vira_release_sem_macos_nos_obrigatorios_da_branch(monkeypatch, tmp_path):
    """As regras da branch (REGRAS) NAO listam nenhum job macOS: mesmo assim a release recusa."""
    assert not any("macos" in c for c in vc.required_contexts(REGRAS))
    runs = gerais_verdes() + macs(**{MAC: "failure"})
    rc, err, out = rodar_trava(monkeypatch, tmp_path, runs)
    assert rc == 1 and "CODE_FAILURE" in err and MAC in err and "sha=" not in out


def test_tudo_aprovado_publica_sem_observacao(monkeypatch, tmp_path):
    rc, err, out = rodar_trava(monkeypatch, tmp_path, gerais_verdes() + macs())
    assert rc == 0 and "macos=PASS" in out and "macos_note=\n" in out


def test_falta_de_runner_comprovada_publica_com_observacao(monkeypatch, tmp_path):
    runs = gerais_verdes() + macs(**{MAC: "cancelled"})
    jid = next(r["id"] for r in runs if r["name"] == MAC)
    rc, err, out = rodar_trava(monkeypatch, tmp_path, runs, jobs={jid: {"runner_name": "", "steps": []}},
                               anotacoes={jid: ["The job was not acquired by Runner of type hosted"]})
    assert rc == 0 and "macos=INFRASTRUCTURE_UNAVAILABLE" in out and "runtime validation is pending" in out


def test_macos_cancelado_sem_prova_nao_publica(monkeypatch, tmp_path):
    runs = gerais_verdes() + macs(**{MAC: "cancelled"})
    jid = next(r["id"] for r in runs if r["name"] == MAC)
    rc, err, _ = rodar_trava(monkeypatch, tmp_path, runs, jobs={jid: {"runner_name": "", "steps": []}})
    assert rc == 1 and "NOT_TESTED" in err


def test_macos_ausente_nao_publica(monkeypatch, tmp_path):
    rc, err, _ = rodar_trava(monkeypatch, tmp_path, gerais_verdes())
    assert rc == 1 and "CONFIGURATION_FAILURE" in err


def test_macos_na_fila_espera_e_nao_publica_ao_fim_do_prazo(monkeypatch, tmp_path):
    runs = gerais_verdes() + [dict(r, status="queued", conclusion=None) if r["name"] == MAC else r for r in macs()]
    rc, err, _ = rodar_trava(monkeypatch, tmp_path, runs)
    assert rc == 1 and "PENDING" in err and "prazo esgotado" in err


def test_check_de_seguranca_reprovado_bloqueia_mesmo_fora_dos_obrigatorios_da_branch(monkeypatch, tmp_path):
    runs = [dict(r, conclusion="failure") if r["name"] == "Secret Scan (gitleaks)" else r for r in gerais_verdes()]
    rc, err, _ = rodar_trava(monkeypatch, tmp_path, runs + macs())
    assert rc == 1 and "SECURITY_FAILURE" in err and "gitleaks" in err


def test_reexecucao_aprovada_depois_da_falta_de_runner_vale_o_mais_recente(monkeypatch, tmp_path):
    antigo = dict(run(MAC, conclusion="cancelled", quando="2026-12-09T01:00:00Z"), id=1)
    novo = dict(run(MAC, conclusion="success", quando="2026-12-09T03:00:00Z"), id=2)
    outros = [r for r in macs() if r["name"] != MAC]
    rc, _, out = rodar_trava(monkeypatch, tmp_path, gerais_verdes() + outros + [antigo, novo])
    assert rc == 0 and "macos=PASS" in out


def test_release_yml_leva_a_observacao_macos_as_notas_e_nao_trava_por_build_macos():
    import yaml

    wf = yaml.safe_load((REPO / ".github" / "workflows" / "release.yml").read_text(encoding="utf-8"))
    trava = wf["jobs"]["verify-release-commit"]
    assert trava["permissions"].get("actions") == "read"  # runner e steps do job macOS cancelado
    assert "macos_note" in trava["outputs"] and "macos" in trava["outputs"]
    rel = wf["jobs"]["release"]
    passos = " ".join(str(p) for p in rel["steps"])
    assert "needs.verify-release-commit.outputs.macos_note" in passos
    # sem artefato macOS as demais plataformas saem: nenhum build macOS no `if:` do release
    assert "macos" not in str(rel["if"])
    dep = yaml.safe_load((REPO / ".github" / "workflows" / "deploy.yml").read_text(encoding="utf-8"))
    assert dep["jobs"]["verify-release-commit"]["permissions"].get("actions") == "read"


# --- staging por workflow_dispatch sem publish (#2413) -------------------------------------

def rodar_trava_dispatch(monkeypatch, tmp_path, check_runs=(), ref="refs/heads/release/v0.6.0",
                          publish="false", head=None, commits=None, tag_sha=None, regras=None):
    sha = "c" * 40
    api = FakeApi(sha, regras if regras is not None else REGRAS, list(check_runs),
                  head=head if head is not None else sha, commits=commits, tag_sha=tag_sha)
    monkeypatch.setattr(vc, "Api", lambda token: api)
    monkeypatch.setenv("GH_TOKEN", "fake")
    out = tmp_path / "out.txt"
    monkeypatch.setenv("GITHUB_OUTPUT", str(out))
    monkeypatch.delenv("GITHUB_STEP_SUMMARY", raising=False)
    err, sai = io.StringIO(), io.StringIO()
    with redirect_stderr(err), redirect_stdout(sai):
        rc = vc.main(["--repo", "o/r", "--sha", sha, "--ref", ref, "--event", "workflow_dispatch",
                      *([] if publish is None else ["--publish", publish]),
                      "--wait-minutes", "0", "--poll-seconds", "0"])
    return rc, err.getvalue(), out.read_text() if out.exists() else "", sai.getvalue()


def test_staging_sem_publish_aprova_o_commit_da_branch(monkeypatch, tmp_path):
    """Dispatch sem publish e staging: nada de tag; o commit da branch e construido."""
    rc, err, out, sai = rodar_trava_dispatch(monkeypatch, tmp_path)
    assert rc == 0, err
    assert "staging" in sai.lower()
    assert f"sha={'c' * 40}" in out and "macos=STAGING" in out


def test_staging_com_publish_recusa_a_publicacao_por_dispatch(monkeypatch, tmp_path):
    rc, err, out, _ = rodar_trava_dispatch(monkeypatch, tmp_path, publish="true")
    assert rc == 1 and "publish" in err and "sha=" not in out


def test_dispatch_sem_o_argumento_publish_continua_recusado(monkeypatch, tmp_path):
    """O `deploy.yml` usa a mesma trava e depois dela publica a imagem: nunca e staging."""
    monkeypatch.setenv("PUBLISH", "false")  # so o argumento explicito vale
    for publish in (None, "", "talvez"):
        rc, err, out, _ = rodar_trava_dispatch(monkeypatch, tmp_path, publish=publish)
        assert rc == 1 and "--publish" in err and "sha=" not in out, publish


def test_deploy_yml_nao_pede_staging():
    texto = (REPO / ".github" / "workflows" / "deploy.yml").read_text(encoding="utf-8")
    assert "verify_commit.py" in texto and "--publish" not in texto


def test_push_de_ref_que_nao_e_tag_v_continua_recusado(monkeypatch, capsys):
    monkeypatch.setattr(vc, "Api", lambda token: FakeApi("c" * 40, REGRAS, []))
    monkeypatch.setenv("GH_TOKEN", "fake")
    for ref in ("refs/heads/main", "refs/tags/nightly"):
        assert vc.main(["--repo", "o/r", "--sha", "c" * 40, "--ref", ref, "--event", "push"]) == 1
        assert "nao e uma tag v*" in capsys.readouterr().err


def test_staging_recusa_branch_que_nao_aponta_para_o_commit_dispatchado(monkeypatch, tmp_path):
    rc, err, _, _ = rodar_trava_dispatch(monkeypatch, tmp_path, head="d" * 40)
    assert rc == 1 and "branch" in err


def test_staging_recusa_commit_que_nao_existe_no_remoto(monkeypatch, tmp_path):
    rc, err, _, _ = rodar_trava_dispatch(monkeypatch, tmp_path, commits=set())
    assert rc == 1 and "remoto" in err


def test_staging_em_branch_de_release_exige_os_checks_obrigatorios(monkeypatch, tmp_path):
    """Staging a partir de main: os checks obrigatorios da branch precisam estar verdes."""
    obrigatorios = vc.required_contexts(REGRAS)
    verdes = [run(n) for n in obrigatorios]
    rc, err, out, _ = rodar_trava_dispatch(monkeypatch, tmp_path, verdes, ref="refs/heads/main")
    assert rc == 0 and "sha=" in out, err
    vermelho = [dict(r, conclusion="failure") if r["name"] == "Format Check" else r for r in verdes]
    rc, err, _, _ = rodar_trava_dispatch(monkeypatch, tmp_path, vermelho, ref="refs/heads/main")
    assert rc == 1 and "Format Check" in err


def test_push_de_tag_continua_exigindo_a_tag_no_commit(monkeypatch, tmp_path):
    """O caminho de publicacao nao regride: tag que aponta para outro commit recusa."""
    sha = "c" * 40
    api = FakeApi(sha, REGRAS, gerais_verdes() + macs(), head=sha, tag_sha="e" * 40)
    monkeypatch.setattr(vc, "Api", lambda token: api)
    monkeypatch.setenv("GH_TOKEN", "fake")
    monkeypatch.setenv("GITHUB_OUTPUT", str(tmp_path / "out.txt"))
    err, sai = io.StringIO(), io.StringIO()
    with redirect_stderr(err), redirect_stdout(sai):
        rc = vc.main(["--repo", "o/r", "--sha", sha, "--ref", "refs/tags/v9.9.9", "--event", "push",
                      "--wait-minutes", "0", "--poll-seconds", "0"])
    assert rc == 1 and "nao para o commit do run" in err.getvalue()


def test_release_yml_passa_o_publish_ao_portao():
    import yaml

    wf = yaml.safe_load((REPO / ".github" / "workflows" / "release.yml").read_text(encoding="utf-8"))
    trava = wf["jobs"]["verify-release-commit"]
    passo = next(p for p in trava["steps"] if "verify_commit.py" in str(p.get("run", "")))
    assert "--publish" in passo["run"]
    assert "PUBLISH" in passo.get("env", {})
