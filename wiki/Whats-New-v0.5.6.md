# What's New in v0.5.6

> 🇧🇷 [Versão em português](Novidades-v0.5.6) · 📋 [Full changelog](https://github.com/michelbr84/GarraRUST/blob/main/CHANGELOG.md) · 📦 [Download](https://github.com/michelbr84/GarraRUST/releases/tag/v0.5.6)

v0.5.6 release, December 2026.

v0.5.6 is a **maintenance and security release** built on v0.5.5: it contains
only what is listed below, with none of the unreleased work from `main`.
**No behaviour change and no migration** — upgrade and restart.

## Who should upgrade

Everyone. The upgrade is preventive: practical exploitation of the three
advisories in Garra was not measured.

## Security: `wasmtime` 51.0.2

The WebAssembly plugin runtime moves from `wasmtime` 51.0.1 to 51.0.2, which
closes three RustSec advisories published after v0.5.5:

- **RUSTSEC-2026-0691** — a nested Wasm entry on an async fiber got a fresh
  stack limit, and the guest could abort the host.
- **RUSTSEC-2026-0692** — Winch desynchronised the native stack pointer in
  `table.copy`, `table.fill` and `table.init`. Garra compiles plugins with
  Cranelift; Winch is not compiled into the binary.
- **RUSTSEC-2026-0693** — GC on another thread missed Wasm stack roots and
  corrupted the GC heap, leading to a host panic.

This is a dependency version change only: no configuration changes.

## Fixes and release

- The updater's `latest.json` carries the release notes again (#2075); in
  v0.5.5 the `notes` field was published empty.
- The release gate gets its own per-platform criteria: a real macOS failure on
  the commit refuses the release; a proven lack of runners publishes with a
  note.

## Packages

The same as in v0.5.5: CLI, desktop, Android app, and installers for Linux,
Windows and macOS. The macOS artifacts come from the same approved commit and
pass the macOS CI jobs and the release integrity checks; this release **was not
run on physical Mac hardware**.

## Upgrading

1. Back up the binary and `config.yml`.
2. Install v0.5.6 and restart the gateway (`garra update` or your platform's
   installer).
3. Verify the download with the published `SHA256SUMS`.

**Rollback:** restore the previous binary and restart. The configuration does
not change between v0.5.5 and v0.5.6.
