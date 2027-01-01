"""Testes do gate de disponibilidade de infraestrutura (macOS gate).

A logica do gate vive inline em .github/workflows/ci-infra-gate.yml (fora do
alcance de um PR de agente). Estes testes extraem o script do workflow e o
rodam contra uma API do GitHub falsa, local, cobrindo as classes da politica
(docs/ci/disponibilidade-de-infraestrutura.md).
"""

from __future__ import annotations

import json
import re
import subprocess
import sys
import textwrap
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, urlparse

import pytest

WORKFLOW = Path(__file__).resolve().parents[3] / ".github" / "workflows" / "ci-infra-gate.yml"
REPO = "dono/repo"
NOT_ACQUIRED = "The job was not acquired by Runner of type hosted even after multiple attempts"
SHA = "a" * 40


def gate_script() -> str:
    text = WORKFLOW.read_text(encoding="utf-8")
    m = re.search(r"python3 -I - <<'PY'\n(.*?)\n\s*PY\n", text, re.S)
    assert m, "script inline do gate nao encontrado no workflow"
    return textwrap.dedent(m.group(1))


def job(id_, name, conclusion="success", status="completed", macos=True, ran=True):
    return {
        "id": id_, "name": name, "status": status, "conclusion": conclusion,
        "labels": ["macos-latest"] if macos else ["ubuntu-latest"],
        "runner_id": 7 if ran else 0, "runner_name": "GitHub Actions 7" if ran else "",
        "steps": [{"name": "x"}] if ran else [], "html_url": f"https://x/job/{id_}",
    }


def infra_job(id_, name, macos=True):
    return job(id_, name, conclusion="cancelled", macos=macos, ran=False)


