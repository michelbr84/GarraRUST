# AGENTS.md

## Cursor Cloud specific instructions

### Project overview

GarraIA is a multi-crate Rust workspace (`edition = "2024"`, `rust-version = "1.97"`). The main binary is `garraia-cli` (the binary itself is called `garra`); the HTTP/WS gateway lives in `garraia-gateway`.

### Build, lint, and test

- **Build all**: `cargo build --workspace --exclude garraia-desktop`
- **Build a single crate**: `cargo build -p garraia-gateway`
- **Test a single crate**: `cargo test -p garraia-gateway`
- **Test all**: `cargo test --workspace --exclude garraia-desktop`
- **Lint**: `cargo clippy --workspace --exclude garraia-desktop --all-targets -- -D warnings`
- **Format check**: `cargo fmt --all -- --check`

**Always pass `--exclude garraia-desktop`.** Its `build.rs` needs the
GTK/glib system libraries and a Windows sidecar binary that a clean machine
does not have, so a plain `--workspace` fails on something unrelated to your
change. CI excludes it for the same reason (`.github/workflows/ci.yml`);
desktop is built separately via `scripts/build-installer.ps1`.

Note the package name: the CLI crate is `garraia` (binary `garra`), **not**
`garraia-cli` — `cargo test -p garraia-cli` fails with "did not match any
packages".

### Notes

- The workspace uses `edition = "2024"` and declares `rust-version = "1.97"` (bumped from 1.96; the reason is recorded inline in `Cargo.toml` next to the pin). The VM ships with a new enough toolchain.
- No external services (databases, Redis, etc.) are required for building or running tests; SQLite is bundled via `rusqlite` with the `bundled` feature.
- The gateway integration tests start their own ephemeral HTTP/WS servers on random ports — no manual server startup is needed.
- The `garraia-gateway` crate depends on many workspace crates; initial compilation can take ~45 s.
- Changelog fragments live in `changelog.d/<section>/<issue>-<slug>.md`. Never invent the number: open the GitHub issue first and use its real number. A fragment once shipped as `1748-...` while #1748 was an unrelated, already-merged PR (#1750).

## Rules for AI agents working on this repository

- Work through pull requests. Never push to `main` or `maint/**` directly, never
  force push a branch that others use, and never edit history to hide what was
  published.
- Do not change rulesets, branch protection, environments, Actions settings,
  secrets, collaborators or other repository settings, even if your credential
  allows it. Ask the owner.
- Do not approve your own pull request, a pull request opened by another agent
  for the same task, or a pending deployment of the `release` environment.
- Do not create, move or delete `v*` tags, and do not dispatch `release.yml` or
  `deploy.yml`. Prepare the release pull request; the owner tags and approves.
- Changes to `.github/workflows/`, `scripts/release/` and `SECURITY.md` change
  how releases are protected: say so in the pull request description.
- Never reference a signing or publishing secret (`TAURI_SIGNING_*`,
  `ANDROID_KEY*`, registry tokens) outside a job of `release.yml`/`deploy.yml`
  that runs in the `release` environment after `verify-release-commit`. CI for
  pull requests signs with a throwaway key (`scripts/ci/ephemeral-updater-key.sh`)
  or the debug keystore. `scripts/release/check_signing_secrets.py` enforces this.
- Write to GitHub only with the agents' GitHub App tokens (1 hour, one
  repository) from the local token issuer, never with the owner's login or a
  personal token. The App cannot edit workflow files: a change under
  `.github/workflows/` is proposed in the pull request description and applied
  by the owner.
- Merge policy (owner's permanent decision): zero required human approvals.
  Enable auto-merge on your authorised pull request with the App; it lands when
  every required check passes. Never disable, skip, forge or work around a
  required check to get a merge. Keep `main` green: a regression gets an issue
  and a fix or revert pull request, never a direct push. Merge is not release:
  tags, the `release` environment and signing stay with the owner.
- CI infrastructure availability (owner's permanent decision, 2026-12-09): a
  job GitHub could not give a runner (for example macOS, "not acquired by
  Runner") gets up to 2 automatic retries and then a note on the pull request;
  it never blocks a merge forever and is never reported as passed. A real code
  or security failure blocks through the required checks. Since 2026-12-10 no
  macOS check is required (no merge may depend on the owner's computer): macOS
  jobs still run, a real macOS failure is reported (PR check, `macOS gate`) and,
  on `main`/`maint/**`, the `regression-watch` job opens a `regression` issue to
  fix by pull request. Say "not tested" when a test did not run. Policy:
  [docs/ci/disponibilidade-de-infraestrutura.md](docs/ci/disponibilidade-de-infraestrutura.md).
- Never print, log or commit a credential. Use fictitious data in tests.
- The access model and its current limits are described in
  [docs/releasing.md](docs/releasing.md#agentes-e-credenciais).

