// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (C) 2026 Cognivyn Infrasys LLP and contributors
//
// This file is part of cad-bridge (MIT OR Apache-2.0).
// See NOTICE and docs/provenance.md for project provenance.

'use strict';

// Loader for the native napi-rs addon. The addon itself is built in M9;
// until then this module fails with a clear message instead of a cryptic
// MODULE_NOT_FOUND.
let native;
try {
  native = require('./cad-bridge.node');
} catch (err) {
  throw new Error(
    'cad-bridge native addon is not built yet. Run `bun run build:js` (or `bun run build` at the repo root) (requires the napi-rs binding from milestone M9).',
    { cause: err },
  );
}

module.exports = {
  convertDwgToDxf: native.convertDwgToDxf,
  auditDwg: native.auditDwg,
};
