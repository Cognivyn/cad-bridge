# AGENTS.md

Guidance for AI coding agents and assistants working in the `cad-bridge`
repository. Humans: see [`CONTRIBUTING.md`](CONTRIBUTING.md).

## What this repo is

`cad-bridge` is a pure-Rust **DWG → DXF** converter (read-only DWG R13–R2018,
ASCII DXF output) with a CLI and scaffolded Node.js (napi-rs) and Python
(PyO3/maturin) bindings. It is dual-licensed **MIT OR Apache-2.0** and written
clean-room from the **ODA Open Design Specification for .dwg files** (v5.x) and
the **Autodesk DXF Reference**.

Working today: the Rust workspace crates (published to crates.io as 0.1.0),
the `cad-bridge` / `cb` CLI (`convert`, `audit`, `info`, JSON output), the
Node.js binding (`packages/cad-bridge`, napi-rs, M9) and the Python binding
(`python/cad_bridge`, PyO3/maturin, M10), plus tests and fuzz targets.
Still out of scope: WASM binding (post-v1.0) — `crates/cad-bridge-wasm` and
`packages/cad-bridge-wasm` remain scaffolds (`publish = false` / `private`).

## Commands (run from repo root)

| Command | Purpose |
| --- | --- |
| `bun install` | Install Bun workspace deps + lefthook git hooks |
| `bun run check` | Full local gate: fmt, clippy, JS type-check/lint/test, Rust tests |
| `bun run test:rust` | `cargo test --workspace --locked` |
| `bun run lint:rust` | `cargo clippy --workspace --all-targets --locked -- -D warnings` |
| `bun run doc:rust` | `cargo doc --workspace --no-deps --locked` |
| `bun run format` / `format:check` | `cargo fmt --all` / check only |
| `bun run test:js` / `lint:js` / `type-check` / `build:js` | Turborepo tasks for `packages/*` (`build` runs `napi build --features node`) |
| `bun run ci:js` | Single Turbo run: `build test lint type-check` |
| `bun run publish:npm` | Publish `packages/cad-bridge` to npm (runs `prepublishOnly` build + tests) |
| `bun run test:python` | Python binding tests + pytest/ezdxf fixture audit (needs `ezdxf`) |
| `python -m maturin build --release` | Build the abi3 Python wheel into `dist/` (requires `maturin`) |
| `python -m unittest discover -s tests/python -q` | Python binding tests (skip cleanly when `_core` is not built) |
| `cargo build --release -p cad-bridge-cli` | Build the CLI (`target/release/cad-bridge`) |

Git hooks (lefthook): **pre-commit** runs rustfmt / JS lint / Python compile on
staged files only; **pre-push** runs `bun run check`. Use `LEFTHOOK=0` or
`--no-verify` only for WIP. CI (`.github/workflows/ci.yml`) path-filters jobs so
only Rust, JS or Python jobs affected by the change run.

## Layout

```
crates/cad-bridge-core/   Document DOM, versions, handles, colors, BRMR audit
crates/cad-bridge-rs/     Reed-Solomon (255,239) and (255,251)
crates/cad-bridge-lz77/   R18 and R21 LZ77 decompression
crates/cad-bridge-bits/   BitReader + DWG bit codes
crates/cad-bridge-dwg/    Container reader + object decoding
crates/cad-bridge-dxf/    ASCII DXF writer
crates/cad-bridge-cli/    `cad-bridge` and `cb` binaries
crates/cad-bridge-node/   napi-rs Node.js binding (M9, `--features node`)
crates/cad-bridge-python/ PyO3 Python binding (M10, `--features python`)
crates/cad-bridge-wasm/   wasm-bindgen scaffold (post-v1.0, publish = false)
packages/                 Bun workspace JS packages
python/                   Python package root
docs/                     architecture, BRMR, spec notes, validation, CLI reference
tests/                    pytest + ezdxf integration tests, Python scaffold tests
fuzz/                     cargo-fuzz targets (excluded from the Cargo workspace)
```

## Invariants — do not violate

1. **Clean-room only.** Implement from the ODA specification, the Autodesk DXF
   Reference, or experiments with license-cleared files. Never copy, translate
   or paraphrase third-party source code. Cite the spec section in a comment
   where you implement it (e.g. `// ODA spec §4.7 Compression`).
