# cad-bridge (Python)

Python bindings for [`cad-bridge`](https://github.com/Cognivyn/cad-bridge), a
pure-Rust DWG → DXF converter.

> Status: the PyO3/maturin extension is built in milestone **M10**. The package
> scaffold is present from M0.

## Example (once M10 lands)

```python
import cad_bridge

dwg = open("plan.dwg", "rb").read()
dxf = cad_bridge.convert_dwg_to_dxf(dwg)
open("plan.dxf", "wb").write(dxf)
print(cad_bridge.audit_dwg(dwg))
```
