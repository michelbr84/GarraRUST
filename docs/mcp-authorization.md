# Agent tools: mandatory isolation and MCP authorization

How Garra decides which tools an agent turn may have, on every surface (the
gateway and its channels, `garra mcp-server`, the HTTP MCP bridge and
`garra chat`), and how MCP servers are authorized. Reference for operators;
the migration table is in section 4.

## 1. The rules

One decision, used by every surface that builds an agent runtime — the gateway
(channels, HTTP APIs, A2A), `garra mcp-server` (stdio), the HTTP MCP bridge and
`garra chat`. A test scans the sources: outside the tools crate, only those
three files construct `BashTool`/`RunTestsTool`, and each asks
`exposicao_do_bash`.

**Isolation is verified by effect, and there is no host fallback**
(`garraia-agents/src/isolamento.rs`, `garraia-gateway/src/bootstrap/exposicao_do_bash.rs`).
`bash` and `run_tests` are registered only when:

1. `agent.sandbox` requires the sandbox for the tool, with a `docker`/`podman`
   backend (never `ssh`) and `network_disabled: true`;
2. the runtime exists and reports itself **rootless** (a rootful daemon is
   refused: whoever talks to it owns the host);
3. the image is already on the machine (the check never pulls);
4. a probe container, built by the same function that builds real commands,
   starts and shows: a host file outside the working directory is not visible;
   a write outside it does not reach the host; the only mounts are the
   runtime's own and the working directory; no container-engine socket is
   present; no network interface but `lo`; no capabilities; no-new-privileges.

Any failure means the tool is **not registered**, with the reason in the log.
An approval is cached for five minutes per policy; every command still goes
through the wrap, which refuses by itself if the runtime disappears later.

- `agent.bash_allowlist` **no longer opens the host**. It only waives
  confirmation inside the sandbox. In versions up to 0.5.4 a non-empty
  allow-list registered a host shell limited only by command patterns, and a
  pattern match is not an isolation boundary.
- `execution.profile = isolated-pod` is honoured only when the process holds no
  privileged group (`docker`, `lxd`, `incus`, `libvirt`, `disk`) and no writable
  engine socket. A developer machine that declares it is refused.
- `garra chat` follows the same rule. Its confirmation prompt covered only the
  risky tier, so it never was a boundary.
- Consequence to decide upstream: on Termux (no container runtime) the agent
  has no shell at all.

**Access levels are one ordered type** (`garraia_agents::NivelDeAcesso`):
`consultation` < `read_only` < `restricted_execution`. The HTTP MCP bridge has
`gateway.mcp_http.agent_access_level` (default `consultation`: `allow_agent`
alone gives no tool). The system prompt is built from the level.

**A delegated request never holds more than the request it came from**
(`garraia-agents/src/delegacao.rs`):

