#!/usr/bin/env python3
"""Trava de release: o commit que vai ser publicado passou pelos gates.

O `release.yml` roda para qualquer tag `v*` empurrada, e uma tag pode apontar
para qualquer commit — inclusive um que nunca entrou numa branch protegida ou
cujos checks falharam. Este script e o primeiro job da release; todos os
outros dependem dele. Ele so aprova quando:

1. o commit esta contido numa branch de release protegida (`main` ou
   `maint/*`), isto e, chegou la por PR, sem force push;
2. as regras efetivas dessa branch (as que o GitHub aplica, lidas da API)
   exigem PR, bloqueiam force push e exclusao e listam checks obrigatorios;
3. cada um desses checks obrigatorios terminou com sucesso NO PROPRIO commit
   (o run disparado pelo push na branch). Enquanto algum estiver rodando, o
   script espera ate o prazo; um check que falhou reprova na hora.

`success`, `neutral` e `skipped` contam como sucesso, o mesmo criterio que o
GitHub usa para liberar o merge com checks obrigatorios.

Uso (no runner, com o token do workflow):

    GH_TOKEN=... python3 scripts/release/verify_commit.py \
        --repo michelbr84/GarraRUST --sha "$GITHUB_SHA" --wait-minutes 90

Sem dependencias fora da biblioteca padrao. Saida 0 = pode publicar.
"""

from __future__ import annotations

import argparse
import json
import os
import sys
import time
import urllib.error
import urllib.parse
import urllib.request

API = "https://api.github.com"
RELEASE_BRANCH_PREFIXES = ("maint/",)
RELEASE_BRANCHES = ("main",)
REQUIRED_RULE_TYPES = ("pull_request", "non_fast_forward", "deletion", "required_status_checks")
PASSING = {"success", "neutral", "skipped"}


def is_release_branch(name: str) -> bool:
    return name in RELEASE_BRANCHES or name.startswith(RELEASE_BRANCH_PREFIXES)


def rules_problem(rules: list[dict]) -> str | None:
    """O que falta nas regras efetivas de uma branch para ela valer como origem
    de release, ou None se nada falta."""
    tipos = {r.get("type") for r in rules}
    faltam = [t for t in REQUIRED_RULE_TYPES if t not in tipos]
    if faltam:
        return "regras ausentes: " + ", ".join(faltam)
    if not required_contexts(rules):
        return "nenhum check obrigatorio"
    return None


def required_contexts(rules: list[dict]) -> list[str]:
    nomes: list[str] = []
    for r in rules:
        if r.get("type") != "required_status_checks":
            continue
        for c in (r.get("parameters") or {}).get("required_status_checks") or []:
            ctx = c.get("context")
            if ctx and ctx not in nomes:
                nomes.append(ctx)
    return nomes


def latest_results(check_runs: list[dict], statuses: list[dict]) -> dict[str, tuple[str, str | None]]:
    """Por nome de check: (estado, conclusao) do resultado mais recente.

    Check runs: estado `queued|in_progress|completed`, conclusao quando
    completo. Commit statuses (API antiga): `pending` vira em andamento,
    `success` passa, `failure`/`error` reprovam."""
    por_nome: dict[str, tuple[str, tuple[str, str | None]]] = {}
    for run in check_runs:
        nome = run.get("name")
        if not nome:
            continue
        quando = run.get("completed_at") or run.get("started_at") or ""
        valor = (run.get("status") or "queued", run.get("conclusion"))
        if nome not in por_nome or quando >= por_nome[nome][0]:
            por_nome[nome] = (quando, valor)
    for st in statuses:
        nome = st.get("context")
        if not nome:
            continue
        quando = st.get("updated_at") or st.get("created_at") or ""
        estado = st.get("state")
        valor = ("in_progress", None) if estado == "pending" else ("completed", estado)
        if nome not in por_nome or quando > por_nome[nome][0]:
            por_nome[nome] = (quando, valor)
    return {nome: valor for nome, (_, valor) in por_nome.items()}


