// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (C) 2026 Cognivyn Infrasys LLP and contributors
//
// This file is part of cad-bridge (MIT OR Apache-2.0).
// See NOTICE and docs/provenance.md for project provenance.

'use strict';
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');
const pkg = require('../package.json');

// Minimal valid R13 (AC1012) DWG: magic + one section locator (Handles,
// empty). Exercises the full decode → DXF path without shipping fixtures.
function minimalR13() {
  const b = Buffer.alloc(0x22);
  b.write('AC1012', 0, 'ascii');
  b.writeUInt32LE(1, 0x15);
  b[0x19] = 2; // Handles section
  b.writeUInt32LE(0x22, 0x1a);
  b.writeUInt32LE(0, 0x1e);
  return b;
}

let cb;
try {
  cb = require('../index.js');
} catch (err) {
  // The native addon is built by `bun run build:js`; fail with a clear hint.
  throw new Error(`cad-bridge native addon is not built. Run \`bun run build:js\`. ${err.message}`);
}

test('package manifest is valid and names the canonical package', () => {
  assert.equal(pkg.name, 'cad-bridge');
  assert.equal(pkg.license, 'MIT OR Apache-2.0');
  assert.equal(pkg.napi.binaryName, 'cad-bridge');
  assert.ok(pkg.files.includes('*.node'), 'npm tarball ships the native addon');
});

test('version() matches package.json', () => {
  assert.equal(cb.version(), pkg.version);
});

test('convertDwgToDxf returns ASCII DXF bytes', () => {
  const dxf = cb.convertDwgToDxf(minimalR13());
  assert.ok(Buffer.isBuffer(dxf));
  const text = dxf.toString('utf8');
  assert.ok(text.startsWith('0\nSECTION\n'), 'DXF starts with a SECTION');
  assert.ok(text.includes('AC1012'), 'DXF carries the source ACADVER');
});

test('auditDwg returns a BRMR report', () => {
  const report = cb.auditDwg(minimalR13());
  assert.equal(report.scanned, 0);
  assert.equal(report.repaired, 0);
  assert.equal(report.abstainedAmbiguous, 0);
  assert.equal(report.abstainedNoParent, 0);
  assert.deepEqual(report.missingOwnerHandles, []);
});

test('invalid input throws a parse error', () => {
  assert.throws(() => cb.convertDwgToDxf(Buffer.from('not a dwg')), /DWG parse error/);
  assert.throws(() => cb.auditDwg(Buffer.from('not a dwg')), /DWG parse error/);
});

const fixturesDir = path.resolve(__dirname, '../../../fixtures');
const fixtures = fs.existsSync(fixturesDir)
  ? fs.readdirSync(fixturesDir).filter((f) => f.endsWith('.dwg'))
  : [];

for (const name of fixtures) {
  test(`converts fixture ${name}`, () => {
    const dwg = fs.readFileSync(path.join(fixturesDir, name));
    const dxf = cb.convertDwgToDxf(dwg);
    assert.ok(dxf.length > 0);
    const report = cb.auditDwg(dwg);
    assert.ok(Array.isArray(report.missingOwnerHandles));
  });
}
