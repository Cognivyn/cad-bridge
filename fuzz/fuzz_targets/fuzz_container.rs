// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (C) 2026 Cognivyn Infrasys LLP and contributors
//
// This file is part of cad-bridge (MIT OR Apache-2.0).
// See NOTICE and docs/provenance.md for project provenance.

#![no_main]
use cad_bridge_dwg::{decode, read_container};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    // Neither container parsing nor full decode may panic on arbitrary input.
    if let Ok(c) = read_container(data) {
        let _ = c.sections.len();
    }
    let _ = decode(data);
});
