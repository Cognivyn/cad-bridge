// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (C) 2026 Cognivyn Infrasys LLP and contributors
//
// This file is part of cad-bridge (MIT OR Apache-2.0).
// See NOTICE and docs/provenance.md for project provenance.

//! Core document DOM, DWG version types and BRMR audit for `cad-bridge`.
//!
//! This crate has **no** dependency on any other `cad-bridge-*` crate and no
//! dependency on any language binding.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod audit;
pub mod color;
pub mod document;
pub mod handle;
pub mod version;

pub use audit::{recover_orphan_owners, BrmrReport};
pub use color::CmColor;
pub use document::{
    Arc, Attribute, Block, BlockHeader, Circle, Dictionary, Dimension, DimensionKind, Document,
    Ellipse, EndBlk, Entity, EntityCommon, Face3D, Hatch, HatchEdge, HatchPath, HatchPatternLine,
    Insert, Layer, Line, Ltype, LtypeDash, LwPolyline, MText, Object, ObjectKind, Point,
    Polyline2D, SeqEnd, Solid, Spline, Style, Text, Vec3, Vertex2D,
};
pub use handle::Handle;
pub use version::{DwgVersion, UnsupportedVersion};
