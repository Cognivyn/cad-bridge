# cad-bridge (npm)

Node.js bindings for [`cad-bridge`](https://github.com/Cognivyn/cad-bridge), a
pure-Rust DWG → DXF converter. Reads DWG R13 (AC1012) through R2018 (AC1032),
writes ASCII DXF R12–R2018. Local and offline: no network calls, no telemetry,
no file uploads.

## Install

```sh
npm install cad-bridge
```

The package ships the native addon built for your platform (Node.js ≥ 20).
To build from source in a checkout of the monorepo:

```sh
bun install
bun run build:js
```

## API

```js
const fs = require('node:fs');
const { convertDwgToDxf, auditDwg, version } = require('cad-bridge');

const dwg = fs.readFileSync('plan.dwg');
fs.writeFileSync('plan.dxf', convertDwgToDxf(dwg));
console.log(auditDwg(dwg));
console.log(version());
```

### `convertDwgToDxf(data: Buffer): Buffer`

Decodes a DWG buffer and returns ASCII DXF bytes. Throws an `Error` whose
message starts with `DWG parse error:` when the input is not a supported DWG.

### `auditDwg(data: Buffer): AuditReport`

Runs the same decode and BRMR owner-handle recovery as
`cad-bridge audit <file> --json` and returns:

```ts
interface AuditReport {
  scanned: number;
  repaired: number;
  abstainedAmbiguous: number;
  abstainedNoParent: number;
  missingOwnerHandles: string[]; // uppercase hex handles
}
```

### `version(): string`

Package version (`0.1.0`).

TypeScript declarations are generated from the Rust bindings (`index.d.ts`).
