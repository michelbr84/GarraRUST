#!/usr/bin/env python3
"""Recusa workflow que entrega chave de assinatura ou credencial de publicacao a codigo nao aprovado.

A chave do updater Tauri e a keystore Android assinam o que os apps ja
instalados aceitam como atualizacao autentica. Elas so podem chegar a jobs
que (docs/releasing.md, secao 0.5):

1. declaram `environment: release` -- o environment so libera os secrets para
   tag `v*` e depois da aprovacao do dono;
2. estao num workflow disparado so por tag (`push: tags`), com
   `workflow_dispatch` tolerado porque o environment recusa branch;
3. dependem do `verify-release-commit` (a trava de release);
4. recebem o secret no `env:` do step que assina, nunca no `env:` do job ou
   do workflow, onde todo step e toda action o veriam;
5. so usam action local (`./`) ou fixada por SHA de 40 hex;
6. nao restauram cache (um cache gravado por outra execucao roda codigo de
   outra origem ao lado da chave).

Em qualquer workflow: nada de `secrets: inherit`, `toJSON(secrets)`,
`secrets[...]`, `pull_request_target` nem `workflow_run`, e as permissoes de
publicacao (`packages`, `attestations`, `id-token`: write) so existem em job
com environment.

O `GITHUB_TOKEN` e o unico secret livre: suas permissoes sao declaradas por
job e ele expira com a execucao.

Este check pega regressao no PR (foi um PR que levou a chave para o CI de PR,
#1568). Quem impede um agente mal-intencionado e o environment, que o GitHub
aplica fora do workflow: um PR pode apagar este arquivo, mas nao recebe o
secret. Uso: python3 scripts/release/check_signing_secrets.py [--root DIR]
"""
from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

import yaml

RELEASE_ENVIRONMENT = "release"
GUARD_JOB = "verify-release-commit"
# Workflows que podem usar o environment de release.
RELEASE_WORKFLOWS = {"release.yml", "deploy.yml"}
FREE_SECRETS = {"GITHUB_TOKEN"}
PUBLISH_PERMISSIONS = ("packages", "attestations", "id-token")
SHA_PIN = re.compile(r"^[^@\s]+@[0-9a-f]{40}$")
# So dentro de expressoes `${{ ... }}`: `secrets.X` solto no texto e prosa ou
# nome de arquivo (ex.: check_signing_secrets.py), nao um secret.
EXPRESSION = re.compile(r"\$\{\{(.*?)\}\}", re.S)
SECRET_REF = re.compile(r"(?<![\w.])secrets\.([A-Za-z_][A-Za-z0-9_]*)")
FORBIDDEN_TEXT = (
    (re.compile(r"secrets\s*:\s*inherit"), "`secrets: inherit` entrega todos os secrets"),
    (re.compile(r"toJSON\(\s*secrets\s*\)", re.I), "`toJSON(secrets)` serializa todos os secrets"),
    (re.compile(r"secrets\s*\["), "acesso dinamico `secrets[...]`"),
)
FORBIDDEN_TRIGGERS = {
    "pull_request_target": "roda com os secrets do repositorio em evento de PR",
    "workflow_run": "herda contexto privilegiado de outra execucao",
}
CACHE_ACTIONS = ("actions/cache", "swatinem/rust-cache", "./.github/actions/swagger-ui-cache")


def _triggers(wf: dict) -> dict:
    # PyYAML le a chave `on` como True (YAML 1.1).
    on = wf.get("on", wf.get(True))
    if isinstance(on, str):
        return {on: None}
    if isinstance(on, list):
        return {t: None for t in on}
    return on or {}


def _secrets_in(value) -> set[str]:
    if not value:
        return set()
    text = value if isinstance(value, str) else yaml.safe_dump(value)
    found = set()
    for expr in EXPRESSION.findall(text):
        found |= set(SECRET_REF.findall(expr))
    return found - FREE_SECRETS


def _environment(job: dict) -> str | None:
    env = job.get("environment")
    if isinstance(env, dict):
        env = env.get("name")
    return env if isinstance(env, str) else None


def _needs(job: dict) -> list[str]:
    needs = job.get("needs") or []
    return [needs] if isinstance(needs, str) else list(needs)


