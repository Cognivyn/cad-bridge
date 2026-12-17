// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (C) 2026 Cognivyn Infrasys LLP and contributors
//
// This file is part of cad-bridge (MIT OR Apache-2.0).
// See NOTICE and docs/provenance.md for project provenance.

//! DWG colour (`CMC`) representation.

/// A DWG colour (ODA spec §2.11 CmColor).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CmColor {
    /// AutoCAD Color Index (0 = ByBlock, 256 = ByLayer).
    pub index: i16,
    /// `0xMMRRGGBB`: method in the high byte, RGB in the low 24 bits.
    pub rgb: u32,
    /// Truecolor method (`0xc0` ByLayer, `0xc1` ByBlock, `0xc2` RGB,
    /// `0xc3` ACI, `0xc8` …).
    pub method: u8,
    /// Colour name / book flag byte.
    pub flag: u8,
    /// Colour name (when `flag & 1`).
    pub name: Option<String>,
    /// Colour book name (when `flag & 2`).
    pub book_name: Option<String>,
}

impl CmColor {
    /// The ACI index.
    pub const fn index(&self) -> i16 {
        self.index
    }

    /// The 24-bit RGB value.
    pub const fn rgb(&self) -> u32 {
        self.rgb & 0x00ff_ffff
    }
}
