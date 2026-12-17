# cad-bridge (npm)

Node.js bindings for [`cad-bridge`](https://github.com/Cognivyn/cad-bridge), a
pure-Rust DWG → DXF converter.

> Status: the native addon is built in milestone **M9**. The package scaffold is
> present from M0 so the workspace layout is stable.

## Example (once M9 lands)

```js
const fs = require('node:fs');
const { convertDwgToDxf, auditDwg } = require('cad-bridge');

const dwg = fs.readFileSync('plan.dwg');
fs.writeFileSync('plan.dxf', convertDwgToDxf(dwg));
console.log(auditDwg(dwg));
```
