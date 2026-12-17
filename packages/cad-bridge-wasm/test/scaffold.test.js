// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (C) 2026 Cognivyn Infrasys LLP and contributors
//
// This file is part of cad-bridge (MIT OR Apache-2.0).
// See NOTICE and docs/provenance.md for project provenance.

'use strict';
const test = require('node:test');
const assert = require('node:assert');
const pkg = require('../package.json');

test('wasm package scaffold is valid', () => {
  assert.equal(pkg.name, 'cad-bridge-wasm');
});
