"""Native regression watch (ci.yml job `regression-watch`, owner's decision 2026-12-10).

The script is extracted from the workflow and run against a fake GitHub API: a real failure on a
push to main opens (or comments on) one `regression` issue, a fully green push closes it, and a
cancellation (no runner, superseded run) is never a regression."""
from __future__ import annotations

import json
import os
import subprocess
import sys
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

import re

import pytest

WORKFLOW = Path(__file__).resolve().parents[3] / ".github" / "workflows" / "ci.yml"


def job_text() -> str:
    """The `regression-watch` job block (text: the CI that runs these tests has no PyYAML)."""
    text = WORKFLOW.read_text(encoding="utf-8")
    start = text.index("\n  regression-watch:\n")
    nxt = re.search(r"\n  [a-z0-9-]+:\n", text[start + 1:])
    return text[start: start + 1 + nxt.start()] if nxt else text[start:]


def top_jobs() -> set[str]:
    text = WORKFLOW.read_text(encoding="utf-8")
    body = text[text.index("\njobs:\n"):]
    return set(re.findall(r"^  ([a-z0-9-]+):\s*$", body, re.M))


def needs() -> set[str]:
    m = re.search(r"needs: \[([^\]]*)\]", job_text(), re.S)
    return {n.strip() for n in m.group(1).replace("\n", " ").split(",") if n.strip()}


def script() -> str:
    block = job_text()
    body = block.split("<<'PY'\n", 1)[1].split("\n          PY\n", 1)[0]
    return "\n".join(l[10:] if l.startswith(" " * 10) else l for l in body.splitlines())


class Fake:
    def __init__(self, issues=None, jobs=None):
        self.issues = issues or []
        self.jobs = jobs or []
        self.writes: list[tuple[str, str, dict]] = []
        fake = self

        class H(BaseHTTPRequestHandler):
            def log_message(self, *a):
                pass

            def _json(self, status, obj):
                data = json.dumps(obj).encode()
                self.send_response(status)
                self.send_header("Content-Length", str(len(data)))
                self.end_headers()
                self.wfile.write(data)

            def do_GET(self):
                if self.path.startswith("/repos/o/r/issues?"):
                    return self._json(200, fake.issues)
                if self.path.startswith("/repos/o/r/actions/runs/77/jobs"):
                    return self._json(200, {"jobs": fake.jobs})
                return self._json(404, {})

            def _write(self):
                n = int(self.headers.get("Content-Length") or 0)
                body = json.loads(self.rfile.read(n) or b"{}")
                fake.writes.append((self.command, self.path, body))
                if self.path == "/repos/o/r/issues" and self.command == "POST":
                    return self._json(201, {"number": 900})
                return self._json(200, {})

            do_POST = do_PATCH = _write

        self.server = ThreadingHTTPServer(("127.0.0.1", 0), H)
        threading.Thread(target=self.server.serve_forever, daemon=True).start()
        self.url = f"http://127.0.0.1:{self.server.server_address[1]}"


def run(fake: Fake, needs: dict, branch="main"):
    env = {**os.environ, "GITHUB_API_URL": fake.url, "GITHUB_TOKEN": "fake", "REPO": "o/r", "RUN_ID": "77",
           "SHA": "a" * 40, "BRANCH": branch,
           "NEEDS_JSON": json.dumps({k: {"result": v, "outputs": {}} for k, v in needs.items()})}
    r = subprocess.run([sys.executable, "-I", "-"], input=script(), env=env, capture_output=True, text=True)
    fake.server.shutdown()
    assert r.returncode == 0, r.stderr
    return r


def test_real_macos_failure_opens_one_regression_issue():
    fake = Fake(jobs=[{"name": "Unit tests (macos-latest)", "conclusion": "failure"},
                      {"name": "Format Check", "conclusion": "success"}])
    run(fake, {"fmt": "success", "unit-tests": "failure"})
    created = [w for w in fake.writes if w[:2] == ("POST", "/repos/o/r/issues")]
    assert len(created) == 1
    body = created[0][2]["body"]
    assert "<!-- ci-regression:main -->" in body and "Unit tests (macos-latest)" in body
    assert "nao bloqueou o merge" in body and created[0][2]["labels"] == ["regression"]


def test_failure_with_an_open_issue_only_comments():
    fake = Fake(issues=[{"number": 5, "body": "<!-- ci-regression:main -->\nx"}],
                jobs=[{"name": "Clippy Linting", "conclusion": "failure"}])
    run(fake, {"clippy": "failure"})
    assert [w[:2] for w in fake.writes] == [("POST", "/repos/o/r/issues/5/comments")]


def test_failure_comments_on_the_local_guard_issue_instead_of_duplicating():
    fake = Fake(issues=[{"number": 8, "body": "<!-- main-guard -->\nx"}],
                jobs=[{"name": "Test (ubuntu-latest)", "conclusion": "failure"}])
    run(fake, {"test": "failure"})
    assert [w[:2] for w in fake.writes] == [("POST", "/repos/o/r/issues/8/comments")]


def test_fully_green_push_closes_the_issue_of_its_branch():
    fake = Fake(issues=[{"number": 5, "body": "<!-- ci-regression:main -->\nx"}])
    run(fake, {"fmt": "success", "dependency-review": "skipped"})
    assert ("PATCH", "/repos/o/r/issues/5", {"state": "closed"}) in fake.writes


@pytest.mark.parametrize("needs", [{"fmt": "success", "unit-tests": "cancelled"},
                                   {"fmt": "cancelled", "unit-tests": "cancelled"}])
def test_cancellation_is_never_a_regression_and_does_not_close_either(needs):
    fake = Fake(issues=[{"number": 5, "body": "<!-- ci-regression:main -->\nx"}])
    run(fake, needs)
    assert fake.writes == []


def test_issue_of_another_branch_is_left_alone():
    fake = Fake(issues=[{"number": 5, "body": "<!-- ci-regression:maint/v0.5 -->\nx"}])
    run(fake, {"fmt": "success"}, branch="main")
    assert fake.writes == []


def test_job_runs_only_on_push_to_protected_branches_with_minimal_permissions():
    block = job_text()
    cond = re.search(r"^    if: (.*)$", block, re.M).group(1)
    assert "github.event_name == 'push'" in cond and "always()" in cond
    assert "refs/heads/main" in cond and "refs/heads/maint/" in cond
    perms = re.search(r"^    permissions:\n((?:      .*\n)+)", block, re.M).group(1)
    assert sorted(l.strip() for l in perms.splitlines()) == ["actions: read", "issues: write"]
    code = "\n".join(l for l in block.splitlines() if not l.strip().startswith("#"))
    assert "uses:" not in code  # no checkout, no third-party action
    assert "secrets." not in code
    assert "${{" not in script()  # event data only through env


def test_job_waits_for_every_other_job():
    assert top_jobs() - {"regression-watch"} == needs()
