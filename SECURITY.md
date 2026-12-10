# Security Policy

## Supported Versions

|Version|Supported|
|-|-|
|latest|Yes|

## Reporting a Vulnerability

**Please do NOT report security vulnerabilities via public GitHub issues.**

Instead, use one of the following:

* **GitHub Private Vulnerability Reporting (preferred):**
  https://github.com/michelbr84/GarraRUST/security/advisories/new
* **Email:** security@garraia.org

### What to include

* A description of the vulnerability and its potential impact
* Steps to reproduce the issue
* Any relevant logs, config, or code snippets (redact any real credentials)

### What to expect

* **Acknowledgement:** within 48 hours
* **Initial assessment:** within 5 business days
* **Patch timeline:** within 14 days for critical, 30 days for others
* **Credit:** reporters credited in release notes unless they prefer anonymity

## Security Features

GarraIA is built with security as a core requirement:

* AES-256-GCM encrypted credential vault (never plaintext on disk)
* Argon2id (RFC 9106, m=64 MiB, t=3, p=4) for new credentials; PBKDF2-HMAC-SHA256 lazy
  upgrade path for legacy hashes (transactional under `FOR NO KEY UPDATE`)
* JWT HS256 access tokens with explicit algorithm-confusion guards; opaque refresh
  tokens fingerprinted with a separate HMAC-SHA256 secret
* Multi-tenant isolation in `garraia-workspace`: 36 tables under FORCE RLS, plus
  dedicated `garraia_login` / `garraia_signup` Postgres roles fronted by typed
  `LoginPool` / `SignupPool` newtypes (raw `PgPool` access forbidden in auth paths)
* Authentication required by default on the WebSocket gateway and the REST `/v1/*`
  surface
* Per-channel user allowlists with pairing codes
* Prompt injection detection and input sanitization
* WASM sandboxing for optional plugins
* Localhost-only binding by default (127.0.0.1, not 0.0.0.0)
* SHA-256 verified self-updates
* GitHub secret-scanning push protection enabled on this repository

The posture above is the `standard` execution profile. A second, opt-in
profile — `isolated-pod` (`execution.profile` / `GARRAIA_EXECUTION_PROFILE`,
[ADR 0024](docs/adr/0024-perfis-de-execucao-isolated-pod.md)) — is for a
disposable pod the operator controls: full power inside the pod for the
declared WhatsApp owner in 1:1 chats, no implicit access outside it. It is
never inferred from container markers, an invalid value refuses to boot, and
it does not isolate a mounted host filesystem, the Docker socket or host
secrets. Details and the list of what is **not** isolated:
[`docs/execution-profiles.md`](docs/execution-profiles.md).

## Release integrity and agent access

How a release is protected, including against automated contributors (AI
agents) that work on this repository:

- **Protected branches.** `main` and the maintenance lines `maint/**` accept
  changes only through pull requests, with the required status checks green,
  no force push, no deletion and no bypass for anyone. `maint/**` additionally
  requires the CodeQL analyses.
- **Protected release tags.** Only repository administrators can create, move
  or delete `v*` tags.
- **Release gate.** The first job of `release.yml` and `deploy.yml`
  (`scripts/release/verify_commit.py`) publishes nothing unless: the run comes
  from a pushed `v*` tag that points at the run's commit; that commit is the
  merge of a merged pull request into `main` or `maint/*`; the branch's
  effective rules require pull requests and status checks; the pull request
  has the approvals those rules require from someone other than its author;
  and every required check passed on that exact commit. Missing evidence fails
  the release.
- **Approval before publication.** Jobs that publish (GitHub Release, container
  image) run in the `release` environment, which waits for a required
  reviewer. Builds run first and stay as workflow artifacts until then. The
  published commit is re-checked against the one the gate approved, and every
  asset is verified against its checksum before upload.