class Fake:
    def __init__(self):
        self.runs: dict[int, dict] = {}
        self.jobs: dict[int, list] = {}
        self.ann: dict[int, list] = {}
        self.checks: list[dict] = []
        self.comments: dict[int, list] = {}
        self.open_prs: list[dict] = []
        # head atual de um PR; sem entrada aqui, o PR segue no commit do run
        self.pr_heads: dict[int, str] = {}
        self.commit_prs: list[dict] = []
        self.pr_status = 200
        self.branch_heads: dict[str, list[str]] = {"main": []}
        # historico linear por branch, do mais antigo ao topo (compare e branches/<b>)
        self.history: dict[str, list[str]] = {}
        self.all_jobs: dict[int, list] = {}
        self.writes: list[tuple[str, str, object]] = []
        self.rerun_status = 201
        self.next_id = 1000

    def run(self, id_, jobs, attempt=1, status="completed", sha=SHA, pr=7, conclusion=None,
            event="pull_request", branch="feature/x", created=None, updated=None):
        created = created or f"2026-12-09T00:00:{id_ % 60:02d}Z"
        self.runs[id_] = {"id": id_, "head_sha": sha, "status": status, "run_attempt": attempt,
                          "conclusion": conclusion, "event": event, "head_branch": branch,
                          "path": ".github/workflows/ci.yml", "created_at": created,
                          "updated_at": updated or created,
                          "html_url": f"https://x/run/{id_}",
                          "pull_requests": [{"number": pr}] if pr else []}
        self.jobs[id_] = jobs
        for j in jobs:
            if j["conclusion"] == "cancelled" and not j["runner_id"]:
                self.ann.setdefault(j["id"], [NOT_ACQUIRED])

    def push_run(self, id_, sha, jobs=(), conclusion="cancelled", created="2026-12-09T22:09:36Z",
                 updated=None, branch="main", status="completed", attempt=1):
        """Run do CI de push numa branch protegida (sem PR)."""
        self.run(id_, list(jobs), sha=sha, pr=None, conclusion=conclusion, event="push", branch=branch,
                 created=created, updated=updated, status=status, attempt=attempt)

    def compare(self, base, head):
        for h in self.history.values():
            if base in h and head in h:
                i, j = h.index(base), h.index(head)
                if j > i:
                    return {"status": "ahead", "ahead_by": j - i, "behind_by": 0}
                if j == i:
                    return {"status": "identical", "ahead_by": 0, "behind_by": 0}
                return {"status": "behind", "ahead_by": 0, "behind_by": i - j}
        return {"status": "diverged", "ahead_by": 1, "behind_by": 1}

    def handle(self, method, url, body):
        u = urlparse(url)
        p, q = u.path, parse_qs(u.query)
        pre = f"/repos/{REPO}"
        if method != "GET":
            self.writes.append((method, p, body))
        if method == "GET" and (m := re.fullmatch(pre + r"/actions/runs/(\d+)", p)):
            return 200, self.runs[int(m[1])]
        if method == "GET" and (m := re.fullmatch(pre + r"/actions/runs/(\d+)/jobs", p)):
            rid = int(m[1])
            if q.get("filter") == ["all"]:
                return 200, {"jobs": self.all_jobs.get(rid, self.jobs[rid])}
            return 200, {"jobs": self.jobs[rid]}
        if method == "GET" and (m := re.fullmatch(pre + r"/check-runs/(\d+)/annotations", p)):
            return 200, [{"message": a} for a in self.ann.get(int(m[1]), [])]
        if method == "GET" and p == pre + "/actions/workflows/ci.yml/runs":
            runs = list(self.runs.values())
            if "head_sha" in q:
                runs = [r for r in runs if r["head_sha"] == q["head_sha"][0]]
            if "branch" in q:
                runs = [r for r in runs if r["head_branch"] == q["branch"][0]]
            if "event" in q:
                runs = [r for r in runs if r["event"] == q["event"][0]]
            if "created" in q:
                assert q["created"][0].startswith(">=")
                runs = [r for r in runs if r["created_at"] >= q["created"][0][2:]]
            return 200, {"workflow_runs": runs}
        if method == "GET" and (m := re.fullmatch(pre + r"/branches/(.+)", p)):
            h = self.history.get(m[1].replace("%2F", "/"))
            return (200, {"commit": {"sha": h[-1]}}) if h else (404, {"message": "Branch not found"})
        if method == "GET" and (m := re.fullmatch(pre + r"/compare/(\w+)\.\.\.(\w+)", p)):
            return 200, self.compare(m[1], m[2])
        if method == "GET" and (m := re.fullmatch(pre + r"/commits/(\w+)/check-runs", p)):
            assert q["check_name"] == ["macOS gate"] and q["app_id"] == ["15368"]
            return 200, {"check_runs": [c for c in self.checks if c["head_sha"] == m[1]]}
        if method == "POST" and p == pre + "/check-runs":
            self.next_id += 1
            c = dict(body, id=self.next_id, app={"id": 15368}, conclusion=body.get("conclusion"))
            self.checks.append(c)
            return 201, c
        if method == "PATCH" and (m := re.fullmatch(pre + r"/check-runs/(\d+)", p)):
            c = next(c for c in self.checks if c["id"] == int(m[1]))
            c.update(body)
            if body.get("status") != "completed":
                c["conclusion"] = None
            return 200, c
        if method == "POST" and re.fullmatch(pre + r"/actions/(runs/\d+/rerun-failed-jobs|jobs/\d+/rerun)", p):
            return self.rerun_status, None
        if method == "GET" and (m := re.fullmatch(pre + r"/commits/(\w+)/pulls", p)):
            return 200, self.commit_prs
        if method == "GET" and (m := re.fullmatch(pre + r"/pulls/(\d+)", p)):
            if self.pr_status != 200:
                return self.pr_status, {"message": "indisponivel"}
            return 200, {"number": int(m[1]), "head": {"sha": self.pr_heads.get(int(m[1]), SHA)}}
        if method == "GET" and (m := re.fullmatch(pre + r"/issues/(\d+)/comments", p)):
            return 200, self.comments.get(int(m[1]), [])
        if method == "POST" and (m := re.fullmatch(pre + r"/issues/(\d+)/comments", p)):
            self.comments.setdefault(int(m[1]), []).append(
                {"body": body["body"], "user": {"login": "github-actions[bot]"}})
            return 201, {}
        if method == "GET" and p == pre + "/pulls":
            return 200, self.open_prs
        if method == "GET" and p == pre + "/branches":
            return 200, [{"name": b} for b in self.branch_heads]
        if method == "GET" and p == pre + "/commits":
            return 200, [{"sha": c} for c in self.branch_heads.get(q["sha"][0], [])][: int(q["per_page"][0])]
        return 404, {"message": f"rota nao simulada: {method} {p}"}

    # atalhos para as asserts
    def gate(self, sha=SHA):
        cs = [c for c in self.checks if c["head_sha"] == sha]
        return max(cs, key=lambda c: c["id"]) if cs else None

    def reruns(self):
        return [p for m, p, _ in self.writes if "rerun" in p]


@pytest.fixture()
def fake():
    f = Fake()

    class H(BaseHTTPRequestHandler):
        def _do(self):
            n = int(self.headers.get("Content-Length") or 0)
            body = json.loads(self.rfile.read(n)) if n else None
            assert self.headers["Authorization"] == "Bearer t0k3n"
            code, payload = f.handle(self.command, self.path, body)
            raw = b"" if payload is None else json.dumps(payload).encode()
            self.send_response(code)
            self.send_header("Content-Length", str(len(raw)))
            self.end_headers()
            self.wfile.write(raw)

        do_GET = do_POST = do_PATCH = _do

        def log_message(self, *a):
            pass

    srv = ThreadingHTTPServer(("127.0.0.1", 0), H)
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    f.url = f"http://127.0.0.1:{srv.server_address[1]}"
    yield f
    srv.shutdown()


