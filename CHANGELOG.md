# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
milestone-based versioning from the project plan.

## [Unreleased]

### Added

- **M8 — crates.io release** — `cad-bridge-core`, `cad-bridge-rs`,
  `cad-bridge-lz77`, `cad-bridge-bits`, `cad-bridge-dxf`, `cad-bridge-dwg` and
  `cad-bridge-cli` v0.1.0 published to crates.io (versioned workspace deps,
  inherited README, `publish = false` on binding scaffolds).
- **M9 — Node.js binding** — napi-rs addon in `crates/cad-bridge-node`
  (`--features node`) exporting `convertDwgToDxf(data)`, `auditDwg(data)` and
  `version()`; `packages/cad-bridge` builds via `napi build --platform`
  (generates `index.js`, `index.d.ts`, `*.node`) and ships the addon in the npm
  tarball; tests cover conversion, audit, errors and fixtures.
- **M10 — Python binding** — PyO3 extension `cad_bridge._core` in
  `crates/cad-bridge-python` (`--features python`, abi3-py310) exporting
  `convert_dwg_to_dxf`, `audit_dwg`, `AuditReport` (with `to_dict()`) and
  `__version__`; maturin wheel builds, type stubs (`_core.pyi`, `py.typed`) and
  binding tests.
- **`docs/bindings.md`** — Node.js and Python API reference and release order.

- **M6 entity coverage** — `SOLID`, `TRACE`, `3DFACE`, `HATCH` (edge and
  polyline paths, pattern lines, gradient block), `DIMENSION` (ordinate,
  linear, aligned, 3-point angular, 2-line angular, radius, diameter) and
  `ATTRIB`/`ATTDEF` decoding and DXF output. Both real-world R2018 validation
  drawings now decode with 0 decode errors and 0 ezdxf audit errors/fixes.
- Removed unused dependency warnings from the binding scaffold crates.
- **lefthook local hooks** (`lefthook.yml`, `scripts/install-hooks.ts`, installed
  by `bun install`): fast staged-file `pre-commit` checks (rustfmt, JS lint,
  Python compile) and full `bun run check` on `pre-push`. Works even when a
  global `core.hooksPath` is configured (pins the repo to `.git/hooks` locally).
- **CI path filtering** (`dorny/paths-filter` in the `changes` job): Rust, JS
  and Python jobs only run when their paths change (or when CI itself changes),
  avoiding unnecessary matrix runs; added `lefthook validate` to the JS job and
  fixed the Python job to use stdlib `unittest` (no pytest install).
- **Agent-ready surfaces** — `AGENTS.md` (canonical agent guide),
  `CLAUDE.md` (imports `AGENTS.md`), `llms.txt` (llmstxt.org summary) and
  `docs/cli.md` (CLI contract, JSON output schemas and exit codes).
- **AI/SEO metadata** — README FAQ and quick start, Cargo
  keywords/categories/homepage, npm and PyPI package metadata, GitHub topics.

### Changed

- **npm publish workflow** — added root `publish:npm` script and
  `publishConfig.access = public` on `packages/cad-bridge`; corrected
  `docs/bindings.md` to use `./packages/cad-bridge` so npm treats it as a
  directory and never tries to publish the private monorepo root.
- **CLI JSON output** — `info --json` emits a machine-readable JSON document
  (`file`, `version`, `release`, `sections`, `objects`); `audit --json` is
  accepted explicitly; `convert --audit` without `--dxf` writes the JSON audit
  report to stderr so stdout remains a valid DXF stream.

### Changed

- **CI overhaul (DRY + speed)** — shared composite Rust setup action
  (`.github/actions/setup-rust`: pinned stable toolchain + `Swatinem/rust-cache`),
  clippy/rustfmt/rustdoc run once on Linux instead of three OSes, cross-OS
  matrix reduced to `cargo test --locked`, Bun install cache + single Turbo
  invocation (`bun run ci:js` = `turbo run build test lint type-check`), added
  `concurrency` cancel-in-progress, per-job timeouts, telemetry disabled, and
  Python scaffold check via stdlib `unittest` (no pip installs).

## [0.1.0] — initial release

### Added

- **Monorepo scaffold** — Cargo workspace (`crates/`), Bun workspaces +
  Turborepo (`packages/`, `package.json`, `turbo.json`, `bun.lock`), Python
  package (`python/`, `pyproject.toml`), CI (fmt, clippy `-D warnings`,
  workspace tests, rustdoc `-D warnings`, Bun/Turborepo job, Python scaffold),
  `justfile`, dual MIT OR Apache-2.0 license, `NOTICE`,
  `docs/provenance.md`, `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`, `SECURITY.md`.
- **`cad-bridge-rs`** — GF(2⁸) Reed–Solomon (255,239) system / (255,251) data
  codec implemented from ODA spec §5.13 (Berlekamp–Massey → Chien → Forney,
  synthetic-division encoder, interleaved block decoding).
- **`cad-bridge-lz77`** — separate `decompress_r18` (ODA spec §4.7) and
  `decompress_r21` (ODA spec §5.10) translations with overlapping-copy
  run-length extension.
- **`cad-bridge-bits`** — MSB-first `BitReader` with the DWG bit codes
  (`B/BB/4BITS/BS/BL/BLL/BD/DD/BT/MC/UMC/MS/H/CMC/TV/TU/T/BE/BOT`) from ODA
  spec §2, with unit tests for each codec and boundary values.
- **`cad-bridge-core`** — `DwgVersion` (R13–R2018), `Handle`, `CmColor`, the
  document DOM (entities, tables, blocks, dictionaries) and **BRMR**
  (Back-Reference Mirror Recovery) with chain/diamond/cycle/self-loop/no-parent
  tests.
- **`cad-bridge-dwg`** — physical container reader for R13–R2000 (section
  locators), R2004/R2010+ (masked header, section page map, data section map,
  compressed pages) and R2007 (Reed–Solomon header, pages map, sections map);
  object-stream decoder for common entity/object data and handles, `LINE`,
  `CIRCLE`, `ARC`, `LWPOLYLINE`, `POLYLINE_2D`, `VERTEX_2D`, `TEXT`, `MTEXT`,
  `INSERT`, `BLOCK`, `ENDBLK`, `SEQEND`, `POINT`, `ELLIPSE`, `SPLINE`,
  `LAYER`, `LTYPE`, `STYLE`, `BLOCK_HEADER` and `DICTIONARY`.
- **`cad-bridge-dxf`** — ASCII DXF writer (HEADER, TABLES, BLOCKS, ENTITIES,
  OBJECTS, EOF) with source-version `ACADVER`, table synthesis, BRMR-repaired
  `330` owners and audit reporting.
- **`cad-bridge-cli`** — `cad-bridge convert <dwg> [--dxf out] [--audit]`,
  `audit`, `info`, `--version`; exit codes 0/1/2/3; `--pdf` returns
  `Unsupported`.
- **Bindings (scaffolds)** — `cad-bridge-node` (napi-rs), `cad-bridge-wasm`
  (optional), `cad-bridge-python` (PyO3/maturin) crates and npm/Python package
  layouts; binding implementations land in M9/M10.
- **Tests** — Rust unit tests, fuzz targets (RS, LZ77 R18/R21, bitreader,
  container), pytest + ezdxf integration audit for user-supplied fixtures.