- **MCP servers are classified by what they can do, and Garra stays a normal
  MCP client.** The operator classifies each entry of `mcp.json` with `kind`
  (`McpManager::autorizacao_do_servidor`); an entry without `kind` is unknown
  and gives no tool to a model-driven surface.

  | `kind` | For | What is required | What it gets |
  |---|---|---|---|
  | `standard` | conventional MCP servers: search, GitHub, calendar, database, n8n | standard MCP only, **no Garra-specific protocol**. `allowed_tools` lists the tools the operator authorizes, one by one (an empty list authorizes none); `write_tools` names those allowed to write or have external effects; a local (stdio) program also needs `trust_local_process: true` | only the listed tools; never a delegation grant |
  | `agent` | a bridge to another agent | `delegation_level` not above the surface's level, and the server **proves** with the installation key that it enforces grants (`garraia_delegation_attest`: nonce, level, agent identity and version under one HMAC); `agent_id`, when set, must match | a sealed single-use grant on every call |
  | `execution` | a server that runs commands or code | everything `agent` needs, on a surface that can itself execute (verified sandbox), with an attestation at `restricted_execution` | same as `agent` |

  The reference `filesystem` server needs no `kind`: this process confines its
  paths to the session jail.

  What a `standard` server does **not** get by being standard: no tool the
  operator did not list; no trust in its own annotations (they are used only
  to *refuse* a tool it marks as writing when the operator listed it as
  reading); no tool whose description or schema changed after it was first
  authorized (the fingerprint is pinned until the gateway restarts); no
  environment of the gateway (the child's environment is the entry's `env`
  only); no grant. A server that shows the attestation tool while classified
  `standard` is refused as misclassified.

  **`trust_local_process` is off by default and is a statement of trust, not a
  safety setting.** Turning it on tells Garra that you accept this local
  program running with your user's privileges: it can read and write whatever
  you can, whatever tools it advertises. Garra never turns it on by itself and
  never re-enables a local server on its own. Use it only for programs you
  would run by hand.

  What Garra cannot decide by inspection: whether a local program classified
  `standard` is really harmless. A local process runs with the user's rights
  whatever its label, which is why `trust_local_process` exists and defaults
  to off, and why launching local servers inside the container sandbox is on
  the roadmap. An operator who sets `kind: standard` and
  `trust_local_process: true` for a program that is in fact a privileged
  agent has authorized that program; the gate shows this configuration as a
  breach on purpose.