def run_gate(fake, tmp_path, sha=SHA):
    """sha mode (workflow_dispatch) by default; sha="" is the scheduled sweep. The gate always
    evaluates the latest CI run of the commit."""
    summary = tmp_path / "summary.md"
    env = {"GITHUB_API_URL": fake.url, "GITHUB_REPOSITORY": REPO, "GITHUB_TOKEN": "t0k3n",
           "GATE_SHA": sha,
           "GITHUB_STEP_SUMMARY": str(summary), "PATH": "/usr/bin:/bin"}
    r = subprocess.run([sys.executable, "-I", "-"], input=gate_script(), text=True,
                       capture_output=True, env=env, timeout=60)
    return r


def ci_jobs(*mac):
    base = [job(1, "Format Check", macos=False), job(2, "Test (ubuntu-latest)", macos=False)]
    return base + list(mac)


# --- classes da politica ----------------------------------------------------

def test_macos_aprovado_vira_success(fake, tmp_path):
    fake.run(10, ci_jobs(job(3, "Unit tests (macos-latest)"), job(4, "Test (macos-latest)")))
    r = run_gate(fake, tmp_path)
    assert r.returncode == 0, r.stderr
    g = fake.gate()
    assert (g["status"], g["conclusion"]) == ("completed", "success")
    assert fake.reruns() == []


def test_falha_real_no_macos_bloqueia_e_nao_e_reexecutada(fake, tmp_path):
    fake.run(10, ci_jobs(job(3, "Unit tests (macos-latest)", conclusion="failure")))
    run_gate(fake, tmp_path)
    g = fake.gate()
    assert g["conclusion"] == "failure" and g["output"]["title"].startswith("CODE_FAILURE")
    assert fake.reruns() == []


def test_timeout_no_macos_tambem_bloqueia(fake, tmp_path):
    fake.run(10, ci_jobs(job(3, "Unit tests (macos-latest)", conclusion="timed_out")))
    run_gate(fake, tmp_path)
    assert fake.gate()["conclusion"] == "failure"


def test_falta_de_runner_comprovada_pede_nova_tentativa(fake, tmp_path):
    fake.run(10, ci_jobs(infra_job(3, "Unit tests (macos-latest)")), attempt=1)
    run_gate(fake, tmp_path)
    g = fake.gate()
    assert g["status"] == "in_progress" and "nova tentativa 1 de 2" in g["output"]["title"]
    assert fake.reruns() == [f"/repos/{REPO}/actions/runs/10/rerun-failed-jobs"]


def test_esgotadas_as_tentativas_vira_neutral_com_observacao_unica(fake, tmp_path):
    fake.run(10, ci_jobs(infra_job(3, "Unit tests (macos-latest)"), job(4, "Test (macos-latest)")), attempt=3)
    run_gate(fake, tmp_path)
    g = fake.gate()
    # neutral, nunca success: o teste nao rodou
    assert (g["status"], g["conclusion"]) == ("completed", "neutral")
    assert "NAO validado" in g["output"]["title"]
    assert fake.reruns() == []
    assert len(fake.comments[7]) == 1 and "INFRASTRUCTURE_UNAVAILABLE" in fake.comments[7][0]["body"]
    run_gate(fake, tmp_path)
    assert len(fake.comments[7]) == 1, "a observacao nao se repete"


def test_marcador_colado_por_outra_pessoa_nao_suprime_a_observacao(fake, tmp_path):
    fake.run(10, ci_jobs(infra_job(3, "Unit tests (macos-latest)")), attempt=3)
    fake.comments[7] = [{"body": f"<!-- ci-infra-gate:macos:{SHA} -->", "user": {"login": "alguem"}}]
    run_gate(fake, tmp_path)
    assert len(fake.comments[7]) == 2


def test_cancelado_sem_prova_de_falta_de_runner_bloqueia(fake, tmp_path):
    # cancelado depois de comecar (tinha runner): nao e indisponibilidade
    fake.run(10, ci_jobs(job(3, "Unit tests (macos-latest)", conclusion="cancelled")))
    run_gate(fake, tmp_path)
    g = fake.gate()
    assert g["conclusion"] == "failure" and g["output"]["title"].startswith("NOT_TESTED")
    assert fake.reruns() == []


def test_cancelado_sem_a_anotacao_nao_e_reexecutado(fake, tmp_path):
    fake.run(10, ci_jobs(infra_job(3, "Unit tests (macos-latest)")))
    fake.ann[3] = ["Canceling since a higher priority waiting request for 'CI-7' exists"]
    run_gate(fake, tmp_path)
    assert fake.gate()["conclusion"] == "failure"
    assert fake.reruns() == []


