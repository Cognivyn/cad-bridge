// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (C) 2026 Cognivyn Infrasys LLP and contributors
//
// This file is part of cad-bridge (MIT OR Apache-2.0).
// See NOTICE and docs/provenance.md for project provenance.

//! DWG handle representation.

use std::fmt;

/// A DWG handle: a 4-bit reference code and up to 64 bits of value
/// (ODA spec §2.13 HANDLE REFERENCES).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct Handle {
    /// Reference code (`0` = hard owner / plain, `2` = soft owner,
    /// `4` = soft pointer, `5` = hard pointer, `6` = soft owner, …).
    pub code: u8,
    /// Numeric handle value.
    pub value: u64,
    /// Number of bytes the value occupied in the stream (0..=8).
    pub size: u8,
}

impl Handle {
    /// A null handle (value 0, no bytes).
    pub const NULL: Handle = Handle {
        code: 0,
        value: 0,
        size: 0,
    };

    /// Create a handle with the given code and value.
    pub const fn new(code: u8, value: u64) -> Self {
        Handle {
            code,
            value,
            size: 0,
        }
    }

    /// True when the numeric value is 0 (absent / null).
    pub const fn is_null(self) -> bool {
        self.value == 0
    }

    /// Numeric value as a handle id.
    pub const fn value(self) -> u64 {
        self.value
    }
}

impl fmt::Display for Handle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:X}", self.value)
    }
}