- **GitHub Actions cannot approve pull requests** in this repository.
- **Signing keys live only in the `release` environment.** The desktop
  updater key and the Android keystore are environment secrets: only `v*` tag
  runs that passed the release gate and the owner's approval receive them, and
  only in the step that signs. Pull requests, branches and development CI never
  do: desktop pull request builds sign with a throwaway key generated on the
  runner, and Android CI builds use the debug keystore. Jobs that sign use
  actions pinned by commit SHA and no caches, and the release refuses updater
  signatures that do not verify against the public key the installed apps
  trust. `scripts/release/check_signing_secrets.py` fails a pull request that
  would hand a signing secret to any other job. Details:
  [docs/releasing.md](docs/releasing.md#chaves-de-assinatura-e-credenciais-de-publicacao).
- **The release gate trusts only GitHub Actions results.** Required checks of
  `main` and `maint/**` count only when produced by GitHub Actions, and the
  release gate ignores commit statuses and check runs from any other app, so a
  status posted with any write credential cannot replace a failed check.
- **Merges are automated, releases are not.** By the owner's permanent decision,
  pull requests need no human approval: they merge automatically once every
  required check passes (CI, tests, Security Gate, CodeQL, gitleaks, cargo-deny,
  cargo-audit, signing-secret policy), all pinned to GitHub Actions. Publishing a
  signed release still needs an admin-created tag, the release gate and the
  owner's approval of the `release` environment.
- **A missing runner is never a pass, and never a permanent block.** A job that
  GitHub could not place on a runner (for example macOS) gets up to two
  automatic retries; after that the informational `macOS gate` check is
  `neutral` (not validated) and the pull request gets a note. Since 2026-12-10
  no macOS check is required, so that no merge depends on the owner's
  computer: a real macOS failure is reported, not blocked, and on `main` the
  `regression-watch` CI job opens a `regression` issue. A real failure in any
  required check keeps blocking. See
  `docs/ci/disponibilidade-de-infraestrutura.md`, section 8.
- **Every tag is admin-only**, not only `v*`: no other identity can create,
  move or delete a tag, and therefore cannot publish a release on one.
- **Signing keys have an offline, encrypted backup** held disconnected by the
  owner; the passphrase is not stored with it. Recovery and rotation:
  [docs/security/credential-management.md](docs/security/credential-management.md).
- **Agents work with their own, non-administrative identity.** Development
  agents may read the repository, push development branches, open and update
  issues and pull requests, read CI results and answer reviews. They must not
  hold credentials that can change rulesets, environments, secrets or
  repository settings, approve their own work, approve a release deployment,
  or create release tags. The strategy and its current status are in
  [docs/releasing.md](docs/releasing.md#agentes-e-credenciais).

## Scope

**In scope:**

* garraia-security crate (credential vault, allowlists, pairing)
* garraia-auth crate (RBAC role/permission table, JWT, password hashing, refresh tokens)
* garraia-gateway crate (WebSocket, HTTP API, REST `/v1/*`, auth, tus upload endpoints)
* garraia-workspace crate (multi-tenant Postgres + pgvector schema, FORCE RLS, BYPASSRLS roles)
* garraia-storage crate (object storage trait, LocalFs / S3-compatible backends, tus 1.0)
* garraia-cli crate `migrate workspace` flow (SQLite → Postgres user/identity hash reassembly)
* garraia-channels crate `whatsapp_linked` module and the Node/Baileys bridge in `bridge/whatsapp/`
  (encrypted session store, stdio protocol, stderr redaction, child-process supervision)
* garraia-hardware crate (R0-R5 risk gate, skill risk elevation) and the `device_*` tools in garraia-agents
* install.sh and the self-update mechanism
* Prompt injection or sandbox escape in the agent runtime
* Credential leakage in any channel (Telegram, Discord, Slack, WhatsApp, iMessage)
* Plugin/WASM sandbox escapes
* Cross-tenant data exposure (RLS bypass, broken `Principal` extractor, missing
  `WITH CHECK` enforcement on writes)

**Out of scope:**

* Vulnerabilities in third-party dependencies (report upstream, then notify us)
* Issues requiring physical access to the host machine
* Denial of service requiring high traffic volume

## Disclosure Policy

We follow responsible disclosure. Please:

1. Give us reasonable time to patch before public disclosure
2. Do not access or modify other users data
3. Do not degrade service availability during testing

We will not pursue legal action against researchers acting in good faith.

