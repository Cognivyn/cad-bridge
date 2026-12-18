// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (C) 2026 Cognivyn Infrasys LLP and contributors
//
// This file is part of cad-bridge (MIT OR Apache-2.0).
// See NOTICE and docs/provenance.md for project provenance.

//! napi-rs Node.js binding for `cad-bridge`.
//!
//! Exposes the same two operations as the CLI to JavaScript:
//! `convertDwgToDxf(data)` → DXF `Buffer`, and `auditDwg(data)` → BRMR report.
//! Conversion is local and offline; nothing is written to disk or the network.

#![cfg(feature = "node")]

use napi::bindgen_prelude::Buffer;
use napi::{Error, Result, Status};
use napi_derive::napi;

use cad_bridge_core::BrmrReport;

/// Convert a DWG buffer to ASCII DXF bytes.
#[napi]
pub fn convert_dwg_to_dxf(data: Buffer) -> Result<Buffer> {
    let doc = cad_bridge_dwg::decode(&data)
        .map_err(|e| Error::new(Status::InvalidArg, format!("DWG parse error: {e}")))?;
    let dxf = cad_bridge_dxf::write(&doc)
        .map_err(|e| Error::new(Status::GenericFailure, format!("DXF write error: {e}")))?;
    Ok(Buffer::from(dxf))
}

/// BRMR owner-handle audit report for a DWG buffer.
#[napi(object)]
pub struct AuditReport {
    /// Objects with a missing owner handle that were examined.
    pub scanned: u32,
    /// Owners recovered from exactly one back-reference.
    pub repaired: u32,
    /// Objects left untouched because more than one parent listed them.
    pub abstained_ambiguous: u32,
    /// Objects left untouched because no parent listed them.
    pub abstained_no_parent: u32,
    /// Uppercase hex handles still without an owner after BRMR.
    pub missing_owner_handles: Vec<String>,
}

impl From<&cad_bridge_dxf::DxfOutput> for AuditReport {
    fn from(out: &cad_bridge_dxf::DxfOutput) -> Self {
        AuditReport {
            scanned: out.brmr.scanned as u32,
            repaired: out.brmr.repaired as u32,
            abstained_ambiguous: out.brmr.abstained_ambiguous as u32,
            abstained_no_parent: out.brmr.abstained_no_parent as u32,
            missing_owner_handles: out
                .missing_owner_handles
                .iter()
                .map(|h| format!("{h:X}"))
                .collect(),
        }
    }
}

/// Decode a DWG buffer and run BRMR owner-handle recovery.
///
/// This mirrors `cad-bridge audit <file> --json`; no DXF is returned.
#[napi]
pub fn audit_dwg(data: Buffer) -> Result<AuditReport> {
    let doc = cad_bridge_dwg::decode(&data)
        .map_err(|e| Error::new(Status::InvalidArg, format!("DWG parse error: {e}")))?;
    let out = cad_bridge_dxf::write_with_audit(&doc)
        .map_err(|e| Error::new(Status::GenericFailure, format!("audit failed: {e}")))?;
    Ok(AuditReport::from(&out))
}

/// Package version (`CARGO_PKG_VERSION`).
#[napi]
pub fn version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// Map a raw BRMR report to the JS-facing shape (shared with unit tests).
#[allow(dead_code)]
fn audit_report(report: BrmrReport, missing: &[u64]) -> AuditReport {
    AuditReport {
        scanned: report.scanned as u32,
        repaired: report.repaired as u32,
        abstained_ambiguous: report.abstained_ambiguous as u32,
        abstained_no_parent: report.abstained_no_parent as u32,
        missing_owner_handles: missing.iter().map(|h| format!("{h:X}")).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Minimal valid R13 DWG: header magic, one section locator (Handles,
    /// empty). Exercises the container + object decoder + DXF writer path.
    fn minimal_r13() -> Vec<u8> {
        let mut buf = vec![0u8; 0x22];
        buf[..6].copy_from_slice(b"AC1012");
        buf[0x15..0x19].copy_from_slice(&1u32.to_le_bytes());
        buf[0x19] = 2; // Handles section
        buf[0x1a..0x1e].copy_from_slice(&0x22u32.to_le_bytes());
        buf[0x1e..0x22].copy_from_slice(&0u32.to_le_bytes());
        buf
    }

    #[test]
    fn audit_report_formats_handles_as_uppercase_hex() {
        let report = BrmrReport {
            scanned: 2,
            repaired: 1,
            abstained_ambiguous: 1,
            abstained_no_parent: 0,
        };
        let out = audit_report(report, &[0x1a, 0xff]);
        assert_eq!(out.scanned, 2);
        assert_eq!(out.missing_owner_handles, vec!["1A", "FF"]);
    }

    #[test]
    fn core_roundtrip_produces_dxf() {
        let dwg = minimal_r13();
        let doc = cad_bridge_dwg::decode(&dwg).expect("decode minimal R13");
        let dxf = cad_bridge_dxf::write(&doc).expect("write DXF");
        let text = String::from_utf8(dxf).expect("DXF is UTF-8");
        assert!(text.contains("AC1012"));
        assert!(text.contains("SECTION"));
    }
}