def test_falha_real_em_outro_job_nao_e_reexecutada(fake, tmp_path):
    jobs = [job(1, "Format Check", macos=False, conclusion="failure"),
            infra_job(3, "Test (macos-latest)"), infra_job(4, "Unit tests (macos-latest)")]
    fake.run(10, jobs)
    run_gate(fake, tmp_path)
    # so o job macOS obrigatorio volta para a fila; o rerun-failed-jobs repetiria a falha real
    assert fake.reruns() == [f"/repos/{REPO}/actions/jobs/4/rerun"]


def test_job_windows_sem_runner_tambem_ganha_nova_tentativa(fake, tmp_path):
    jobs = [job(1, "Format Check", macos=False), infra_job(2, "Test (windows-latest)", macos=False),
            job(3, "Unit tests (macos-latest)")]
    fake.run(10, jobs)
    run_gate(fake, tmp_path)
    assert fake.gate()["conclusion"] == "success"  # o macOS rodou e passou
    assert fake.reruns() == [f"/repos/{REPO}/actions/runs/10/rerun-failed-jobs"]


def test_job_windows_cancelado_sem_prova_nao_e_reexecutado(fake, tmp_path):
    jobs = [job(1, "Format Check", macos=False),
            job(2, "Test (windows-latest)", macos=False, conclusion="cancelled"),
            job(3, "Unit tests (macos-latest)")]
    fake.run(10, jobs)
    run_gate(fake, tmp_path)
    assert fake.reruns() == []


def test_job_windows_sem_runner_respeita_o_limite_de_tentativas(fake, tmp_path):
    jobs = [infra_job(2, "Test (windows-latest)", macos=False), job(3, "Unit tests (macos-latest)")]
    fake.run(10, jobs, attempt=3)
    run_gate(fake, tmp_path)
    assert fake.reruns() == []


# Caso real (PR 2441, 2026-12-29): a varredura listou o head, o PR recebeu push e 9 s
# depois o gate reexecutou o run do commit antigo. Os dois runs dividem o grupo CI-<PR>
# com cancel-in-progress, entao a nova tentativa cancelou o CI do head atual.

@pytest.mark.parametrize("infra, conclusao", [
    ([infra_job(3, "Unit tests (macos-latest)")], "cancelled"),
    ([infra_job(2, "Test (windows-latest)", macos=False), job(3, "Unit tests (macos-latest)")], "success"),
    ([job(1, "Format Check", macos=False, conclusion="failure"), infra_job(3, "Unit tests (macos-latest)")],
     "cancelled"),
])
def test_run_de_commit_que_saiu_do_head_do_pr_nao_e_reexecutado(fake, tmp_path, infra, conclusao):
    fake.run(10, infra)
    fake.pr_heads[7] = "b" * 40
    r = run_gate(fake, tmp_path)
    assert r.returncode == 0, r.stderr
    assert fake.reruns() == []
    g = fake.gate()
    # Nenhuma varredura futura volta a este commit: o check tem de terminar agora.
    assert (g["status"], g["conclusion"]) == ("completed", conclusao)
    assert "pedida" not in g["output"]["title"]
    assert "nao e mais o head" in g["output"]["summary"]


@pytest.mark.parametrize("head, reexecuta", [(SHA, True), ("b" * 40, False)])
def test_pr_de_fork_tambem_confere_o_head(fake, tmp_path, head, reexecuta):
    # O run de um PR de fork vem com pull_requests vazio.
    fake.run(10, ci_jobs(infra_job(3, "Unit tests (macos-latest)")), pr=None)
    fake.commit_prs = [{"number": 9, "state": "open"}]
    fake.pr_heads[9] = head
    run_gate(fake, tmp_path)
    assert bool(fake.reruns()) is reexecuta


@pytest.mark.parametrize("codigo", [403, 500])
def test_pr_ilegivel_nao_conta_como_fora_do_head(fake, tmp_path, codigo):
    # So com prova: API fora do ar nao pode tirar do PR a nova tentativa nem fechar o check.
    fake.run(10, ci_jobs(infra_job(3, "Unit tests (macos-latest)")))
    fake.pr_heads[7] = "b" * 40
    fake.pr_status = codigo
    r = run_gate(fake, tmp_path)
    assert r.returncode == 0, r.stderr
    assert len(fake.reruns()) == 1
    assert fake.gate()["status"] == "in_progress"


def test_push_em_branch_protegida_nao_depende_de_pr(fake, tmp_path):
    # O commit de main tambem aparece ligado a PRs abertos; o grupo dele e outro.
    fake.push_run(10, SHA, jobs=ci_jobs(infra_job(3, "Unit tests (macos-latest)")))
    fake.commit_prs = [{"number": 9, "state": "open"}]
    fake.pr_heads[9] = "b" * 40
    run_gate(fake, tmp_path)
    assert len(fake.reruns()) == 1


