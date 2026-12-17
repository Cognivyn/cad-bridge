# cad-bridge

Pure-Rust **DWG → DXF** converter with CLI, Node.js (napi-rs) and Python
(PyO3 + maturin) APIs.

> **License: MIT OR Apache-2.0** (dual-licensed, choose either). This is an
> independent implementation written from the public **ODA Open Design
> Specification for .dwg files** and the **Autodesk DXF Reference** — no
> third-party source code is included, so it is safe to use in MIT-licensed and
> commercial projects such as `planeev-app`. See [`NOTICE`](NOTICE) and
> [`docs/provenance.md`](docs/provenance.md).
>
> **Free and open source, with zero third-party runtime dependencies.** The
> pure-Rust core builds from the standard library only; no telemetry, no
> network calls, no proprietary SDKs.

## Status

| Milestone | Deliverable | State |
|---|---|---|
| M0 | Workspace, CI, license, naming pre-flight | done |
| M1 | `cad-bridge-rs`, `cad-bridge-lz77`, `cad-bridge-bits` | done |
| M2 | `cad-bridge-dwg` container | done |
| M3 | Common entity + core entities → DXF | done |
| M4 | Blocks + symbol tables | done |
| M5 | BRMR audit + `--audit` | done |
| M6 | HATCH, SPLINE, ELLIPSE, DIMENSION | partial (SPLINE/ELLIPSE done; HATCH/DIMENSION pending) |
| M7 | Integration + structural test harness | done (ezdxf audit + unit/snapshot tests) |
| M8 | Rust v1.0 | pending (crate not yet published) |
| M9 | Node.js API | pending (after M8) |
| M10 | Python API | pending (after M8) |
| M11 | Optional WASM | out of scope for v1.0 |

### Known limitations (v0.1 core)

- Unsupported entity types (HATCH, DIMENSION, ATTRIB/ATTDEF, 3DFACE, SOLID,
  VIEWPORT, LEADER, MLINE, XLINE, RAY, 3DSOLID, …) and class objects (type
  >= 500) are skipped in DXF output; their handles/owners are still decoded.
- VPORT/VIEW/UCS tables are emitted empty; see
  [`docs/spec-notes.md`](docs/spec-notes.md).
- PDF plotting (`--pdf`) returns `Unsupported`.

## Install (after M8)

```sh
cargo install cad-bridge-cli   # binary: cad-bridge (alias: cb)
```

## CLI

```sh
cad-bridge convert plan.dwg --dxf plan.dxf --audit
cad-bridge audit plan.dwg
cad-bridge info plan.dwg
```

Exit codes: `0` success, `1` parse error, `2` audit failure, `3` I/O error.

## Supported DWG versions

R13 (AC1012) through R2018 (AC1032), read-only. ASCII DXF output R12–R2018
(`ACADVER` matches the source DWG). Binary DXF, DWG writing and PDF plotting
are out of scope for v1.0 (`--pdf` returns `Unsupported`).

## Repository layout

The monorepo is managed with **Bun workspaces + Turborepo** for the JS/TS
packages (`packages/*`), alongside the Cargo workspace for the Rust crates and
a maturin/Python package:

```
package.json          Bun workspaces root + Turborepo scripts
turbo.json            Turborepo task graph (build, test, lint, type-check, clean)
crates/
  cad-bridge-core/    Document DOM, types, audit (BRMR)
  cad-bridge-rs/      Reed-Solomon codec
  cad-bridge-lz77/    R18 and R21 LZ77
  cad-bridge-bits/    BitReader + BD/DD/MC/MS/H codecs
  cad-bridge-dwg/     Container + object decoding
  cad-bridge-dxf/     ASCII DXF writer
  cad-bridge-cli/     binary `cad-bridge` (alias `cb`)
  cad-bridge-node/    napi-rs cdylib (M9)
  cad-bridge-wasm/    wasm-bindgen cdylib (optional)
  cad-bridge-python/  PyO3 cdylib (M10)
packages/             npm packages
python/               Python package root
fixtures/             test corpus (fetched on demand, not redistributed)
tests/                integration tests (pytest + ezdxf)
docs/                 architecture, BRMR, spec notes, provenance
```

The pure-Rust crates (`core`, `rs`, `lz77`, `bits`, `dwg`, `dxf`) have **zero**
dependency on `pyo3`, `napi`, or `wasm-bindgen`. `cad-bridge-core` depends on
no other `cad-bridge-*` crate.

## Development

```sh
bun install                 # Bun workspaces + Turborepo + lefthook git hooks
bun run test:js             # turbo run test (JS packages)
bun run lint:js             # turbo run lint
bun run type-check          # turbo run type-check
bun run build:js            # turbo run build (napi addon scaffold)
bun run test                # turbo run test + cargo test --workspace
bun run lint                # turbo run lint + cargo clippy -D warnings
bun run check               # format:check + lint + type-check + test
bun run verify              # check + build
bun run test:python         # pytest + ezdxf audit (needs fixtures/*.dwg)
```

`bun install` installs [lefthook](https://github.com/evilmartins/lefthook) git
hooks: **pre-commit** runs fast staged-file checks (rustfmt, JS lint, Python
compile) and **pre-push** runs `bun run check`. CI (`.github/workflows/ci.yml`)
path-filters jobs so only the surfaces that changed are built and tested.

## Implementation basis

Every algorithmic decision is traceable to the **ODA Open Design Specification
for .dwg files** (v5.x) or the **Autodesk DXF Reference**; section numbers are
cited in code comments and mapped per module in
[`docs/provenance.md`](docs/provenance.md). Real-world interoperability notes
and deliberate output differences are documented in
[`docs/spec-notes.md`](docs/spec-notes.md).

The test suite reads user-supplied, license-cleared `.dwg` files from
`fixtures/` (git-ignored) and skips fixture-dependent tests when none are
present.

## Documentation

- [`docs/architecture.md`](docs/architecture.md) — the 5-stage pipeline
- [`docs/brmr.md`](docs/brmr.md) — back-reference mirror recovery
- [`docs/spec-notes.md`](docs/spec-notes.md) — specification notes and known limitations
- [`docs/validation.md`](docs/validation.md) — validation against real-world drawings

## Community and contributing

- [`CONTRIBUTING.md`](CONTRIBUTING.md) — DCO sign-off, coding standards and
  provenance rules.
- [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md) — Contributor Covenant 2.1.
- [`SECURITY.md`](SECURITY.md) — private vulnerability reporting.
- [`docs/provenance.md`](docs/provenance.md) — specification-to-module map,
  clean-room contribution rules and history of the relicense.

## License and provenance

- **License:** MIT OR Apache-2.0, at your option — see
  [`LICENSE-MIT`](LICENSE-MIT) and [`LICENSE-APACHE`](LICENSE-APACHE).
- **Implementation basis:** written from the ODA Open Design Specification for
  .dwg files and the Autodesk DXF Reference; no third-party source code is
  included.
- **Fixtures:** user-supplied license-cleared `.dwg` files in `fixtures/`
  (git-ignored, not redistributed; see
  [`fixtures/README.md`](fixtures/README.md)).
- **No affiliation:** cad-bridge is not affiliated with, sponsored by, or
  endorsed by the Open Design Alliance or Autodesk, Inc. AutoCAD, DWG and DXF
  are trademarks of Autodesk, Inc.; the names are used only for identification
  and interoperability.