def _only_tag_pushes(triggers: dict) -> bool:
    for name, cfg in triggers.items():
        if name == "workflow_dispatch":
            continue
        if name != "push" or not isinstance(cfg, dict):
            return False
        if set(cfg) - {"tags"} or not cfg.get("tags"):
            return False
    return bool(triggers)


def check_workflow(name: str, text: str) -> list[str]:
    problems: list[str] = []
    for pattern, why in FORBIDDEN_TEXT:
        if pattern.search(text):
            problems.append(f"{name}: {why}")
    wf = yaml.safe_load(text) or {}
    triggers = _triggers(wf)
    for trig, why in FORBIDDEN_TRIGGERS.items():
        if trig in triggers:
            problems.append(f"{name}: gatilho `{trig}` proibido ({why})")
    for where in ("env", "defaults"):
        leaked = _secrets_in(wf.get(where))
        if leaked:
            problems.append(f"{name}: secret no `{where}` do workflow: {sorted(leaked)}")
    tag_only = _only_tag_pushes(triggers)
    for job_id, job in (wf.get("jobs") or {}).items():
        where = f"{name}:{job_id}"
        env_name = _environment(job)
        perms = job.get("permissions") or {}
        if isinstance(perms, dict):
            for p in PUBLISH_PERMISSIONS:
                if perms.get(p) == "write" and not env_name:
                    problems.append(f"{where}: `{p}: write` sem environment")
        if job.get("secrets"):
            problems.append(f"{where}: `secrets:` repassado a workflow reutilizavel")
        if env_name == RELEASE_ENVIRONMENT and name not in RELEASE_WORKFLOWS:
            problems.append(f"{where}: environment `{RELEASE_ENVIRONMENT}` fora de {sorted(RELEASE_WORKFLOWS)}")
        if _secrets_in(job.get("env")):
            problems.append(f"{where}: secret no `env` do job (todo step o ve); use o `env` do step que assina")
        steps = job.get("steps") or []
        used = set()
        for step in steps:
            for key in ("env", "with", "run", "if"):
                used |= _secrets_in(step.get(key))
        used |= _secrets_in(job.get("with")) | _secrets_in(job.get("if")) | _secrets_in(job.get("env"))
        if not used:
            continue
        if env_name != RELEASE_ENVIRONMENT:
            problems.append(f"{where}: usa {sorted(used)} sem `environment: {RELEASE_ENVIRONMENT}`")
        if not tag_only:
            problems.append(f"{where}: usa {sorted(used)} num workflow que nao e so de tag ({sorted(map(str, triggers))})")
        if GUARD_JOB not in _needs(job):
            problems.append(f"{where}: usa {sorted(used)} sem depender de `{GUARD_JOB}`")
        for step in steps:
            if _secrets_in(step.get("run")):
                problems.append(f"{where}: secret interpolado no `run:` (vai para o script); passe pelo `env` do step")
            if _secrets_in(step.get("with")) and not str(step.get("uses", "")).startswith("./"):
                problems.append(f"{where}: secret no `with:` de action de terceiros `{step.get('uses')}`")
            uses = step.get("uses")
            if uses and not uses.startswith("./") and not SHA_PIN.match(uses):
                problems.append(f"{where}: action `{uses}` nao fixada por SHA num job com chave")
            if uses and any(str(uses).lower().startswith(c) for c in CACHE_ACTIONS):
                problems.append(f"{where}: cache `{uses}` num job com chave")
            cache_input = (step.get("with") or {}).get("cache")
            if cache_input not in (None, False, "false", ""):
                problems.append(f"{where}: `cache: {cache_input}` em `{uses}` num job com chave")
    return problems


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--root", default=str(Path(__file__).resolve().parents[2]))
    args = ap.parse_args(argv)
    wf_dir = Path(args.root) / ".github" / "workflows"
    problems: list[str] = []
    for path in sorted(wf_dir.glob("*.y*ml")):
        problems += check_workflow(path.name, path.read_text(encoding="utf-8"))
    for p in problems:
        print(f"::error ::{p}")
    if problems:
        print(f"{len(problems)} problema(s): chave de assinatura ao alcance de codigo nao aprovado.")
        return 1
    print(f"ok: {len(list(wf_dir.glob('*.y*ml')))} workflows; secrets so em jobs de release protegidos")
    return 0


if __name__ == "__main__":
    sys.exit(main())
