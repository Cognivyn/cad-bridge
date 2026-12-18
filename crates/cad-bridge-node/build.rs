// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (C) 2026 Cognivyn Infrasys LLP and contributors
//
// This file is part of cad-bridge (MIT OR Apache-2.0).
// See NOTICE and docs/provenance.md for project provenance.

fn main() {
    // Only set up N-API linking when building the Node addon (`--features node`,
    // which the napi CLI enables). A plain `cargo test --workspace` stays free
    // of Node/Windows-GNU libnode requirements.
    if std::env::var_os("CARGO_FEATURE_NODE").is_some() {
        napi_build::setup();
    }
}
