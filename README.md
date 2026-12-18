# cad-bridge

Pure-Rust **DWG → DXF** converter with CLI, Node.js (napi-rs) and Python
(PyO3 + maturin) APIs.

**cad-bridge** converts AutoCAD DWG drawings from **R13 (AC1012) through R2018
(AC1032)** into **ASCII DXF** (R12–R2018) with zero third-party runtime
dependencies, no network calls and no telemetry. It is an independent
clean-room implementation written from the public ODA Open Design
Specification for .dwg files and the Autodesk DXF Reference, dual-licensed
**MIT OR Apache-2.0** so it can be used in commercial and MIT-licensed
projects.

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
| M6 | HATCH, SPLINE, ELLIPSE, DIMENSION | done (plus SOLID/TRACE/3DFACE/ATTRIB/ATTDEF) |
| M7 | Integration + structural test harness | done (ezdxf audit + unit/snapshot tests) |
| M8 | Rust v1.0 | done (published to crates.io as 0.1.0) |
| M9 | Node.js API | done (napi-rs binding, npm package `cad-bridge`) |
| M10 | Python API | done (PyO3/maturin binding, PyPI package `cad-bridge`) |
| M11 | Optional WASM | out of scope for v1.0 |

### Known limitations (v0.1 core)

- Unsupported entity types (VIEWPORT, LAYOUT, LEADER, MLINE, XLINE, RAY,
  3DSOLID, …) and class objects (type >= 500) are skipped in DXF output; their
  handles/owners are still decoded.
- VPORT/VIEW/UCS tables are emitted empty; see
  [`docs/spec-notes.md`](docs/spec-notes.md).
- PDF plotting (`--pdf`) returns `Unsupported`.

## Quick start

Install the CLI from crates.io:

```sh
cargo install cad-bridge-cli
cad-bridge convert plan.dwg --dxf plan.dxf --audit
cad-bridge info plan.dwg --json
cad-bridge audit plan.dwg --json
```

Or build from source: `cargo build --release -p cad-bridge-cli` (binary
`target/release/cad-bridge`, alias `cb`).

### Node.js

```sh
npm install cad-bridge
```

```js
const fs = require('node:fs');
const { convertDwgToDxf, auditDwg } = require('cad-bridge');

const dwg = fs.readFileSync('plan.dwg');
fs.writeFileSync('plan.dxf', convertDwgToDxf(dwg));
console.log(auditDwg(dwg)); // { scanned, repaired, abstainedAmbiguous, abstainedNoParent, missingOwnerHandles }
```

### Python

```sh
pip install cad-bridge
```

```python
import cad_bridge

dwg = open("plan.dwg", "rb").read()
open("plan.dxf", "wb").write(cad_bridge.convert_dwg_to_dxf(dwg))
print(cad_bridge.audit_dwg(dwg).to_dict())
```

Full binding APIs: [`docs/bindings.md`](docs/bindings.md).

## CLI

```sh
cad-bridge convert plan.dwg --dxf plan.dxf --audit
cad-bridge audit plan.dwg [--json]
cad-bridge info plan.dwg [--json]
```

Exit codes: `0` success, `1` parse error, `2` audit failure, `3` I/O error.
`info --json` and `audit` emit machine-readable JSON on stdout; `convert`
writes DXF to `--dxf` (or stdout), and with `--audit` keeps stdout a clean DXF
stream by sending the JSON report to stderr when no `--dxf` is given. Full
contract and JSON shapes: [`docs/cli.md`](docs/cli.md).

## Supported DWG versions

R13 (AC1012) through R2018 (AC1032), read-only. ASCII DXF output R12–R2018
(`ACADVER` matches the source DWG). Binary DXF, DWG writing and PDF plotting
are out of scope for v1.0 (`--pdf` returns `Unsupported`).

## FAQ

### What is cad-bridge?

cad-bridge is a pure-Rust command line tool and library that reads AutoCAD DWG
files (R13–R2018) and writes ASCII DXF files. It has no third-party runtime
dependencies, performs no network calls and is dual-licensed MIT OR
Apache-2.0.

### Which DWG versions can cad-bridge read?

R13 (AC1012), R14 (AC1014), R2000 (AC1015), R2004 (AC1018), R2007 (AC1021),
R2010 (AC1024), R2013 (AC1027) and R2018 (AC1032). DWG input is read-only;
writing DWG is out of scope.

### Which entities and objects are converted to DXF?

