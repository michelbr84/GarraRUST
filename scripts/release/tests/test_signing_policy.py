"""Chaves de assinatura so em job de release protegido, e assinatura de updater conferida.

So chaves descartaveis: o par das fixtures foi gerado com
`cargo tauri signer generate` para este teste e a privada nao foi guardada.
"""
from __future__ import annotations

import base64
import importlib.util
import json
import shutil
from pathlib import Path

REPO = Path(__file__).resolve().parents[3]
FIX = Path(__file__).resolve().parent / "fixtures" / "updater-sig"


def _load(name: str):
    spec = importlib.util.spec_from_file_location(name, REPO / "scripts" / "release" / f"{name}.py")
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


css = _load("check_signing_secrets")
vus = _load("verify_updater_sig")

PINNED = "actions/checkout@" + "a" * 40

RELEASE_OK = f"""
on:
  push:
    tags: ['v*']
  workflow_dispatch:
jobs:
  verify-release-commit:
    runs-on: ubuntu-latest
    steps:
      - run: echo ok
  sign:
    needs: [verify-release-commit]
    environment: release
    runs-on: ubuntu-latest
    steps:
      - uses: {PINNED}
      - name: Build and sign
        env:
          TAURI_SIGNING_PRIVATE_KEY: ${{{{ secrets.TAURI_SIGNING_PRIVATE_KEY }}}}
        run: ./scripts/build.sh
"""


def _problems(text: str, name: str = "release.yml") -> list[str]:
    return css.check_workflow(name, text)


def test_repo_workflows_keep_signing_keys_in_the_release_environment():
    assert css.main(["--root", str(REPO)]) == 0


def test_protected_release_job_passes():
    assert _problems(RELEASE_OK) == []


def test_pull_request_workflow_with_a_signing_secret_is_refused():
    text = RELEASE_OK.replace("push:\n    tags: ['v*']", "pull_request:")
    msgs = " ".join(_problems(text))
    assert "nao e so de tag" in msgs


def test_branch_push_is_not_a_release_trigger():
    text = RELEASE_OK.replace("tags: ['v*']", "branches: [main]")
    assert any("nao e so de tag" in p for p in _problems(text))


def test_secret_without_environment_is_refused():
    text = RELEASE_OK.replace("    environment: release\n", "")
    assert any("sem `environment: release`" in p for p in _problems(text))


def test_secret_without_the_release_gate_is_refused():
    text = RELEASE_OK.replace("    needs: [verify-release-commit]\n", "")
    assert any("sem depender de `verify-release-commit`" in p for p in _problems(text))


def test_job_level_secret_is_refused():
    text = RELEASE_OK.replace(
        "    runs-on: ubuntu-latest\n    steps:\n      - uses: " + PINNED,
        "    runs-on: ubuntu-latest\n    env:\n      K: ${{ secrets.TAURI_SIGNING_PRIVATE_KEY }}\n    steps:\n      - uses: " + PINNED,
    )
    assert any("`env` do job" in p for p in _problems(text))


def test_unpinned_or_cached_action_next_to_a_key_is_refused():
    unpinned = RELEASE_OK.replace(PINNED, "actions/checkout@v7")
    assert any("nao fixada por SHA" in p for p in _problems(unpinned))
    cached = RELEASE_OK.replace(
        f"      - uses: {PINNED}\n",
        f"      - uses: {PINNED}\n      - uses: actions/cache@{'b' * 40}\n"
        f"      - uses: subosito/flutter-action@{'c' * 40}\n        with:\n          cache: true\n",
    )
    msgs = " ".join(_problems(cached))
    assert "cache `actions/cache@" in msgs and "`cache: True`" in msgs


def test_secret_interpolated_into_run_is_refused():
    text = RELEASE_OK.replace("run: ./scripts/build.sh", "run: echo ${{ secrets.TAURI_SIGNING_PRIVATE_KEY }}")
    assert any("interpolado no `run:`" in p for p in _problems(text))


def test_release_environment_only_in_release_workflows():
    assert any("fora de" in p for p in _problems(RELEASE_OK, name="desktop.yml"))


