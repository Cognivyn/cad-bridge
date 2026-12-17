// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (C) 2026 Cognivyn Infrasys LLP and contributors
//
// Implemented from the ODA Open Design Specification for .dwg files (v5.x)
// and the Autodesk DXF Reference. See docs/provenance.md.

//! DWG physical container and object decoding.
//!
//! Stage 1 ([`container`]) reads the physical container of a DWG file:
//! section locator table (R13–R2000), encrypted R2004 header + system page
//! map + section info (R2004/R2010+), or Reed–Solomon coded R2007 file header
//! plus pages map and sections map (R2007). Stage 2 ([`objects`]) parses the
//! handle map and decodes the object streams into a
//! [`cad_bridge_core::Document`].
//!
//! Decoders are implemented from the ODA Open Design Specification for .dwg
//! files (v5.x) and the Autodesk DXF Reference; section numbers are cited in
//! comments.
//!
//! - R13–R2000: section locator table at 0x19 (ODA spec §3.2.6).
//! - R2004 and R2010+: masked `AcFssFcAJMB` header at 0x80, system page map,
//!   data section map, compressed section pages (ODA spec §4, §6, §7).
//! - R2007: Reed-Solomon coded file header at 0x80, pages map at 0x480,
//!   sections map (ODA spec §5).

#![forbid(unsafe_code)]

pub mod container;
pub mod objects;

pub use container::{read_container, Container, ContainerError, Section, SectionId};
pub use objects::{decode_objects, read_handle_map, DwgError, HandleEntry};

use cad_bridge_core::Document;

/// Read a DWG file and decode all supported objects into a [`Document`].
pub fn decode(file: &[u8]) -> Result<Document, DwgError> {
    let container = read_container(file)?;
    decode_objects(&container, file)
}
