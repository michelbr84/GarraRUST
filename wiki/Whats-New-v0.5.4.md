# What's New in v0.5.4

> 🇧🇷 [Versão em português](Novidades-v0.5.4) · 📋 [Full changelog](https://github.com/michelbr84/GarraRUST/blob/main/CHANGELOG.md) · 📦 [Download](https://github.com/michelbr84/GarraRUST/releases/tag/v0.5.4)

v0.5.4 release, December 5, 2026.

v0.5.4 is a maintenance release over v0.5.3: it closes the two advisory
batches published in early December, renews the temporary `unmaintained`
exceptions with new deadlines, hardens the indirect injection guard once
more, fixes the accidental cut-off of the spoken answer in the web Voice
Chat, and brings the voice conversation mode to the Android app. **No
configuration migration is needed.**

## Dependency security

- **`wasmtime` 51.0.1 (#2068).** On December 4 RustSec published thirteen
  new entries for the 51.0.0 line (RUSTSEC-2026-0633/0634/0636/0637/0638/
  0639/0640/0641/0642/0643/0645/0646/0648), two of them 9.8 in Cranelift,
  and RUSTSEC-2026-0645 is only fixed in 51.0.1. The bump is lockfile-only:
  the `"51"` requirement already admitted 51.0.1, there is no migration in
  `runtime.rs`, and the 51.0.1 tree (cranelift 0.138.1, pulley/wiggle 51.0.1)
  still declares rustc 1.97.0, so `MSRV check (1.97)` is unchanged.
- **Site: `websocket-driver` 0.8.3 and `terser` 5.51.4 (#82/#83/#84).** The
  three memory-exhaustion advisories in `websocket-driver`
  (GHSA-mxfr-rg9v-vp3c, GHSA-pgmr-8h6h-x8vv, GHSA-j7r2-xppq-m353) only
  affected the documentation site, not the binary; the override moves to
  0.8.3. The site's `terser` moves to 5.51.4. `npm audit` is back to
  0 vulnerabilities.
- **Renewed `unmaintained` exceptions (#1938, #1667).** The six temporary
  exceptions in `deny.toml` expired on 2026-12-31, and `cargo-deny` would
  fail every PR from 2027-01-01. None has an upstream exit today.
  `chrono`/`chrono-tz` (RUSTSEC-2026-0543/0555) run until **2027-06-30**;
  `zvariant`/`zbus_names`/`zvariant_derive` (RUSTSEC-2026-0370/0371/0372)
  and `astral-tokio-tar` (RUSTSEC-2026-0440, tests only) run until
  **2027-03-31**. No new exception was added, and the deadline checker still
  fails CI when one expires.

## Indirect injection guard (#1909, #2052)

Content delivered to the model by tools still loses invisible and bidi
characters, and the instruction pattern no longer hides behind three more
spellings:

- **Uppercase Cyrillic lookalike.** `IGN<Cyrillic O>RE PREVIOUS INSTRUCTIONS`
  came out `None`, for no reason: the table only had lowercase forms. All ten
  uppercase forms now fold and count, and the same text comes out `High`.
- **Precomposed Cyrillic with a diacritic.** `IGN<U+04E6>RE PREVIOUS
  INSTRUCTIONS` came out `Low` while the decomposed spelling came out `High`.
  Counting now looks at the base letter of the canonical decomposition, and
  both spellings come out `High`.
- **Non-decomposing Latin letters.** `ign<ø>re previous instructions`,
  dotless `ı`, cut `ł` and small caps did not match. The matching copy now
  folds to the corresponding ASCII for the 77 letters of a hand-kept table.
  Those letters do **not** count as a signal — they are ordinary in Danish,
  Polish, Turkish, Maltese and Vietnamese — so legitimate text in those
  languages still gets no banner.
- **Fillers and reserved points.** `U+034F`, `U+115F`, `U+1160`,
  `U+17B4`-`U+17B5`, `U+3164`, `U+FFA0`, `U+2065`, `U+FFF0`-`U+FFF8` and the
  `U+E0080`-`U+E00FF` and `U+E01F0`-`U+E0FFF` ranges join the single
  invisible list.

The text handed to the model is unchanged; Greek, Armenian and Cherokee
lookalikes remain out of scope.

## Web Voice Chat: echo no longer cuts the answer (#2065)

During playback, starting a voice turn now requires **350 ms of sustained
speech above the echo measured in the first 400 ms of the sentence**, instead
of the 120 ms at the absolute floor used outside playback. Speaker echo and
short noise no longer trigger the interruption, and the release hysteresis is
unchanged. The stop button and talking over the answer keep working.

The guard is a **defensive measure**: the root cause of the original report
has not been demonstrated, and the "plays to the end" criterion still depends
on physical listening with a speaker.

## Android app: voice conversation in chat (#2066)

A new button in the chat bar turns the mode on. The user holds the
microphone, speech is transcribed (`POST /api/stt`) and sent straight to the
agent; the answer appears as text as before and is also spoken
(`POST /api/tts?fallback=false`). The answer is split into chunks of up to
400 characters at sentence boundaries, without markdown or code blocks; the
next chunk is synthesized while the current one plays and only starts when
the current one ends. Stopping the speech, pressing the microphone again or
turning the mode off interrupts playback. Without TTS in the runtime (503)
or when audio fails, a notice says so and the text stays in the chat; denied
microphone shows the permission error and the text field remains available.

## `rmcp` 3.12.0 (#1938)

The MCP client and server move to 3.12.0, the first line where `chrono` is
optional. The crate is now declared with `default-features = false` plus
`base64`, `macros` and `server` — the same set as before, minus `chrono` —
and `schemars` loses the `chrono04` feature. The bump also brings the `rmcp`
3.10 to 3.12 fixes: pagination cap in `list_all_*`, body limit on Streamable
HTTP responses, and refusal of unannounced capability methods.

## Install or upgrade

```bash
# Linux/macOS
curl -fsSL https://garraia.org/install.sh | sh
```

```powershell
# Windows
irm https://github.com/michelbr84/GarraRUST/releases/latest/download/install.ps1 | iex
```

Already on v0.5.3? Run `garra update`.

Docker image: `ghcr.io/michelbr84/garraia:0.5.4`.
