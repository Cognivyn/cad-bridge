// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (C) 2026 Cognivyn Infrasys LLP and contributors
//
// This file is part of cad-bridge (MIT OR Apache-2.0).
// See NOTICE and docs/provenance.md for project provenance.

//! DWG version enumeration.
//!
//! Version is data: it drives codec widths, section offsets and the DXF
//! `ACADVER`. Code matches on the enumerated version; there is no "R2018 or
//! newer" branch.

use std::fmt;

/// DWG release, R13 through R2018.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DwgVersion {
    /// R13 (`AC1012`).
    R13,
    /// R14 (`AC1014`).
    R14,
    /// R2000 (`AC1015`).
    R2000,
    /// R2004 (`AC1018`).
    R2004,
    /// R2007 (`AC1021`).
    R2007,
    /// R2010 (`AC1024`).
    R2010,
    /// R2013 (`AC1027`).
    R2013,
    /// R2018 (`AC1032`).
    R2018,
}

/// Error returned when the 6-byte magic is not a supported DWG version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnsupportedVersion(pub String);

impl fmt::Display for UnsupportedVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unsupported or invalid DWG version code: {:?}", self.0)
    }
}

impl std::error::Error for UnsupportedVersion {}

impl DwgVersion {
    /// Parse the 6-byte version magic at offset 0 (ODA spec §3.2.1).
    pub fn from_magic(magic: &[u8]) -> Result<Self, UnsupportedVersion> {
        let s = String::from_utf8_lossy(magic);
        let key = s.trim_end_matches('\0');
        match key {
            "AC1012" => Ok(DwgVersion::R13),
            "AC1014" => Ok(DwgVersion::R14),
            "AC1015" => Ok(DwgVersion::R2000),
            "AC1018" => Ok(DwgVersion::R2004),
            "AC1021" => Ok(DwgVersion::R2007),
            "AC1024" => Ok(DwgVersion::R2010),
            "AC1027" => Ok(DwgVersion::R2013),
            "AC1032" => Ok(DwgVersion::R2018),
            _ => Err(UnsupportedVersion(key.to_string())),
        }
    }

    /// The 6-byte magic string.
    pub const fn magic(self) -> &'static str {
        match self {
            DwgVersion::R13 => "AC1012",
            DwgVersion::R14 => "AC1014",
            DwgVersion::R2000 => "AC1015",
            DwgVersion::R2004 => "AC1018",
            DwgVersion::R2007 => "AC1021",
            DwgVersion::R2010 => "AC1024",
            DwgVersion::R2013 => "AC1027",
            DwgVersion::R2018 => "AC1032",
        }
    }

    /// DXF `ACADVER` value written in the HEADER section. Matches the source
    /// DWG (plan §5.7).
    pub const fn acadver(self) -> &'static str {
        self.magic()
    }

    /// Human-readable release name (`R2000`, `R2007`, …).
    pub const fn release(self) -> &'static str {
        match self {
            DwgVersion::R13 => "R13",
            DwgVersion::R14 => "R14",
            DwgVersion::R2000 => "R2000",
            DwgVersion::R2004 => "R2004",
            DwgVersion::R2007 => "R2007",
            DwgVersion::R2010 => "R2010",
            DwgVersion::R2013 => "R2013",
            DwgVersion::R2018 => "R2018",
        }
    }

    /// True for R2004 and later (compressed section container).
    pub const fn is_r2004_plus(self) -> bool {
        matches!(
            self,
            DwgVersion::R2004
                | DwgVersion::R2007
                | DwgVersion::R2010
                | DwgVersion::R2013
                | DwgVersion::R2018
        )
    }

    /// True for R2007 and later (R21 container, TU strings, separate handle
    /// and string streams).
    pub const fn is_r2007_plus(self) -> bool {
        matches!(
            self,
            DwgVersion::R2007 | DwgVersion::R2010 | DwgVersion::R2013 | DwgVersion::R2018
        )
    }

    /// True for R2004 and later (truecolor CMC encoding).
    pub const fn has_truecolor(self) -> bool {
        self.is_r2004_plus()
    }
}

impl fmt::Display for DwgVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({})", self.release(), self.magic())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn magic_roundtrip() {
        for v in [
            DwgVersion::R13,
            DwgVersion::R14,
            DwgVersion::R2000,
            DwgVersion::R2004,
            DwgVersion::R2007,
            DwgVersion::R2010,
            DwgVersion::R2013,
            DwgVersion::R2018,
        ] {
            assert_eq!(DwgVersion::from_magic(v.magic().as_bytes()).unwrap(), v);
            assert_eq!(v.acadver(), v.magic());
        }
    }

    #[test]
    fn rejects_pre_r13_and_garbage() {
        assert!(DwgVersion::from_magic(b"AC1009").is_err());
        assert!(DwgVersion::from_magic(b"MC0.0\0").is_err());
        assert!(DwgVersion::from_magic(b"junk!!").is_err());
    }
}