def test_whole_secret_context_and_privileged_triggers_are_refused():
    text = RELEASE_OK + "\n# ${{ toJSON(secrets) }}\n"
    assert any("toJSON(secrets)" in p for p in _problems(text))
    inherit = "on: push\njobs:\n  x:\n    uses: ./.github/workflows/y.yml\n    secrets: inherit\n"
    assert any("secrets: inherit" in p for p in _problems(inherit, "x.yml"))
    prt = "on: pull_request_target\njobs:\n  x:\n    runs-on: ubuntu-latest\n    steps:\n      - run: true\n"
    assert any("pull_request_target" in p for p in _problems(prt, "x.yml"))


def test_publish_permissions_need_an_environment():
    text = "on: push\njobs:\n  x:\n    runs-on: ubuntu-latest\n    permissions:\n      packages: write\n    steps:\n      - run: true\n"
    assert any("`packages: write` sem environment" in p for p in _problems(text, "x.yml"))


def test_file_names_and_prose_are_not_secret_references():
    text = (
        "on: pull_request\njobs:\n  x:\n    runs-on: ubuntu-latest\n    steps:\n"
        "      - name: checa secrets.TAURI em texto\n"
        "        run: python3 scripts/release/check_signing_secrets.py\n"
    )
    assert _problems(text, "x.yml") == []


def test_github_token_is_not_a_signing_secret():
    text = "on: pull_request\njobs:\n  x:\n    runs-on: ubuntu-latest\n    steps:\n      - env:\n          GH_TOKEN: ${{ secrets.GITHUB_TOKEN }}\n        run: gh pr view\n"
    assert _problems(text, "x.yml") == []


# --- verify_updater_sig -------------------------------------------------------


def _conf(tmp_path: Path, pub_b64: str) -> Path:
    p = tmp_path / "tauri.conf.json"
    p.write_text(json.dumps({"plugins": {"updater": {"pubkey": pub_b64}}}), encoding="utf-8")
    return p


def _arts(tmp_path: Path) -> Path:
    d = tmp_path / "arts"
    d.mkdir()
    shutil.copy(FIX / "artefato.bin", d)
    shutil.copy(FIX / "artefato.bin.sig", d)
    return d


def _run(conf: Path, arts: Path) -> int:
    return vus.main(["--config", str(conf), "--artifacts-dir", str(arts)])


def test_signature_from_the_app_key_passes(tmp_path):
    pub = (FIX / "throwaway.pub").read_text().strip()
    assert _run(_conf(tmp_path, pub), _arts(tmp_path)) == 0


def test_signature_from_another_key_is_refused(tmp_path, capsys):
    real = json.loads((REPO / "crates/garraia-desktop/src-tauri/tauri.conf.json").read_text(encoding="utf-8"))
    conf = _conf(tmp_path, real["plugins"]["updater"]["pubkey"])
    assert _run(conf, _arts(tmp_path)) == 1
    assert "mas o app confia" in capsys.readouterr().out


def test_tampered_artifact_or_trusted_comment_is_refused(tmp_path):
    pub = (FIX / "throwaway.pub").read_text().strip()
    conf = _conf(tmp_path, pub)
    arts = _arts(tmp_path)
    (arts / "artefato.bin").write_bytes(b"outro conteudo\n")
    assert _run(conf, arts) == 1

    shutil.copy(FIX / "artefato.bin", arts / "artefato.bin")
    linhas = base64.b64decode((FIX / "artefato.bin.sig").read_text()).decode().splitlines()
    linhas[2] = linhas[2].replace("artefato.bin", "outro.bin")
    (arts / "artefato.bin.sig").write_text(base64.b64encode(("\n".join(linhas) + "\n").encode()).decode())
    assert _run(conf, arts) == 1


def test_no_signature_or_missing_artifact_is_refused(tmp_path):
    pub = (FIX / "throwaway.pub").read_text().strip()
    conf = _conf(tmp_path, pub)
    vazio = tmp_path / "vazio"
    vazio.mkdir()
    assert _run(conf, vazio) == 1
    arts = _arts(tmp_path)
    (arts / "artefato.bin").unlink()
    assert _run(conf, arts) == 1