def test_job_esperado_ausente_e_configuration_failure(fake, tmp_path):
    fake.run(10, ci_jobs(job(4, "Test (macos-latest)")))
    run_gate(fake, tmp_path)
    g = fake.gate()
    assert g["conclusion"] == "failure" and g["output"]["title"].startswith("CONFIGURATION_FAILURE")


def test_run_em_andamento_fica_pendente(fake, tmp_path):
    fake.run(10, ci_jobs(job(3, "Unit tests (macos-latest)", status="queued", conclusion=None)), status="in_progress")
    run_gate(fake, tmp_path)
    assert fake.gate()["status"] == "in_progress"


def test_falta_de_runner_com_run_em_andamento_espera_o_fim(fake, tmp_path):
    jobs = ci_jobs(infra_job(3, "Unit tests (macos-latest)"))
    jobs[1] = job(2, "Test (ubuntu-latest)", status="in_progress", conclusion=None, macos=False)
    fake.run(10, jobs, status="in_progress")
    run_gate(fake, tmp_path)
    assert fake.gate()["status"] == "in_progress"
    assert fake.reruns() == []


def test_cancelado_sem_prova_com_run_em_andamento_espera_o_fim(fake, tmp_path):
    # Caso medido na PR #2454 (run 52788663604, tentativa 2): três jobs macOS
    # cancelados sem anotação de runner + o job obrigatório ainda na fila. O run
    # não terminou, então o gate não pode publicar `failure` de NOT_TESTED antes
    # do fim: cinco minutos depois o próprio obrigatório terminou sem runner e a
    # classe correta era INFRASTRUCTURE_UNAVAILABLE (neutral após as tentativas).
    jobs = ci_jobs(job(3, "Unit tests (macos-latest)", status="queued", conclusion=None),
                   job(4, "Test (macos-latest)", conclusion="cancelled"))
    fake.run(10, jobs, status="in_progress")
    run_gate(fake, tmp_path)
    g = fake.gate()
    assert g["status"] == "in_progress", g
    assert fake.reruns() == []


def test_falha_no_pedido_de_rerun_aparece_e_nao_aprova(fake, tmp_path):
    fake.run(10, ci_jobs(infra_job(3, "Unit tests (macos-latest)")))
    fake.rerun_status = 403
    r = run_gate(fake, tmp_path)
    assert r.returncode == 1 and "::error::" in r.stdout
    assert fake.gate()["status"] == "in_progress"


# --- publicacao do check ----------------------------------------------------

def test_check_concluido_nao_volta_a_em_andamento_cria_outro(fake, tmp_path):
    fake.run(10, ci_jobs(job(3, "Unit tests (macos-latest)", conclusion="failure")))
    run_gate(fake, tmp_path)
    first = fake.gate()["id"]
    # o dono reexecuta: tentativa 2 em andamento
    fake.run(10, ci_jobs(job(3, "Unit tests (macos-latest)", status="queued", conclusion=None)),
             attempt=2, status="in_progress")
    run_gate(fake, tmp_path)
    g = fake.gate()
    assert g["id"] != first and g["status"] == "in_progress"


def test_estado_igual_nao_reescreve_o_check(fake, tmp_path):
    fake.run(10, ci_jobs(job(3, "Unit tests (macos-latest)")))
    run_gate(fake, tmp_path)
    n = len(fake.writes)
    run_gate(fake, tmp_path)
    assert len(fake.writes) == n


def test_em_andamento_e_atualizado_no_mesmo_check(fake, tmp_path):
    fake.run(10, ci_jobs(job(3, "Unit tests (macos-latest)", status="queued", conclusion=None)), status="in_progress")
    run_gate(fake, tmp_path)
    first = fake.gate()["id"]
    fake.run(10, ci_jobs(job(3, "Unit tests (macos-latest)")))
    run_gate(fake, tmp_path)
    g = fake.gate()
    assert g["id"] == first and g["conclusion"] == "success"


# --- entradas ---------------------------------------------------------------

def test_varredura_ignora_gate_concluido_e_base_nao_protegida(fake, tmp_path):
    b, c = "b" * 40, "c" * 40
    fake.run(10, ci_jobs(job(3, "Unit tests (macos-latest)")), sha=SHA)
    fake.run(11, ci_jobs(job(5, "Unit tests (macos-latest)")), sha=b)
    fake.checks.append({"id": 1, "head_sha": SHA, "status": "completed", "conclusion": "success",
                        "app": {"id": 15368}, "output": {"title": "x"}})
    fake.open_prs = [{"head": {"sha": SHA}, "base": {"ref": "main"}},
                     {"head": {"sha": b}, "base": {"ref": "maint/v0.5"}},
                     {"head": {"sha": c}, "base": {"ref": "feature/x"}}]
    r = run_gate(fake, tmp_path, sha="")
    assert r.returncode == 0, r.stderr
    assert fake.gate(b)["conclusion"] == "success"
    assert fake.gate(c) is None
    assert [c_ for c_ in fake.checks if c_["head_sha"] == SHA] == [fake.checks[0]]


