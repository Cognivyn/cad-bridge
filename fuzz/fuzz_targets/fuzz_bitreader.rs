// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (C) 2026 Cognivyn Infrasys LLP and contributors
//
// This file is part of cad-bridge (MIT OR Apache-2.0).
// See NOTICE and docs/provenance.md for project provenance.

#![no_main]
use cad_bridge_bits::BitReader;
use cad_bridge_core::DwgVersion;
use libfuzzer_sys::fuzz_target;

const VERSIONS: [DwgVersion; 8] = [
    DwgVersion::R13,
    DwgVersion::R14,
    DwgVersion::R2000,
    DwgVersion::R2004,
    DwgVersion::R2007,
    DwgVersion::R2010,
    DwgVersion::R2013,
    DwgVersion::R2018,
];

fuzz_target!(|data: &[u8]| {
    if data.is_empty() {
        return;
    }
    let version = VERSIONS[(data[0] as usize) % VERSIONS.len()];
    let mut r = BitReader::new(&data[1..], version, 4);
    // Drive every codec; errors are fine, panics are not.
    let _ = r.read_b();
    let _ = r.read_bb();
    let _ = r.read_4bits();
    let _ = r.read_rc();
    let _ = r.read_rs();
    let _ = r.read_rs_be();
    let _ = r.read_rl();
    let _ = r.read_rll();
    let _ = r.read_rd();
    let _ = r.read_bs();
    let _ = r.read_bl();
    let _ = r.read_bd();
    let _ = r.read_dd(1.0);
    let _ = r.read_bt();
    let _ = r.read_mc();
    let _ = r.read_umc();
    let _ = r.read_ms();
    let _ = r.read_h(0);
    let _ = r.read_cmc();
    let _ = r.read_t();
    let _ = r.read_be();
    let _ = r.read_bll();
    let _ = r.read_bot();
    let _ = r.pos();
});