2. **MIT OR Apache-2.0 only.** Do not add copyleft code or dependencies. Verify
   any new dependency exists and is license-compatible; keep the pure-Rust core
   dependency-free where practical.
3. **Pure-Rust crates stay binding-free.** `core`, `rs`, `lz77`, `bits`, `dwg`,
   `dxf` must not depend on `pyo3`, `napi` or `wasm-bindgen`.
   `cad-bridge-core` depends on no other `cad-bridge-*` crate.
4. **No third-party DWG test data in the repo.** Fixtures are user-supplied,
   license-cleared `.dwg` files in `fixtures/` (git-ignored); fixture-dependent
   tests skip cleanly when none are present. Never commit customer drawings.
5. **License header** on every new source file:
   `SPDX-License-Identifier: MIT OR Apache-2.0` and
   `Copyright (C) 2026 Cognivyn Infrasys LLP and contributors`.
6. **Sign off commits** with the DCO: `git commit -s -m "..."`.
7. **Keep the CLI contract stable** (see [`docs/cli.md`](docs/cli.md)): exit
   codes `0` ok, `1` parse error, `2` audit failure, `3` I/O error; JSON on
   stdout; diagnostics on stderr; `convert` stdout stays pure DXF.
8. **Document behavioural changes.** Record interoperability notes and
   limitations in [`docs/spec-notes.md`](docs/spec-notes.md) and user-visible
   changes in [`CHANGELOG.md`](CHANGELOG.md).

## Do / Don't

**Do**
- Run `bun run check` (or let the pre-push hook run it) before pushing.
- Add unit tests for codec/decoder changes; run `bun run test:python` when you
  have local fixtures.
- Keep `docs/provenance.md`'s spec-to-module map and `docs/cli.md` in sync when
  you add modules or flags.
- Prefer the standard library; the pure-Rust core has zero third-party deps.

**Don't**
- Introduce copyleft code, third-party parser translations, or
  dependencies that break the MIT/Apache dual license.
- Add telemetry, network calls or file uploads — conversion is local and
  offline by design.
- Commit `fixtures/*.dwg` or any real customer drawing.
- Invent public APIs, CLI flags or package exports beyond the documented
  surfaces (`docs/cli.md`, `docs/bindings.md`).
- Bypass hooks in CI; fix the code or use the documented skip env for WIP.

## Machine-readable surfaces

- [`llms.txt`](llms.txt) — concise project summary and links for LLM/agent use.
- [`docs/cli.md`](docs/cli.md) — CLI reference and JSON output schemas.
- [`docs/bindings.md`](docs/bindings.md) — Node.js and Python binding APIs.
- `cad-bridge info <file> --json` and `cad-bridge audit <file> --json` — JSON
  on stdout for agents and scripts.

## Cognivyn harness

**Only applies if `~/.cognivyn/vault` exists on your machine** (Cognivyn team setup). Teammates without the vault skip this section entirely — everything else in this file still applies.

Vault scripts live at `~/.cognivyn/vault/scripts/` (all honor `COGNIVYN_VAULT` as the vault root). Three duties per session:

- **Lessons** — before risky actions: `bun ~/.cognivyn/vault/scripts/lessons.ts brief --phase <start|spawn|commit|pr|cleanup>`. After a mistake: `lessons.ts add --trigger "…" --rule "…" --phase <phase>`.
- **Audit** — mutating commands (`git push`, deploys, installs, `gh` writes) must run through `bun ~/.cognivyn/vault/scripts/cog.ts run --actor <you> --repo . -- <cmd>`. Read-only commands (`git status/diff/log`, `ls`, `grep`) run directly. Never edit `audit/events.jsonl`.
- **Journal** — at session end: `bun ~/.cognivyn/vault/scripts/journal.ts log --agent <you> --track <revenue|rung1|rails|harness|lab|frozen-violation|admin> --topic "…" --artifacts "…" --duration <min>`. Never hand-edit `journal/`.

On Windows, pass multi-word text to `cog.ts`-wrapped commands via script files (`pwsh -NoProfile -File <script>`), not inline quotes.