def test_sha_invalido_no_dispatch_e_recusado(fake, tmp_path):
    r = run_gate(fake, tmp_path, sha="main; rm -rf /")
    assert r.returncode != 0 and "sha invalido" in r.stderr
    assert fake.writes == []


def test_gate_concluido_e_reavaliado_depois_de_um_rerun(fake, tmp_path):
    # run cancelado sem prova -> failure; o dono reexecuta e passa -> a varredura reabre e aprova
    fake.run(10, ci_jobs(job(3, "Unit tests (macos-latest)", conclusion="cancelled")))
    fake.open_prs = [{"head": {"sha": SHA}, "base": {"ref": "main"}}]
    run_gate(fake, tmp_path, sha="")
    assert fake.gate()["conclusion"] == "failure" and fake.gate()["external_id"] == "10:1"
    n = len(fake.writes)
    run_gate(fake, tmp_path, sha="")
    assert len(fake.writes) == n, "mesmo run: nada a reavaliar"
    fake.run(10, ci_jobs(job(3, "Unit tests (macos-latest)")), attempt=2)
    run_gate(fake, tmp_path, sha="")
    g = fake.gate()
    assert g["conclusion"] == "success" and g["external_id"] == "10:2"


def test_varredura_avalia_commits_recentes_de_main_e_maint(fake, tmp_path):
    m1, m2, k1 = "1" * 40, "2" * 40, "3" * 40
    fake.branch_heads = {"main": [m1, m2], "maint/v0.5": [k1], "feature/x": ["4" * 40]}
    fake.run(20, ci_jobs(job(3, "Unit tests (macos-latest)")), sha=m1, pr=None)
    fake.run(21, ci_jobs(job(4, "Unit tests (macos-latest)", conclusion="failure")), sha=m2, pr=None)
    fake.run(22, ci_jobs(infra_job(5, "Unit tests (macos-latest)")), sha=k1, pr=None, attempt=3)
    r = run_gate(fake, tmp_path, sha="")
    assert r.returncode == 0, r.stderr
    assert fake.gate(m1)["conclusion"] == "success"
    assert fake.gate(m2)["conclusion"] == "failure"
    assert fake.gate(k1)["conclusion"] == "neutral"
    assert fake.gate("4" * 40) is None  # branch nao protegida


def test_workflow_nao_usa_gatilho_privilegiado():
    text = WORKFLOW.read_text(encoding="utf-8")
    on = text[text.index("\non:"):text.index("\nconcurrency:")]
    assert "workflow_run" not in on and "pull_request_target" not in on
    assert "schedule:" in on and "workflow_dispatch:" in on


def test_disparo_externo_so_aceita_o_tipo_macos_gate_sem_parametro():
    """O timer local dispara por repository_dispatch: um unico tipo, e nada do
    evento (client_payload) chega ao script."""
    text = WORKFLOW.read_text(encoding="utf-8")
    on = text[text.index("\non:"):text.index("\nconcurrency:")]
    linhas = [l.strip() for l in on.splitlines() if l.strip() and not l.strip().startswith("#")]
    i = linhas.index("repository_dispatch:")
    assert linhas[i + 1] == "types: [macos-gate]"
    codigo = "\n".join(l for l in text.splitlines() if not l.strip().startswith("#"))
    assert "client_payload" not in codigo
    assert "github.event" not in codigo


def test_script_so_escreve_nas_rotas_previstas():
    """As unicas escritas do gate: check run, rerun, comentario."""
    code = gate_script()
    writes = re.findall(r'(?:write|api)\("(POST|PATCH|PUT|DELETE)", f"([^"]+)"', code)
    allowed = {"/repos/{REPO}/check-runs", "/repos/{REPO}/check-runs/{prev['id']}",
               "/repos/{REPO}/actions/runs/{run['id']}/rerun-failed-jobs",
               "/repos/{REPO}/actions/jobs/{target['id']}/rerun", "/repos/{REPO}/issues/{n}/comments"}
    assert writes and {p for _, p in writes} <= allowed
    assert "${{" not in code


# --- SUPERSEDED: CI substituido pelo de um commit posterior da mesma branch ---------
#
# Caso real (main, 2026-12-09): o run de push de 9d7ff676 esperava no grupo
# "CI-refs/heads/main" e foi cancelado 1 s depois de o run de b3eaab71 entrar no
# grupo. O run cancelado na fila nao tem jobs nem anotacoes. Antes desta regra o gate
# publicava CONFIGURATION_FAILURE, e o vigia de regressao veria uma falha falsa.

