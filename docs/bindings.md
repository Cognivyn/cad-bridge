# Library bindings (Node.js and Python)

Both bindings wrap the same pure-Rust core as the CLI (`cad-bridge-dwg` decode →
`cad-bridge-dxf` write/audit). They are synchronous, offline and deterministic:
no network calls, no telemetry, no temporary files.

## Node.js (napi-rs)

Package: [`cad-bridge`](https://www.npmjs.com/package/cad-bridge) — source in
[`packages/cad-bridge`](../packages/cad-bridge), native crate in
[`crates/cad-bridge-node`](../crates/cad-bridge-node).

```js
const { convertDwgToDxf, auditDwg, version } = require('cad-bridge');

const dxf = convertDwgToDxf(dwgBuffer); // Buffer
const report = auditDwg(dwgBuffer);     // AuditReport
```

| Export | Signature | Notes |
| --- | --- | --- |
| `convertDwgToDxf` | `(data: Buffer) => Buffer` | Returns ASCII DXF bytes. Throws `Error("DWG parse error: …")` on unsupported/invalid input. |
| `auditDwg` | `(data: Buffer) => AuditReport` | Decode + BRMR owner-handle recovery (same as `cad-bridge audit --json`). |
| `version` | `() => string` | Crate version. |

`AuditReport` fields: `scanned`, `repaired`, `abstainedAmbiguous`,
`abstainedNoParent` (numbers) and `missingOwnerHandles` (uppercase hex
strings). TypeScript declarations are generated into `index.d.ts`.

Build locally from the repo root:

```sh
bun install
bun run build:js        # turbo → napi build --features node → *.node + index.js + index.d.ts
bun run test:js
```

The `node` Cargo feature gates the napi dependency, so `cargo test --workspace`
does not require Node or a NAPI toolchain. On Windows, use the MSVC Rust
toolchain (`x86_64-pc-windows-msvc`); the GNU target additionally needs
`libnode.dll` + `dlltool`.

## Python (PyO3 + maturin)

Package: [`cad-bridge`](https://pypi.org/project/cad-bridge/) — source in
[`python/cad_bridge`](../python/cad_bridge), native crate in
[`crates/cad-bridge-python`](../crates/cad-bridge-python). abi3 wheel for
Python ≥ 3.10.

```python
import cad_bridge

dxf = cad_bridge.convert_dwg_to_dxf(dwg_bytes)  # bytes
report = cad_bridge.audit_dwg(dwg_bytes)        # AuditReport
```

| Export | Signature | Notes |
| --- | --- | --- |
| `convert_dwg_to_dxf` | `(data: bytes) -> bytes` | Returns ASCII DXF bytes. Raises `ValueError("DWG parse error: …")`. |
| `audit_dwg` | `(data: bytes) -> AuditReport` | Decode + BRMR recovery (same as `cad-bridge audit --json`). |
| `AuditReport` | class | Attributes `scanned`, `repaired`, `abstained_ambiguous`… see below; `to_dict()` returns the CLI JSON shape. |
| `__version__` | `str` | Crate version. |

`AuditReport` attributes: `scanned`, `repaired`, `abstained_ambiguous`,
`abstained_no_parent`, `missing_owner_handles` (uppercase hex strings).
Type stubs live in `python/cad_bridge/_core.pyi` with `py.typed`.

Build locally from the repo root:

```sh
pip install maturin
maturin build --release          # wheel in dist/
pip install dist/*.whl
python -m unittest discover -s tests/python -q
```

The `python` Cargo feature (enabled by `[tool.maturin] features`) gates PyO3,
so `cargo test --workspace` does not require Python development libraries.

## Release order

1. `cargo publish -p <crate>` in dependency order (see `CHANGELOG.md` / M8):
   `core → rs → lz77 → bits → dxf → dwg → cli`.
2. `bun run publish:npm` from the repo root (runs
   `npm publish ./packages/cad-bridge --access public`; the `./` prefix is
   required so npm treats the path as a directory rather than a GitHub
   shorthand, and the private monorepo root is never published). The package
   ships the built `*.node` addon; `prepublishOnly` rebuilds and tests.
3. `maturin build --release && twine upload dist/*.whl` (or `maturin publish`).
