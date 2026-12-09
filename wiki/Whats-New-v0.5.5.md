# What's New in v0.5.5

> 🇧🇷 [Versão em português](Novidades-v0.5.5) · 📋 [Full changelog](https://github.com/michelbr84/GarraRUST/blob/main/CHANGELOG.md) · 📦 [Download](https://github.com/michelbr84/GarraRUST/releases/tag/v0.5.5)

v0.5.5 release, December 2026.

v0.5.5 is a **security release** over v0.5.4. **It changes behaviour and needs a
short migration** — see "Upgrading" below and
[`docs/mcp-authorization.md`](https://github.com/michelbr84/GarraRUST/blob/main/docs/mcp-authorization.md).

## Who should upgrade

Everyone. In particular, installations that gave the agent a host shell through
`agent.bash_allowlist`, or that connect the gateway to another agent through an
MCP server: in v0.5.4 and earlier those two configurations let a conversation
turn reach more of the machine than intended. Until you upgrade, empty the
allow-list and remove bridges to other agents.

## Mandatory isolation (#2140)

- `bash` and `run_tests` are registered only when `agent.sandbox` passes a
  check **by effect**: a rootless container runtime, an image already on the
  machine, and a probe container that shows no host file, no mount besides the
  working directory, no container-engine socket, no network and no
  capabilities. Any failure leaves the tool out. There is no fallback to the
  host, on any surface: the gateway and its channels, `garra mcp-server`, the
  HTTP MCP bridge and `garra chat`.
- `agent.bash_allowlist` no longer opens the host; it only waives confirmation
  inside the sandbox.
- `execution.profile = isolated-pod` is refused in a process that holds a
  privileged group or a writable container-engine socket. Rootful Docker is
  not accepted as a sandbox backend.

## MCP server categories and transitive authorization (#2141)

Garra stays an ordinary MCP client. Each entry of `mcp.json` is classified by
the operator with `kind`:

- **`standard`** — conventional servers (search, GitHub, calendar, database,
  n8n). Nothing Garra-specific is asked of the server. Only the tools listed in
  `allowed_tools` are registered; tools that write must also be in
  `write_tools`; a local program needs `trust_local_process: true`, which is off
  by default and means you accept that program running with your user's
  privileges. A tool whose description or schema changes after it was
  authorized is dropped.
- **`agent`** — a bridge to another agent: a declared `delegation_level`, proof
  with the installation key that it enforces grants, and a sealed, single-use
  grant on every call that can only narrow what the original request had.
- **`execution`** — as `agent`, only where a verified sandbox exists.

An entry without `kind` gives no tool to the gateway (the reference filesystem
server is exempt: the gateway confines its paths). The operator CLI
(`garra mcp call`) is unchanged.

## Access levels (#2139)

`consultation` < `read_only` < `restricted_execution`, chosen by the operator.
`consultation` is the default of `garra mcp-server` and of the HTTP MCP bridge
(`gateway.mcp_http.agent_access_level`).

## Fixes (#2138)

- `garra_agent` no longer ends in a timeout after the model has already
  answered a long reply.
- Parallel and interleaved tool calls in a streamed response all run, each with
  its own arguments.

## Upgrading

1. Back up the binary, `config.yml` and `mcp.json`.
2. Install v0.5.5, run `garra config check`, restart the gateway.
3. Read the boot log: it says whether `bash` and `run_tests` are registered and
   why, and at which level MCP servers are accepted.
4. Migrate what you use:
   - a shell: `agent.sandbox { mode: all, backend: podman, image: <local image> }`
     with rootless Podman;
   - MCP servers: add `kind` (and `allowed_tools`) to each entry;
   - HTTP MCP `allow_agent`: set `agent_access_level`.
5. Verify the download with the published `SHA256SUMS`.

**Rollback:** restore the previous binary and restart. The older binary ignores
the new keys, so the configuration needs no rollback — but keep the allow-list
empty and bridges to other agents removed while on it.

**Termux:** Android has no container runtime, so the agent has no shell tool in
this release; file, search and web tools are unchanged.

## Also in this release

Assisted installation and update (#2084, #2085, #2086, #2089) and the fixes
listed in the [changelog](https://github.com/michelbr84/GarraRUST/blob/main/CHANGELOG.md).