def evaluate(required: list[str], results: dict[str, tuple[str, str | None]]) -> tuple[str, list[str]]:
    """`ok`, `fail` ou `wait`, com a lista do que reprovou ou ainda falta."""
    falhou, falta = [], []
    for nome in required:
        estado, conclusao = results.get(nome, ("missing", None))
        if estado == "completed":
            if conclusao not in PASSING:
                falhou.append(f"{nome}: {conclusao}")
        else:
            falta.append(f"{nome}: {estado}")
    if falhou:
        return "fail", falhou
    if falta:
        return "wait", falta
    return "ok", []


class Api:
    def __init__(self, token: str):
        self.token = token

    def get(self, path: str) -> object:
        req = urllib.request.Request(
            API + path,
            headers={
                "Authorization": f"Bearer {self.token}",
                "Accept": "application/vnd.github+json",
                "X-GitHub-Api-Version": "2022-11-28",
                "User-Agent": "garraia-release-guard",
            },
        )
        with urllib.request.urlopen(req, timeout=30) as resp:
            return json.loads(resp.read().decode("utf-8"))

    def paged(self, path: str, chave: str | None = None) -> list[dict]:
        itens: list[dict] = []
        sep = "&" if "?" in path else "?"
        for pagina in range(1, 51):
            dados = self.get(f"{path}{sep}per_page=100&page={pagina}")
            lote = dados.get(chave, []) if chave else dados
            itens.extend(lote)
            if len(lote) < 100:
                break
        return itens


def protected_branch_containing(api: Api, repo: str, sha: str) -> tuple[str, list[str]] | str:
    """(branch, checks obrigatorios) da primeira branch de release protegida
    que contem o commit, ou a explicacao de por que nenhuma serve."""
    motivos = []
    branches = [b["name"] for b in api.paged(f"/repos/{repo}/branches") if is_release_branch(b["name"])]
    for nome in sorted(branches, key=lambda n: (n != "main", n)):
        q = urllib.parse.quote(nome, safe="")
        comparacao = api.get(f"/repos/{repo}/compare/{sha}...{q}")
        if comparacao.get("status") not in ("ahead", "identical"):
            continue
        regras = api.get(f"/repos/{repo}/rules/branches/{q}")
        problema = rules_problem(regras)
        if problema:
            motivos.append(f"{nome} contem o commit mas nao esta protegida ({problema})")
            continue
        return nome, required_contexts(regras)
    if not motivos:
        motivos.append("nenhuma branch de release (main, maint/*) contem o commit")
    return "; ".join(motivos)


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--repo", required=True)
    ap.add_argument("--sha", required=True)
    ap.add_argument("--wait-minutes", type=float, default=90)
    ap.add_argument("--poll-seconds", type=float, default=60)
    a = ap.parse_args(argv)
    token = os.environ.get("GH_TOKEN") or os.environ.get("GITHUB_TOKEN")
    if not token:
        print("::error::GH_TOKEN ausente", file=sys.stderr)
        return 2
    api = Api(token)
    origem = protected_branch_containing(api, a.repo, a.sha)
    if isinstance(origem, str):
        print(f"::error::release recusada para {a.sha}: {origem}", file=sys.stderr)
        return 1
    branch, obrigatorios = origem
    print(f"commit {a.sha} esta em {branch}; checks obrigatorios: {', '.join(obrigatorios)}")
    prazo = time.monotonic() + a.wait_minutes * 60
    while True:
        runs = api.paged(f"/repos/{a.repo}/commits/{a.sha}/check-runs", "check_runs")
        statuses = api.paged(f"/repos/{a.repo}/commits/{a.sha}/statuses")
        veredito, itens = evaluate(obrigatorios, latest_results(runs, statuses))
        if veredito == "ok":
            print("todos os checks obrigatorios passaram neste commit")
            return 0
        if veredito == "fail":
            print("::error::checks obrigatorios reprovados: " + "; ".join(itens), file=sys.stderr)
            return 1
        if time.monotonic() >= prazo:
            print("::error::prazo esgotado esperando: " + "; ".join(itens), file=sys.stderr)
            return 1
        print("aguardando: " + "; ".join(itens), flush=True)
        time.sleep(a.poll_seconds)


if __name__ == "__main__":
    try:
        sys.exit(main())
    except urllib.error.HTTPError as e:
        print(f"::error::API do GitHub respondeu {e.code} em {e.url}", file=sys.stderr)
        sys.exit(1)
