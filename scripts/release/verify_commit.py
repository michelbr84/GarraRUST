#!/usr/bin/env python3
"""Trava de release: o commit que vai ser publicado passou pelos gates.

O `release.yml` e o `deploy.yml` rodam para qualquer tag `v*` empurrada, e uma
tag pode apontar para qualquer commit. Este script e o primeiro job dos dois;
todos os outros dependem dele. Ele so aprova quando TODAS as evidencias abaixo
existem — evidencia ausente reprova:

1. o evento e o push de uma tag `v*` e a tag aponta exatamente para o commit
   do run. `workflow_dispatch` com `publish` ligado e recusado: ele criaria
   a tag no proprio run. `workflow_dispatch` sem `publish` e **staging**
   (#2413): aprova o commit da branch pedida (existe no remoto e e o HEAD
   dela; numa branch de release, exige os checks obrigatorios dela no proprio
   commit) sem pedir tag, PR mesclado ou Release — nada e publicado;
2. o commit e o merge de um PR ja mesclado numa branch de release (`main` ou
   `maint/*`);
3. as regras efetivas dessa branch (as que o GitHub aplica, lidas da API)
   exigem PR, bloqueiam force push e exclusao e listam checks obrigatorios;
4. o PR tem as aprovacoes que essas regras exigem, de alguem que nao e o
   autor;
5. cada check obrigatorio terminou com sucesso NO PROPRIO commit (o run
   disparado pelo push na branch). Enquanto algum estiver rodando, o script
   espera ate o prazo; um check que falhou reprova na hora.

6. criterios PROPRIOS da release, independentes da lista de checks
   obrigatorios da branch (decisao do proprietario, 2026-12-10: o merge e a
   publicacao tem criterios separados). Alem dos obrigatorios da branch, a
   release sempre exige `RELEASE_CHECKS` (testes Linux/Windows, formato,
   clippy e os checks de seguranca) e classifica os jobs macOS do CI no
   proprio commit:
     PASS                        -> publica;
     INFRASTRUCTURE_UNAVAILABLE  -> publica, com observacao (falta de runner
                                    comprovada: cancelado, nunca rodou e a
                                    anotacao "not acquired by Runner");
     CODE_FAILURE                -> recusa: corrigir antes de publicar;
     SECURITY_FAILURE            -> recusa (check de seguranca reprovado);
     CONFIGURATION_FAILURE       -> recusa: job esperado ausente ou conclusao
                                    inesperada, investigar e corrigir;
     NOT_TESTED                  -> recusa: cancelado sem prova de falta de
                                    runner; reexecute o CI deste commit;
     PENDING                     -> espera ate o prazo; depois, recusa.
   Teste nao executado nunca conta como aprovado. Assim, tirar o macOS dos
   checks obrigatorios de merge nao deixa uma falha macOS conhecida virar
   release assinada.

O commit aprovado sai em `sha` no `$GITHUB_OUTPUT`: os jobs de publicacao
conferem que estao publicando exatamente ele. `macos` traz a classe macOS e
`macos_note`, quando nao vazio, a observacao que entra nas notas da release.

`success`, `neutral` e `skipped` contam como sucesso nos checks gerais, o
mesmo criterio que o GitHub usa para liberar o merge; nos jobs macOS so
`success` e PASS.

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

# Criterios proprios da release (item 6 acima). Checks que rodam em todo push
# de main e maint/**; somam-se aos obrigatorios da branch.
RELEASE_CHECKS = (
    "Format Check",
    "Clippy Linting",
    "Test (ubuntu-latest)",
    "Test (windows-latest)",
    "Unit tests (windows-latest)",
    "Security Gate (BOLA & Tenant Isolation)",
    "Secret Scan (gitleaks)",
    "cargo-deny",
    "Security Audit",
)
SECURITY_CHECKS = frozenset({
    "Security Gate (BOLA & Tenant Isolation)", "Secret Scan (gitleaks)", "cargo-deny", "Security Audit",
    "Analyze (rust)", "Analyze (actions)", "Analyze (javascript-typescript)",
})
MACOS_CHECKS = ("Unit tests (macos-latest)", "Test (macos-latest)", "Orphan-process guards (macos-latest)")
NOT_ACQUIRED = "not acquired by Runner"
MACOS_NOTE = ("macOS runtime validation is pending due to GitHub Actions runner availability: "
              "{jobs} could not get a runner for this commit. Additional validation on macOS will follow.")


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


def gate_mode(event: str, publish: bool | None) -> tuple[str, str | None]:
    """Como o portao trata o evento: (`release`, None), (`staging`, None) ou o motivo da recusa.

    Publicar continua exigindo push de tag (`release`, o caminho completo). O
    `workflow_dispatch` so vale como **staging** e so com `publish` desmarcado:
    ele constroi o commit da branch e deixa os artefatos como artifacts do run,
    sem tag, Release ou mudanca do canal (#2413). Dispatch com `publish` ligado
    e recusado — publicar por dispatch criaria a tag no proprio run.

    `publish=None` (o workflow nao passou `--publish`) tambem recusa: o
    `deploy.yml` usa esta mesma trava e o que vem depois dela publica a imagem.
    Staging e opcao explicita de quem so constroi, nunca o default.
    """
    if event == "push":
        return "release", None
    if event == "workflow_dispatch":
        if publish is None:
            return "", "workflow_dispatch sem --publish: este workflow so roda por push de tag v*"
        if publish:
            return "", "workflow_dispatch com publish ligado: publicacao so por push de tag v*"
        return "staging", None
    return "", f"evento {event!r}: release so por push de tag (ou staging por workflow_dispatch sem publish)"


def staging_branch(api: "Api", repo: str, sha: str, ref: str) -> tuple[str, list[dict]] | str:
    """(branch, regras efetivas) do staging, ou a explicacao de por que ele nao vale.

    O dispatch roda no HEAD da branch pedida; o portao exige que esse HEAD seja
    o commit do run (nada de construir um commit que o remoto nao tem) e le as
    regras da branch para, sendo ela de release, exigir os checks dela no
    proprio commit. Nunca pede tag, PR mesclado ou Release.
    """
    if not ref.startswith("refs/heads/"):
        return f"ref {ref!r}: staging roda a partir de uma branch"
    branch = ref[len("refs/heads/"):]
    q = urllib.parse.quote(branch, safe="")
    try:
        dados = api.get(f"/repos/{repo}/git/ref/heads/{q}")
    except urllib.error.HTTPError as e:
        if e.code == 404:
            return f"branch {branch!r} nao existe no remoto"
        raise
    head = dados.get("object") or {} if isinstance(dados, dict) else {}
    if head.get("sha") != sha:
        return f"a branch {branch} esta em {head.get('sha')}, nao no commit do run ({sha})"
    try:
        api.get(f"/repos/{repo}/commits/{sha}")
    except urllib.error.HTTPError as e:
        if e.code == 404:
            return f"commit {sha} nao existe no remoto"
        raise
    if not is_release_branch(branch):
        return branch, []
    regras = api.get(f"/repos/{repo}/rules/branches/{q}")
    if not isinstance(regras, list):
        return f"regras da branch {branch} nao podem ser lidas"
    return branch, regras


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


def latest_runs(check_runs: list[dict]) -> dict[str, dict]:
    """Por nome: o check run mais recente do GitHub Actions (objeto inteiro)."""
    por_nome: dict[str, dict] = {}
    for run in check_runs:
        nome = run.get("name")
        if not nome or ((run.get("app") or {}).get("id")) != GITHUB_ACTIONS_APP_ID:
            continue
        quando = run.get("completed_at") or run.get("started_at") or ""
        atual = por_nome.get(nome)
        if atual is None or quando >= (atual.get("completed_at") or atual.get("started_at") or ""):
            por_nome[nome] = run
    return por_nome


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


def release_required(branch_required: list[str]) -> list[str]:
    """Checks gerais que a release exige: os obrigatorios da branch mais os proprios
    da release, sem os jobs macOS (classificados a parte). Remover um check da
    branch nao o remove da release."""
    return [c for c in dict.fromkeys([*branch_required, *RELEASE_CHECKS]) if c not in MACOS_CHECKS]


def classify_macos(run: dict | None, job: dict | None, annotations: list[str]) -> tuple[str, str]:
    """Classe de um job macOS no commit da release: (classe, detalhe).

    `run` e o check run mais recente com esse nome (do GitHub Actions), `job` o
    job correspondente (API de Actions: runner e steps) e `annotations` as
    mensagens do check run. Puro: sem rede."""
    if run is None:
        return "CONFIGURATION_FAILURE", "job ausente no CI deste commit"
    status, conclusao = run.get("status") or "queued", run.get("conclusion")
    if status != "completed":
        return "PENDING", status
    if conclusao == "success":
        return "PASS", ""
    if conclusao in ("failure", "timed_out"):
        return "CODE_FAILURE", conclusao
    if conclusao == "cancelled":
        nunca_rodou = job is not None and not job.get("runner_name") and not job.get("steps")
        if nunca_rodou and any(NOT_ACQUIRED in a for a in annotations):
            return "INFRASTRUCTURE_UNAVAILABLE", "nenhum runner aceitou o job (anotacao do GitHub)"
        return "NOT_TESTED", "cancelado sem prova de falta de runner; reexecute o CI deste commit"
    return "CONFIGURATION_FAILURE", f"conclusao inesperada: {conclusao}"


def release_verdict(general: tuple[str, list[str]], macos: dict[str, tuple[str, str]]) -> tuple[str, list[str], str]:
    """Veredito final da release: (`ok`|`fail`|`wait`, itens, observacao macOS).

    `general` e o resultado de `evaluate` nos checks gerais; `macos` a classe de
    cada job macOS. Falha em qualquer lado reprova; pendencia espera; falta de
    runner comprovada no macOS publica com observacao."""
    veredito, itens = general
    falhas = [f"{n}: {c} ({d})" for n, (c, d) in macos.items()
              if c in ("CODE_FAILURE", "SECURITY_FAILURE", "CONFIGURATION_FAILURE", "NOT_TESTED")]
    pendentes = [f"{n}: PENDING ({d})" for n, (c, d) in macos.items() if c == "PENDING"]
    sem_runner = [n for n, (c, _) in macos.items() if c == "INFRASTRUCTURE_UNAVAILABLE"]
    if veredito == "fail" or falhas:
        rotulados = [(f"SECURITY_FAILURE: {i}" if i.split(":", 1)[0] in SECURITY_CHECKS else f"CODE_FAILURE: {i}")
                     for i in (itens if veredito == "fail" else [])]
        return "fail", rotulados + falhas, ""
    if veredito == "wait" or pendentes:
        return "wait", (itens if veredito == "wait" else []) + pendentes, ""
    nota = MACOS_NOTE.format(jobs=", ".join(sem_runner)) if sem_runner else ""
    return "ok", [], nota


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
    ap.add_argument("--publish", default=None,
                    help="input publish do workflow_dispatch: false = staging (#2413); "
                         "ausente ou outro valor = dispatch recusado")
    a = ap.parse_args(argv)
    publicar = {"true": True, "false": False}.get((a.publish or "").strip().lower())
    token = os.environ.get("GH_TOKEN") or os.environ.get("GITHUB_TOKEN")
    if not token:
        print("::error::GH_TOKEN ausente", file=sys.stderr)
        return 2
    api = Api(token)

    def recusa(motivo: str) -> int:
        print(f"::error::release recusada para {a.sha}: {motivo}", file=sys.stderr)
        return 1

    modo, problema = gate_mode(a.event, publicar)
    if modo == "release":
        problema = tag_problem(a.event, a.ref)
    if problema:
        return recusa(problema)
    macos: dict[str, tuple[str, str]] = {}
    if modo == "release":
        tag = a.ref[len("refs/tags/"):]
        dados = api.get(f"/repos/{a.repo}/git/ref/tags/{urllib.parse.quote(tag, safe='')}")
        alvo = dados.get("object") or {} if isinstance(dados, dict) else {}
        for _ in range(5):  # tag anotada aponta para um objeto tag
            if alvo.get("type") != "tag":
                break
            anotada = api.get(f"/repos/{a.repo}/git/tags/{alvo['sha']}")
            alvo = anotada.get("object") or {} if isinstance(anotada, dict) else {}
        if alvo.get("type") != "commit" or alvo.get("sha") != a.sha:
            return recusa(f"a tag {tag} aponta para {alvo.get('sha')}, nao para o commit do run")
        origem = protected_branch_containing(api, a.repo, a.sha)
        if isinstance(origem, str):
            return recusa(origem)
        branch, regras = origem
        da_branch = required_contexts(regras)
        fontes = required_sources(regras)
        obrigatorios = release_required(da_branch)  # item 6: criterios proprios da release
        pr = merged_pr_for(api.paged(f"/repos/{a.repo}/commits/{a.sha}/pulls"), a.sha, branch)
        if not pr:
            return recusa(f"o commit nao e o merge de um PR mesclado em {branch}")
        autor = (pr.get("user") or {}).get("login") or ""
        aprovaram = approvers(api.paged(f"/repos/{a.repo}/pulls/{pr['number']}/reviews"), autor)
        exigidas = required_approvals(regras)
        if len(aprovaram) < exigidas:
            return recusa(f"PR #{pr['number']} tem {len(aprovaram)} aprovacao(oes); {branch} exige {exigidas}")
        print(f"tag {tag} -> {a.sha}, merge do PR #{pr['number']} em {branch}; "
              f"aprovacoes: {len(aprovaram)} (exigidas {exigidas}); checks exigidos pela release: "
              f"{', '.join(obrigatorios)}; macOS classificado: {', '.join(MACOS_CHECKS)}")
    else:
        origem = staging_branch(api, a.repo, a.sha, a.ref)
        if isinstance(origem, str):
            return recusa(origem)
        branch, regras = origem
        fontes = required_sources(regras) if is_release_branch(branch) else {}
        obrigatorios = required_contexts(regras) if is_release_branch(branch) else []
        if is_release_branch(branch):
            problema_regras = rules_problem(regras)
            if problema_regras:
                return recusa(f"branch de release {branch} sem a protecao exigida ({problema_regras})")
        print(f"staging por workflow_dispatch sem publish: branch {branch}, commit {a.sha}; "
              f"sem tag, Release ou canal estavel; checks obrigatorios da branch: "
              f"{', '.join(obrigatorios) or 'nenhum (branch que nao e de release)'}")
    prazo = time.monotonic() + a.wait_minutes * 60
    while True:
        runs = api.paged(f"/repos/{a.repo}/commits/{a.sha}/check-runs", "check_runs")
        geral = evaluate(obrigatorios, latest_results(runs, sources=fontes))
        if modo == "release":
            macos = {}
            ultimos = latest_runs(runs)
            for nome in MACOS_CHECKS:
                run = ultimos.get(nome)
                job, notas = None, []
                if run is not None and run.get("status") == "completed" and run.get("conclusion") == "cancelled":
                    bruto = api.get(f"/repos/{a.repo}/actions/jobs/{run['id']}")
                    job = bruto if isinstance(bruto, dict) else None
                    notas = [x.get("message") or "" for x in api.paged(f"/repos/{a.repo}/check-runs/{run['id']}/annotations")]
                macos[nome] = classify_macos(run, job, notas)
            veredito, itens, nota = release_verdict(geral, macos)
        else:
            veredito, itens, nota = geral[0], geral[1], ""
        if veredito == "ok":
            if modo == "release":
                classes = sorted({c for c, _ in macos.values()})
                classe = "PASS" if classes == ["PASS"] else "INFRASTRUCTURE_UNAVAILABLE"
                print(f"checks exigidos aprovados neste commit; macOS: {classe}")
            else:
                classe = "STAGING"
                print("staging aprovado neste commit; nada foi publicado")
            if nota:
                print(f"::warning::{nota}")
            saida = os.environ.get("GITHUB_OUTPUT")
            if saida:
                with open(saida, "a", encoding="utf-8") as f:
                    f.write(f"sha={a.sha}\nmacos={classe}\nmacos_note={nota}\n")
            resumo = os.environ.get("GITHUB_STEP_SUMMARY")
            if resumo:
                with open(resumo, "a", encoding="utf-8") as f:
                    f.write("| job macOS | classe | detalhe |\n|---|---|---|\n")
                    f.writelines(f"| {n} | {c} | {d or '-'} |\n" for n, (c, d) in macos.items())
            return 0
        if veredito == "fail":
            print("::error::release recusada: " + "; ".join(itens), file=sys.stderr)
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
