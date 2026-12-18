// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (C) 2026 Cognivyn Infrasys LLP and contributors
//
// This file is part of cad-bridge (MIT OR Apache-2.0).
// See NOTICE and docs/provenance.md for project provenance.

//! PyO3 Python binding for `cad-bridge` (built with the `python` feature,
//! which maturin enables).
//!
//! Exposes `convert_dwg_to_dxf(data) -> bytes`, `audit_dwg(data) -> AuditReport`
//! and `__version__` to the `cad_bridge._core` extension module. Conversion is
//! local and offline; nothing is written to disk or the network.

#![cfg(feature = "python")]

use pyo3::exceptions::{PyRuntimeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyBytes, PyDict};

/// BRMR owner-handle audit report returned by `audit_dwg`.
#[pyclass]
#[derive(Clone, Debug)]
pub struct AuditReport {
    /// Objects with a missing owner handle that were examined.
    #[pyo3(get)]
    pub scanned: usize,
    /// Owners recovered from exactly one back-reference.
    #[pyo3(get)]
    pub repaired: usize,
    /// Objects left untouched because more than one parent listed them.
    #[pyo3(get)]
    pub abstained_ambiguous: usize,
    /// Objects left untouched because no parent listed them.
    #[pyo3(get)]
    pub abstained_no_parent: usize,
    /// Uppercase hex handles still without an owner after BRMR.
    #[pyo3(get)]
    pub missing_owner_handles: Vec<String>,
}

#[pymethods]
impl AuditReport {
    fn __repr__(&self) -> String {
        format!(
            "AuditReport(scanned={}, repaired={}, abstained_ambiguous={}, abstained_no_parent={}, missing_owner_handles={:?})",
            self.scanned,
            self.repaired,
            self.abstained_ambiguous,
            self.abstained_no_parent,
            self.missing_owner_handles
        )
    }

    /// Return the report as a plain `dict` with the same keys as the CLI JSON.
    fn to_dict<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let dict = PyDict::new(py);
        dict.set_item("scanned", self.scanned)?;
        dict.set_item("repaired", self.repaired)?;
        dict.set_item("abstained_ambiguous", self.abstained_ambiguous)?;
        dict.set_item("abstained_no_parent", self.abstained_no_parent)?;
        dict.set_item("missing_owner_handles", self.missing_owner_handles.clone())?;
        Ok(dict)
    }
}

fn parse_error(e: cad_bridge_dwg::DwgError) -> PyErr {
    PyValueError::new_err(format!("DWG parse error: {e}"))
}

/// Convert DWG bytes to ASCII DXF bytes.
#[pyfunction]
fn convert_dwg_to_dxf<'py>(py: Python<'py>, data: &[u8]) -> PyResult<Bound<'py, PyBytes>> {
    let doc = cad_bridge_dwg::decode(data).map_err(parse_error)?;
    let dxf = cad_bridge_dxf::write(&doc)
        .map_err(|e| PyRuntimeError::new_err(format!("DXF write error: {e}")))?;
    Ok(PyBytes::new(py, &dxf))
}

/// Decode DWG bytes and run BRMR owner-handle recovery.
///
/// Mirrors `cad-bridge audit <file> --json`; no DXF is returned.
#[pyfunction]
fn audit_dwg(data: &[u8]) -> PyResult<AuditReport> {
    let doc = cad_bridge_dwg::decode(data).map_err(parse_error)?;
    let out = cad_bridge_dxf::write_with_audit(&doc)
        .map_err(|e| PyRuntimeError::new_err(format!("audit failed: {e}")))?;
    Ok(AuditReport {
        scanned: out.brmr.scanned,
        repaired: out.brmr.repaired,
        abstained_ambiguous: out.brmr.abstained_ambiguous,
        abstained_no_parent: out.brmr.abstained_no_parent,
        missing_owner_handles: out
            .missing_owner_handles
            .iter()
            .map(|h| format!("{h:X}"))
            .collect(),
    })
}

#[pymodule]
fn _core(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add("__version__", env!("CARGO_PKG_VERSION"))?;
    m.add_function(wrap_pyfunction!(convert_dwg_to_dxf, m)?)?;
    m.add_function(wrap_pyfunction!(audit_dwg, m)?)?;
    m.add_class::<AuditReport>()?;
    Ok(())
}
