# cad-bridge (Python)

Python bindings for [`cad-bridge`](https://github.com/Cognivyn/cad-bridge), a
pure-Rust DWG → DXF converter. Reads DWG R13 (AC1012) through R2018 (AC1032),
writes ASCII DXF R12–R2018. Local and offline: no network calls, no telemetry,
no file uploads.

## Install

```sh
pip install cad-bridge
```

Requires Python ≥ 3.10 (abi3 wheel). To build from source in a checkout of the
monorepo:

```sh
pip install maturin
maturin build --release        # wheel in dist/
pip install dist/*.whl
```

## API

```python
import cad_bridge

with open("plan.dwg", "rb") as f:
    dwg = f.read()

dxf = cad_bridge.convert_dwg_to_dxf(dwg)
with open("plan.dxf", "wb") as f:
    f.write(dxf)

report = cad_bridge.audit_dwg(dwg)
print(report, report.to_dict())
print(cad_bridge.__version__)
```

### `convert_dwg_to_dxf(data: bytes) -> bytes`

Decodes DWG bytes and returns ASCII DXF bytes. Raises `ValueError` with a
`DWG parse error:` message when the input is not a supported DWG.

### `audit_dwg(data: bytes) -> AuditReport`

Runs the same decode and BRMR owner-handle recovery as
`cad-bridge audit <file> --json`. `AuditReport` exposes attributes `scanned`,
`repaired`, `abstained_ambiguous`, `abstained_no_parent`,
`missing_owner_handles` (uppercase hex handles) and `to_dict()` with the same
keys as the CLI JSON report.

### `__version__: str`

Package version (`0.1.0`).

Type stubs are provided (`py.typed`, `_core.pyi`).