B, C = "b" * 40, "c" * 40
CONCURRENCY_ANN = "Canceling since a higher priority waiting request for 'CI-refs/heads/main' exists"


def superseded_setup(fake):
    fake.history = {"main": [SHA, B]}
    fake.push_run(10, SHA, created="2026-12-09T22:09:36Z", updated="2026-12-09T22:11:30Z")
    fake.push_run(11, B, jobs=ci_jobs(job(3, "Unit tests (macos-latest)", status="queued", conclusion=None)),
                  conclusion=None, status="in_progress", created="2026-12-09T22:11:29Z")


def verify_commit_module():
    import importlib.util
    path = Path(__file__).resolve().parents[3] / "scripts" / "release" / "verify_commit.py"
    spec = importlib.util.spec_from_file_location("verify_commit_for_gate", path)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def test_ci_substituido_por_commit_posterior_vira_superseded_e_nao_failure(fake, tmp_path):
    superseded_setup(fake)
    r = run_gate(fake, tmp_path)
    assert r.returncode == 0, r.stderr
    g = fake.gate()
    # cancelled: nem failure (alarme falso), nem success/neutral (teste nao executado)
    assert (g["status"], g["conclusion"]) == ("completed", "cancelled")
    assert g["output"]["title"].startswith("SUPERSEDED") and B[:12] in g["output"]["title"]
    assert "NAO validado" in g["output"]["title"]
    s = g["output"]["summary"]
    assert "run 11" in s and "1s depois" in s and "nenhuma falha real" in s and "descende" in s
    assert fake.reruns() == [] and fake.comments == {}


def test_topo_da_branch_nunca_e_superseded(fake, tmp_path):
    fake.history = {"main": [SHA]}
    fake.push_run(10, SHA, updated="2026-12-09T22:11:30Z")
    run_gate(fake, tmp_path)
    g = fake.gate()
    assert g["conclusion"] == "failure" and g["output"]["title"].startswith("NOT_TESTED")
    assert "topo de main" in g["output"]["title"]


@pytest.mark.parametrize("later_created", [
    "2026-12-09T23:49:05Z",   # o run do commit posterior entrou depois do cancelamento (caso b3eaab71)
    "2026-12-09T22:20:00Z",   # entrou 31 min antes do cancelamento: nao foi ele que substituiu
])
def test_cancelamento_sem_run_novo_no_momento_nao_e_superseded(fake, tmp_path, later_created):
    fake.history = {"main": [SHA, B]}
    fake.push_run(10, SHA, created="2026-12-09T22:11:29Z", updated="2026-12-09T22:51:52Z")
    fake.push_run(11, B, jobs=ci_jobs(job(3, "Unit tests (macos-latest)")), conclusion="success",
                  created=later_created)
    run_gate(fake, tmp_path)
    g = fake.gate()
    assert g["conclusion"] == "failure" and "sem prova de substituicao" in g["output"]["title"]


def test_commit_posterior_sem_ci_proprio_nao_substitui(fake, tmp_path):
    fake.history = {"main": [SHA, B]}
    fake.push_run(10, SHA, updated="2026-12-09T22:11:30Z")
    run_gate(fake, tmp_path)
    g = fake.gate()
    assert g["conclusion"] == "failure" and "nenhum commit posterior" in g["output"]["title"]


def test_falha_real_registrada_no_run_nunca_fica_escondida(fake, tmp_path):
    # tentativa 1 falhou de verdade; a tentativa 2 ficou na fila e foi cancelada
    superseded_setup(fake)
    fake.runs[10]["run_attempt"] = 2
    fake.all_jobs[10] = [job(1, "Format Check", macos=False, conclusion="failure")]
    run_gate(fake, tmp_path)
    g = fake.gate()
    assert g["conclusion"] == "failure"
    assert "falha real registrada: Format Check" in g["output"]["title"]


def test_falha_real_no_macos_de_run_cancelado_continua_code_failure(fake, tmp_path):
    superseded_setup(fake)
    fake.jobs[10] = ci_jobs(job(3, "Unit tests (macos-latest)", conclusion="failure"))
    run_gate(fake, tmp_path)
    g = fake.gate()
    assert g["conclusion"] == "failure" and g["output"]["title"].startswith("CODE_FAILURE")


