#!/usr/bin/env python3
"""Trava de release: o commit que vai ser publicado passou pelos gates.

O `release.yml` e o `deploy.yml` rodam para qualquer tag `v*` empurrada, e uma
tag pode apontar para qualquer commit. Este script e o primeiro job dos dois;
todos os outros dependem dele. Ele so aprova quando TODAS as evidencias abaixo
existem — evidencia ausente reprova:

1. o evento e o push de uma tag `v*` e a tag aponta exatamente para o commit
   do run (`workflow_dispatch` e recusado: ele criaria a tag no proprio run);
2. o commit e o merge de um PR ja mesclado numa branch de release (`main` ou
   `maint/*`);
3. as regras efetivas dessa branch (as que o GitHub aplica, lidas da API)
   exigem PR, bloqueiam force push e exclusao e listam checks obrigatorios;
4. o PR tem as aprovacoes que essas regras exigem, de alguem que nao e o
   autor;
5. cada check obrigatorio terminou com sucesso NO PROPRIO commit (o run
   disparado pelo push na branch). Enquanto algum estiver rodando, o script
   espera ate o prazo; um check que falhou reprova na hora.

O commit aprovado sai em `sha` no `$GITHUB_OUTPUT`: os jobs de publicacao
conferem que estao publicando exatamente ele.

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


GITHUB_ACTIONS_APP_ID = 15368


def required_sources(rules: list[dict]) -> dict[str, int]:
    """Por check obrigatorio, o app que pode produzi-lo: o `integration_id` fixado na regra
    ou, sem ele, o GitHub Actions. Resultado de qualquer outra origem nao conta."""
    fontes: dict[str, int] = {}
    for r in rules:
        if r.get("type") != "required_status_checks":
            continue
        for c in (r.get("parameters") or {}).get("required_status_checks") or []:
            ctx = c.get("context")
            if ctx:
                fontes[ctx] = int(c.get("integration_id") or GITHUB_ACTIONS_APP_ID)
    return fontes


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


def tag_problem(event: str, ref: str) -> str | None:
    if event != "push":
        return f"evento {event!r}: release so por push de tag"
    if not ref.startswith("refs/tags/v"):
        return f"ref {ref!r} nao e uma tag v*"
    return None


def required_approvals(rules: list[dict]) -> int:
    n = 0
    for r in rules:
        if r.get("type") == "pull_request":
            n = max(n, int((r.get("parameters") or {}).get("required_approving_review_count") or 0))
    return n


def approvers(reviews: list[dict], author: str) -> list[str]:
    """Quem aprovou, pelo ultimo review de cada pessoa, sem contar o autor.
    Um `CHANGES_REQUESTED` ou `DISMISSED` posterior anula a aprovacao."""
    ultimo: dict[str, str] = {}
    for rv in sorted(reviews, key=lambda r: r.get("submitted_at") or ""):
        quem = (rv.get("user") or {}).get("login")
        estado = rv.get("state")
        if not quem or quem == author or estado == "COMMENTED":
            continue
        ultimo[quem] = estado
    return sorted(q for q, e in ultimo.items() if e == "APPROVED")


def merged_pr_for(pulls: list[dict], sha: str, branch: str) -> dict | None:
    for pr in pulls:
        if pr.get("merged_at") and pr.get("merge_commit_sha") == sha and (pr.get("base") or {}).get("ref") == branch:
            return pr
    return None


def latest_results(check_runs: list[dict], statuses: list[dict] | None = None,
                   sources: dict[str, int] | None = None) -> dict[str, tuple[str, str | None]]:
    """Por nome de check: (estado, conclusao) do check run mais recente do app esperado.

    So contam check runs do app que a regra exige (`sources`; sem entrada, o GitHub Actions).
    Commit statuses (API antiga) e check runs de outros apps sao ignorados: qualquer
    identidade com escrita no repositorio pode cria-los com o nome de um check obrigatorio
    e, se contassem, um "success" posterior apagaria uma reprovacao real. O parametro
    `statuses` fica so por compatibilidade e nao e lido."""
    por_nome: dict[str, tuple[str, tuple[str, str | None]]] = {}
    for run in check_runs:
        nome = run.get("name")
        if not nome:
            continue
        esperado = (sources or {}).get(nome, GITHUB_ACTIONS_APP_ID)
        if ((run.get("app") or {}).get("id")) != esperado:
            continue
        quando = run.get("completed_at") or run.get("started_at") or ""
        valor = (run.get("status") or "queued", run.get("conclusion"))
        if nome not in por_nome or quando >= por_nome[nome][0]:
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


def protected_branch_containing(api: Api, repo: str, sha: str) -> tuple[str, list[dict]] | str:
    """(branch, regras efetivas) da primeira branch de release protegida que
    contem o commit, ou a explicacao de por que nenhuma serve."""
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
        return nome, regras
    if not motivos:
        motivos.append("nenhuma branch de release (main, maint/*) contem o commit")
    return "; ".join(motivos)


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--repo", required=True)
    ap.add_argument("--sha", required=True)
    ap.add_argument("--ref", default=os.environ.get("GITHUB_REF", ""))
    ap.add_argument("--event", default=os.environ.get("GITHUB_EVENT_NAME", ""))
    ap.add_argument("--wait-minutes", type=float, default=90)
    ap.add_argument("--poll-seconds", type=float, default=60)
    a = ap.parse_args(argv)
    token = os.environ.get("GH_TOKEN") or os.environ.get("GITHUB_TOKEN")
    if not token:
        print("::error::GH_TOKEN ausente", file=sys.stderr)
        return 2
    api = Api(token)

    def recusa(motivo: str) -> int:
        print(f"::error::release recusada para {a.sha}: {motivo}", file=sys.stderr)
        return 1

    problema = tag_problem(a.event, a.ref)
    if problema:
        return recusa(problema)
    tag = a.ref[len("refs/tags/"):]
    alvo = api.get(f"/repos/{a.repo}/git/ref/tags/{urllib.parse.quote(tag, safe='')}")["object"]
    for _ in range(5):  # tag anotada aponta para um objeto tag
        if alvo.get("type") != "tag":
            break
        alvo = api.get(f"/repos/{a.repo}/git/tags/{alvo['sha']}")["object"]
    if alvo.get("type") != "commit" or alvo.get("sha") != a.sha:
        return recusa(f"a tag {tag} aponta para {alvo.get('sha')}, nao para o commit do run")
    origem = protected_branch_containing(api, a.repo, a.sha)
    if isinstance(origem, str):
        return recusa(origem)
    branch, regras = origem
    obrigatorios = required_contexts(regras)
    fontes = required_sources(regras)
    pr = merged_pr_for(api.paged(f"/repos/{a.repo}/commits/{a.sha}/pulls"), a.sha, branch)
    if not pr:
        return recusa(f"o commit nao e o merge de um PR mesclado em {branch}")
    autor = (pr.get("user") or {}).get("login") or ""
    aprovaram = approvers(api.paged(f"/repos/{a.repo}/pulls/{pr['number']}/reviews"), autor)
    exigidas = required_approvals(regras)
    if len(aprovaram) < exigidas:
        return recusa(f"PR #{pr['number']} tem {len(aprovaram)} aprovacao(oes); {branch} exige {exigidas}")
    print(f"tag {tag} -> {a.sha}, merge do PR #{pr['number']} em {branch}; "
          f"aprovacoes: {len(aprovaram)} (exigidas {exigidas}); checks obrigatorios: {', '.join(obrigatorios)}")
    prazo = time.monotonic() + a.wait_minutes * 60
    while True:
        runs = api.paged(f"/repos/{a.repo}/commits/{a.sha}/check-runs", "check_runs")
        veredito, itens = evaluate(obrigatorios, latest_results(runs, sources=fontes))
        if veredito == "ok":
            print("todos os checks obrigatorios passaram neste commit")
            saida = os.environ.get("GITHUB_OUTPUT")
            if saida:
                with open(saida, "a", encoding="utf-8") as f:
                    f.write(f"sha={a.sha}\n")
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
