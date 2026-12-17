// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (C) 2026 Cognivyn Infrasys LLP and contributors
//
// This file is part of cad-bridge (MIT OR Apache-2.0).
// See NOTICE and docs/provenance.md for project provenance.

//! `cb` short alias for the cad-bridge CLI.

fn main() -> std::process::ExitCode {
    cad_bridge_cli::run()
}