def test_job_cancelado_pela_concorrencia_com_anotacao_vira_superseded(fake, tmp_path):
    fake.history = {"main": [SHA, B]}
    fake.push_run(10, SHA, jobs=ci_jobs(job(3, "Unit tests (macos-latest)", conclusion="cancelled")),
                  created="2026-12-09T22:00:00Z", updated="2026-12-09T22:30:00Z")
    fake.ann[3] = [CONCURRENCY_ANN]
    fake.push_run(11, B, conclusion=None, status="in_progress", created="2026-12-09T22:29:59Z")
    run_gate(fake, tmp_path)
    g = fake.gate()
    assert g["conclusion"] == "cancelled" and g["output"]["title"].startswith("SUPERSEDED")
    assert "anotacao do GitHub" in g["output"]["summary"]


def test_run_de_pr_nunca_e_superseded(fake, tmp_path):
    fake.history = {"main": [SHA, B]}
    fake.run(10, ci_jobs(job(3, "Unit tests (macos-latest)", conclusion="cancelled")), conclusion="cancelled",
             updated="2026-12-09T00:00:12Z")
    fake.ann[3] = [CONCURRENCY_ANN]
    fake.push_run(11, B, conclusion=None, status="in_progress", created="2026-12-09T00:00:11Z")
    run_gate(fake, tmp_path)
    g = fake.gate()
    assert g["conclusion"] == "failure" and "nunca para o head de um PR" in g["output"]["title"]


def test_commit_fora_do_historico_da_branch_nao_e_superseded(fake, tmp_path):
    fake.history = {"main": [B, C]}
    fake.push_run(10, SHA, updated="2026-12-09T22:11:30Z")
    fake.push_run(11, C, conclusion=None, status="in_progress", created="2026-12-09T22:11:29Z")
    run_gate(fake, tmp_path)
    g = fake.gate()
    assert g["conclusion"] == "failure" and "nao descende" in g["output"]["title"]


def test_run_de_outra_branch_nao_substitui(fake, tmp_path):
    fake.history = {"main": [SHA, B]}
    fake.push_run(10, SHA, updated="2026-12-09T22:11:30Z")
    fake.push_run(11, B, branch="maint/v0.5", conclusion=None, status="in_progress",
                  created="2026-12-09T22:11:29Z")
    run_gate(fake, tmp_path)
    assert fake.gate()["conclusion"] == "failure"


def test_topo_continua_monitorado_depois_de_substituir(fake, tmp_path):
    superseded_setup(fake)
    fake.branch_heads = {"main": [B, SHA]}
    fake.push_run(11, B, jobs=ci_jobs(job(3, "Unit tests (macos-latest)", conclusion="failure")),
                  conclusion="failure", created="2026-12-09T22:11:29Z")
    run_gate(fake, tmp_path, sha="")
    assert fake.gate(SHA)["conclusion"] == "cancelled"
    g = fake.gate(B)
    assert g["conclusion"] == "failure" and g["output"]["title"].startswith("CODE_FAILURE")


def test_superseded_nao_vale_como_aprovacao_para_release(fake, tmp_path):
    # o verify-release-commit valida o SHA exato: SUPERSEDED (cancelled) nao passa
    superseded_setup(fake)
    run_gate(fake, tmp_path)
    vc = verify_commit_module()
    g = dict(fake.gate(), completed_at="2026-12-09T23:00:00Z")
    assert g["name"] == "macOS gate"
    verdict, why = vc.evaluate(["macOS gate"], vc.latest_results([g]))
    assert verdict == "fail" and why == ["macOS gate: cancelled"]


def test_ci_reexecutado_no_commit_substituido_e_reavaliado(fake, tmp_path):
    # para publicar o SHA substituido, o CI dele roda de novo; o gate reavalia esse run
    superseded_setup(fake)
    fake.branch_heads = {"main": [B, SHA]}
    run_gate(fake, tmp_path, sha="")
    assert fake.gate()["conclusion"] == "cancelled" and fake.gate()["external_id"] == "10:1"
    fake.push_run(10, SHA, jobs=ci_jobs(job(3, "Unit tests (macos-latest)")), conclusion="success",
                  created="2026-12-09T22:09:36Z", updated="2026-12-10T01:00:00Z", attempt=2)
    run_gate(fake, tmp_path, sha="")
    g = fake.gate()
    assert g["conclusion"] == "success" and g["external_id"] == "10:2"


def test_falso_configuration_failure_antigo_e_corrigido_pela_varredura(fake, tmp_path):
    # check publicado antes desta regra (sem external_id): a varredura reavalia
    superseded_setup(fake)
    fake.branch_heads = {"main": [B, SHA]}
    fake.checks.append({"id": 1, "head_sha": SHA, "status": "completed", "conclusion": "failure",
                        "app": {"id": 15368},
                        "output": {"title": "CONFIGURATION_FAILURE: job macOS esperado ausente do CI: "
                                            "Unit tests (macos-latest)"}})
    run_gate(fake, tmp_path, sha="")
    g = fake.gate()
    assert g["id"] == 1 and g["conclusion"] == "cancelled" and g["output"]["title"].startswith("SUPERSEDED")