`LINE`, `CIRCLE`, `ARC`, `LWPOLYLINE`, `POLYLINE_2D`/`VERTEX_2D`, `TEXT`,
`MTEXT`, `INSERT`, `BLOCK`, `ENDBLK`, `SEQEND`, `POINT`, `ELLIPSE`, `SPLINE`,
`SOLID`, `TRACE`, `3DFACE`, `HATCH` (edge and polyline paths, pattern lines,
gradient block), `DIMENSION` (all seven variants), `ATTRIB`/`ATTDEF`, plus
`LAYER`, `LTYPE`, `STYLE`, `BLOCK_HEADER` and `DICTIONARY` tables. Unsupported
entities and class objects are skipped in DXF output while their handles and
owners are still decoded — see
[`docs/spec-notes.md`](docs/spec-notes.md).

### How do I convert DWG to DXF from the command line?

```sh
cargo build --release -p cad-bridge-cli
./target/release/cad-bridge convert plan.dwg --dxf plan.dxf --audit
```

`--audit` prints a JSON report; exit code `2` signals remaining missing owner
handles. See [`docs/cli.md`](docs/cli.md) for JSON output and exit codes.

### Is cad-bridge really dependency-free and offline?

Yes. The pure-Rust crates (`core`, `rs`, `lz77`, `bits`, `dwg`, `dxf`, `cli`)
build from the Rust standard library only. The tool does not call the network,
does not upload files and contains no telemetry.

### Can I use cad-bridge in a commercial or MIT-licensed project?

Yes. It is dual-licensed **MIT OR Apache-2.0**, at your option, and contains no
third-party source code — see [`NOTICE`](NOTICE) and
[`docs/provenance.md`](docs/provenance.md). cad-bridge is not affiliated with
or endorsed by the Open Design Alliance or Autodesk, Inc.

### Does cad-bridge repair broken DWG files?

It repairs missing `330` owner handles with **BRMR** (Back-Reference Mirror
Recovery), which recovers an owner only when exactly one parent back-reference
exists and abstains when ambiguous or parentless. See
[`docs/brmr.md`](docs/brmr.md).

### Are the Node.js and Python APIs available?

Yes. `npm install cad-bridge` gives you `convertDwgToDxf(data)` and
`auditDwg(data)`; `pip install cad-bridge` gives you
`convert_dwg_to_dxf(data)` and `audit_dwg(data)`. Both wrap the same Rust
core and are offline like the CLI — see [`docs/bindings.md`](docs/bindings.md).

## For AI agents and LLM crawlers

- [`llms.txt`](llms.txt) — concise project facts, quick start and doc links in
  the llmstxt.org format.
- [`AGENTS.md`](AGENTS.md) — repository guidance and invariants for AI coding
  agents (also imported by [`CLAUDE.md`](CLAUDE.md)).
- [`docs/cli.md`](docs/cli.md) — non-interactive CLI contract with JSON output
  schemas for `info --json`, `audit` and `convert --audit`.
- [`docs/bindings.md`](docs/bindings.md) — Node.js and Python binding APIs.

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
  cad-bridge-node/    napi-rs Node.js binding (`--features node`)
  cad-bridge-wasm/    wasm-bindgen cdylib (optional, post-v1.0 scaffold)
  cad-bridge-python/  PyO3 Python binding (`--features python`)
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
bun run build:js            # turbo run build (napi addon: *.node + index.js + index.d.ts)
bun run test                # turbo run test + cargo test --workspace
bun run lint                # turbo run lint + cargo clippy -D warnings
bun run check               # format:check + lint + type-check + test
bun run verify              # check + build
bun run test:python         # Python binding tests + pytest/ezdxf audit (needs fixtures/*.dwg)
python -m maturin build --release   # build the Python wheel into dist/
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

- [`docs/cli.md`](docs/cli.md) — CLI reference, JSON output schemas and exit codes
- [`docs/architecture.md`](docs/architecture.md) — the 5-stage pipeline
- [`docs/brmr.md`](docs/brmr.md) — back-reference mirror recovery
- [`docs/spec-notes.md`](docs/spec-notes.md) — specification notes and known limitations
- [`docs/validation.md`](docs/validation.md) — validation against real-world drawings
- [`llms.txt`](llms.txt) — machine-readable project summary for LLMs/agents
- [`AGENTS.md`](AGENTS.md) — guidance for AI coding agents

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
