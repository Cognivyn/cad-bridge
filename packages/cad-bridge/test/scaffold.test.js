// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (C) 2026 Cognivyn Infrasys LLP and contributors
//
// This file is part of cad-bridge (MIT OR Apache-2.0).
// See NOTICE and docs/provenance.md for project provenance.

'use strict';
const test = require('node:test');
const assert = require('node:assert');
const pkg = require('../package.json');

test('package manifest is valid and names the canonical package', () => {
  assert.equal(pkg.name, 'cad-bridge');
  assert.equal(pkg.license, 'MIT OR Apache-2.0');
  assert.equal(pkg.napi.name, 'cad-bridge');
});