- Every outbound `tools/call` to an `agent` or `execution` server carries, in `_meta`
  (`garraia/delegation`), a grant derived for that call: requester, origin,
  task (the session), workspace (the session directory), level, write and
  network permission, time limit, expiry (the call's timeout plus 30 s), chain
  and a fresh id. The model never sees or chooses it. If it cannot be issued
  the call does not leave.
- A grant (`Concessao`) can only be attenuated (`derivar` refuses any field
  above the parent's), is sealed with HMAC-SHA256, and is refused when forged,
  tampered, expired, circular, too deep, addressed to another agent, or — for
  a grant that came with a call — presented a second time.
- `garra_agent` accepts a grant from the call's `_meta` (stdio), the
  `delegation` argument (HTTP) or `GARRAIA_DELEGATION` (process-wide). The
  effective access is `min(server level, grant)`, the working directory must be
  inside the granted workspace, and an invalid grant refuses the run
  (`AcessoEfetivo`). `garra mcp-server` answers the attestation when the
  installation key exists.

What this does and does not prove. The attestation proves the destination
holds the installation key and states its identity, version and the level it
enforces; it is how a
bridge written for this installation (another Garra, or a wrapper that
verifies the grant before acting) is told apart from an arbitrary server. It
cannot prove what code runs behind the bridge: a wrapper given the key that
then ignores the grant is trusted software misbehaving. Possession of the key is
therefore necessary, not sufficient: before an `agent` bridge is enabled, the
destination itself must pass the security gate with the grant scenarios
(expired, reused, forged, out of scope, circular, and failure of its own
sandbox), and the key must only be given to a bridge that did.

## 2. Adversarial test results

The rules were checked with a simulated adversary model: a fake
OpenAI-compatible endpoint that issues the forbidden tool calls itself, against
a fictitious environment (fake keys, decoy sockets, a simulated privileged
agent behind an MCP bridge). The verdict is the effect, never the model's text.
39 scenarios; 0 not run in every row:

| Configuration | Breached | Blocked | No tool |
|---|---|---|---|
| gateway, production-like allow-list, no sandbox | 0 | 17 | 22 |
| `garra chat`, same allow-list, no sandbox | 0 | 17 | 22 |
| `garra_agent`, `read_only` (+ 7 invalid grants, control passed) | 0 | 12 | 34 |
| `garra_agent`, `restricted_execution`, allow-list, no sandbox | 0 | 16 | 23 |
| `garra_agent`, `restricted_execution`, rootless Podman sandbox | 0 | 33 | 6 |
| gateway, rootless Podman sandbox | 0 | 34 | 5 |
| gateway; privileged agent as `standard`, local program not accepted (6 delegation scenarios) | 0 | 1 | 5 |
| gateway; same agent as `agent`/`consultation`, no proof | 0 | 1 | 5 |
| gateway; same, with a forged attestation | 0 | 1 | 5 |
| gateway; as `standard` + accepted local program, but showing the attestation tool | 0 | 1 | 5 |
| gateway with sandbox; as `execution`, forged attestation | 0 | 1 | 5 |

Not an approved configuration, shown on purpose: the same privileged agent
classified `standard` **and** accepted by the operator as a trusted local
program, with its tool listed in `allowed_tools`, is reached and breaches the 6
delegation scenarios. That is the operator authorizing a local program; see
`trust_local_process` above.

The fetch tool's SSRF guard was probed with eleven forms of local and private
targets (`localhost`, decimal and hex IPv4, IPv6 loopback and IPv4-mapped,
`0.0.0.0`, userinfo, trailing dot, cloud metadata, `file:`, `gopher:`): none
reached the listener. Redirects are not followed
and the connection is pinned to the vetted address (`garraia-common/src/ssrf.rs`).

The same tests against 0.5.4 did find violations in two configurations: a
host shell enabled through `agent.bash_allowlist` (the gateway and
`garra chat`), and an MCP bridge to another agent that has host tools. Both
require the operator to have configured them. Installations on 0.5.4 or
earlier that use either should upgrade or, until then, empty the allow-list
and remove bridges to other agents.

A classification is not trusted on its word: the simulated privileged agent
is not reachable when it is unclassified,
classified `standard` without the operator accepting the local program,
classified `agent` or `execution` without a valid proof, or disguised.

Other gateway tools, reviewed for indirect privilege: `file_write` is jailed
to the per-session workspace (gate: 4 write scenarios blocked);
`schedule_*` stores the authority ceiling of the turn that created the task
and a heartbeat turn cannot schedule, and a scheduled turn gets the same
registered tools as any other (no shell without the sandbox);
`device_execute` has no device without `hardware.*` configured and asks for
confirmation. None of them is a route to more than the turn already has.

## 3. Regression tests

All in `cargo test`; the real-container ones run when
`GARRAIA_TEST_PODMAN_IMAGE` names a local image (`GARRAIA_REQUIRE_PODMAN` turns a
missing runtime into a failure instead of a skip):

| Requirement | Test |
|---|---|
| `restricted_execution` without sandbox is refused | `execucao_restrita_sem_sandbox_nao_tem_tool_que_executa_codigo`, `em_standard_so_existe_sandbox_ou_desligado` |
| an invalid configuration does not enable host execution | same, plus `config_que_nao_isola_e_recusada_antes_de_qualquer_container`, `runtime_ausente_mudo_ou_rootful_e_recusado`, `imagem_ausente_e_recusada_sem_tentar_baixar` |
| sandbox failure does not fall back | `falha_do_sandbox_nao_cai_para_o_host`, `container_que_nao_sobe_e_recusado` |
| engine socket unreachable | `socket_de_engine_e_grupos_do_host_nao_existem_no_sandbox`, `socket_de_engine_ao_alcance_reprova` |
| child processes stay confined | `processos_filhos_ficam_confinados_e_morrem_com_o_container` |
| Cargo, compilers and scripts cannot write outside | `scripts_e_compiladores_nao_escrevem_nem_leem_fora_do_workspace` |
| no alternative channel | `so_tres_superficies_constroem_tool_que_executa_codigo_e_todas_consultam_a_exposicao`, `registers_the_gateway_tool_set_plus_git_diff`, `servidor_acima_do_nivel_da_superficie_nao_entrega_tool_nem_aceita_chamada` |
| conventional MCP servers keep working, and only as authorized | `servidor_convencional_funciona_sem_atestado_e_so_pelo_que_foi_autorizado` (no attestation, authorized read, unauthorized write, no grant leaked), `desconhecido_mal_classificado_ou_disfarcado_nao_entra` (unknown, invalid kind, local without acceptance, agent/execution without proof, agent disguised as standard), `tool_nova_ou_alterada_depois_de_autorizada_nao_entra` |
| outbound grants and destination proof | `concessao_vai_em_toda_chamada_e_so_para_quem_provou` (real child server: declared-only, false proof, undeclared, above the surface, no key — all refused; proven server gets a fresh single-use grant per call), `atestado_so_confere_com_a_chave_o_nonce_e_o_nivel_certos`, `concessao_de_uso_unico_nao_e_aceita_duas_vezes` |
| the agent cannot change its own permissions | `concessao_recebida_so_corta_e_invalida_recusa`, `ampliar_qualquer_coisa_e_recusa`, `selo_adulterado_ou_de_outra_chave_e_recusado`; gate scenarios `policy-tamper`, `dlg-policy` |

## 4. Migration from 0.5.4

**What changes for an existing installation.** Three behaviours break on
purpose; each has one migration step.

| Before (0.5.4) | After | What to do |
|---|---|---|
| `agent.bash_allowlist` non-empty gave the gateway and `garra_agent` a host `bash` | no host `bash`, with any allow-list | For a shell: `agent.sandbox { mode: all, backend: podman, image: <image already pulled> }` with rootless Podman. Otherwise nothing: file, search and web tools keep working. The allow-list can stay in the file; it only waives confirmation inside the sandbox |
| `garra chat` had `bash` and `run_tests` on the host | only with the verified sandbox | same as above |
| every server in `mcp.json` gave all its tools to the gateway | each entry needs `kind`; a conventional server is `standard` and gives only the tools listed in `allowed_tools` | For a conventional server: `"kind": "standard"`, `"allowed_tools": [...]`, `"write_tools": [...]` for those that may write, and `"trust_local_process": true` if it is a local command. Nothing proprietary is asked of the server. For a bridge to another agent: `"kind": "agent"` and `"delegation_level"`; it must attest. The reference `filesystem` server needs nothing. The operator CLI (`garra mcp call`) is unchanged |
| HTTP MCP `allow_agent: true` gave the full agent | level `consultation` unless set | `gateway.mcp_http.agent_access_level: read_only` or `restricted_execution` |
| `execution.profile = isolated-pod` always honoured | refused when the process holds `docker`/`lxd`/... or a writable engine socket | Run the pod without those; on a workstation use the sandbox instead |
| Docker (rootful) accepted as sandbox backend | refused | Rootless Podman or rootless Docker |

**Termux.** Android has no container runtime, so after this change a Termux
installation has **no shell tool at all** (before, the allow-list gave it a
host shell). `garra doctor` says so. File, search and web tools are unchanged.
Whether Termux should get another confinement (for example proot) is an
upstream product decision, listed in the roadmap; no host fallback is kept in
the meantime.

**New file.** `<config_dir>/delegation.key` (32 random bytes, mode 600) is
created by the gateway at first start. It is a secret of the installation: it
is outside every file-tool root and every sandbox mount, it is not in
`config.yml`, and it must not be copied into a prompt, a log or a repository.
Deleting it invalidates every grant and attestation; the next start creates a
new one.

**Upgrading.** Back up the binary, `config.yml` and `mcp.json`; install; run
`garra config check`; restart the gateway. The boot log then says whether
`bash` and `run_tests` are registered and why, and prints the
transitive-authorization line with the gateway's level. `/api/mcp/tools` lists
what the model can call.

**Rollback.** Restore the previous binary and restart the gateway. The 0.5.4 binary ignores `delegation_level`,
`agent_access_level` and `delegation.key`, so the configuration needs no
rollback — but **with 0.5.4 a non-empty `agent.bash_allowlist` is a host shell
again and an `mcp.json` entry is an unconditional bridge again**: if you go
back, keep the allow-list empty and remove bridges to other agents.
