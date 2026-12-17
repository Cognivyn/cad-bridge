// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (C) 2026 Cognivyn Infrasys LLP and contributors
//
// This file is part of cad-bridge (MIT OR Apache-2.0).
// See NOTICE and docs/provenance.md for project provenance.

#![no_main]
use cad_bridge_rs::{rs_decode, RsConfig};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let config = if data.first().copied().unwrap_or(0) & 1 == 0 {
        RsConfig::System
    } else {
        RsConfig::Data
    };
    let payload = if data.len() > 1 { &data[1..] } else { &[] };
    let _ = rs_decode(payload, config);
});
