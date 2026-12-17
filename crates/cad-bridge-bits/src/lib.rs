// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (C) 2026 Cognivyn Infrasys LLP and contributors
//
// Implemented from the ODA Open Design Specification for .dwg files (v5.x)
// and the Autodesk DXF Reference. See docs/provenance.md.

//! Bitstream reader and DWG bit-code vocabulary.
//!
//! Implements ODA Open Design Specification §2. Bits are read **MSB-first**
//! within each byte (bit 7 first) and the reader tracks an absolute bit
//! position so every consumed bit is accounted for in [`BitReader::pos`].
//!
//! Codecs: `B`, `BB`, `4BITS`, `RC`, `RS`, `RS_BE`, `RL`, `RLL`, `RD`, `BS`
//! (BITSHORT §2.2), `BL` (BITLONG §2.3), `BLL` (§2.4), `BD` (BITDOUBLE §2.5),
//! `MC`/`UMC` (MODULAR CHARS §2.6), `MS` (MODULAR SHORTS §2.7), `BE` (§2.8),
//! `DD` (§2.9), `BT` (§2.10), `CMC` (§2.11), `BOT` (§2.12), `H` (§2.13),
//! `TV`/`TU`/`T` (strings).

#![forbid(unsafe_code)]

use cad_bridge_core::{CmColor, DwgVersion, Handle};

/// Errors returned by [`BitReader`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BitError {
    /// Read past the end of the stream.
    UnexpectedEof,
    /// Handle code/size invalid (ODA spec §2.13).
    InvalidHandle,
    /// Reserved 2-bit code or malformed modular value.
    ReservedCode(&'static str),
}

impl std::fmt::Display for BitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BitError::UnexpectedEof => write!(f, "unexpected end of bitstream"),
            BitError::InvalidHandle => write!(f, "invalid handle reference"),
            BitError::ReservedCode(what) => write!(f, "reserved or invalid code: {what}"),
        }
    }
}

impl std::error::Error for BitError {}

/// MSB-first bitstream reader over a byte slice.
#[derive(Debug, Clone)]
pub struct BitReader<'a> {
    data: &'a [u8],
    bit_pos: usize,
    version: DwgVersion,
    handle_size: u8,
}

impl<'a> BitReader<'a> {
    /// Create a reader. `handle_size` is kept for callers that need the
    /// drawing handle-size byte; ODA spec §2.13 stores the byte count in the
    /// low nibble of every `H` code byte, so [`BitReader::read_h`] follows the
    /// stream.
    pub fn new(bytes: &'a [u8], version: DwgVersion, handle_size: u8) -> Self {
        BitReader {
            data: bytes,
            bit_pos: 0,
            version,
            handle_size,
        }
    }

    /// Source DWG version.
    pub fn version(&self) -> DwgVersion {
        self.version
    }

    /// Drawing handle-size byte passed to [`BitReader::new`].
    pub fn handle_size(&self) -> u8 {
        self.handle_size
    }

    /// Total bits consumed so far.
    pub fn pos(&self) -> usize {
        self.bit_pos
    }

    /// Total bits in the stream.
    pub fn bit_len(&self) -> usize {
        self.data.len() * 8
    }

    /// Bits left in the stream.
    pub fn bits_left(&self) -> usize {
        self.bit_len().saturating_sub(self.bit_pos)
    }

    /// Move to an absolute bit position.
    pub fn set_pos(&mut self, bit_pos: usize) -> Result<(), BitError> {
        if bit_pos > self.bit_len() {
            return Err(BitError::UnexpectedEof);
        }
        self.bit_pos = bit_pos;
        Ok(())
    }

    /// Byte offset of the current position (rounded down).
    pub fn byte_pos(&self) -> usize {
        self.bit_pos / 8
    }

    /// Discard the remaining bits of the current byte.
    pub fn align_byte(&mut self) {
        let next = (self.bit_pos + 7) & !7;
        self.bit_pos = next.min(self.bit_len());
    }

    fn next_bit(&mut self) -> Result<u8, BitError> {
        if self.bit_pos >= self.bit_len() {
            return Err(BitError::UnexpectedEof);
        }
        let byte = self.data[self.bit_pos / 8];
        let shift = 7 - (self.bit_pos % 8);
        self.bit_pos += 1;
        Ok((byte >> shift) & 1)
    }

    /// Read `n` (<= 64) bits MSB-first into a u64.
    fn read_bits(&mut self, n: u32) -> Result<u64, BitError> {
        debug_assert!(n <= 64);
        if self.bits_left() < n as usize {
            return Err(BitError::UnexpectedEof);
        }
        let mut value = 0u64;
        for _ in 0..n {
            value = (value << 1) | self.next_bit()? as u64;
        }
        Ok(value)
    }

    /// `B` — one bit (ODA spec §2.1).
    pub fn read_b(&mut self) -> Result<bool, BitError> {
        Ok(self.next_bit()? != 0)
    }

    /// `BB` — two bits, MSB first.
    pub fn read_bb(&mut self) -> Result<u8, BitError> {
        Ok(self.read_bits(2)? as u8)
    }

    /// `4BITS` — four bits, MSB first.
    pub fn read_4bits(&mut self) -> Result<u8, BitError> {
        Ok(self.read_bits(4)? as u8)
    }

    /// `RC` — raw byte, bit-aligned (ODA spec §2).
    pub fn read_rc(&mut self) -> Result<u8, BitError> {
        Ok(self.read_bits(8)? as u8)
    }

    /// `RS` — raw little-endian 16-bit (ODA spec §2).
    pub fn read_rs(&mut self) -> Result<u16, BitError> {
        let lo = self.read_rc()? as u16;
        let hi = self.read_rc()? as u16;
        Ok((hi << 8) | lo)
    }

    /// `RS_BE` — raw big-endian 16-bit.
    pub fn read_rs_be(&mut self) -> Result<u16, BitError> {
        let hi = self.read_rc()? as u16;
        let lo = self.read_rc()? as u16;
        Ok((hi << 8) | lo)
    }

    /// `RL` — raw little-endian 32-bit (ODA spec §2).
    pub fn read_rl(&mut self) -> Result<u32, BitError> {
        let lo = self.read_rs()? as u32;
        let hi = self.read_rs()? as u32;
        Ok((hi << 16) | lo)
    }

    /// `RLL` — raw little-endian 64-bit (ODA spec §2).
    pub fn read_rll(&mut self) -> Result<u64, BitError> {
        let lo = self.read_rl()? as u64;
        let hi = self.read_rl()? as u64;
        Ok((hi << 32) | lo)
    }

    /// `RD` — raw IEEE-754 double, little-endian (ODA spec §2).
    pub fn read_rd(&mut self) -> Result<f64, BitError> {
        Ok(f64::from_bits(self.read_rll()?))
    }

    /// `BS` — BITSHORT (ODA spec §2.2):
    /// `00` = 16-bit RS, `01` = 8-bit RC, `10` = 0, `11` = 256.
    pub fn read_bs(&mut self) -> Result<i16, BitError> {
        match self.read_bb()? {
            0 => Ok(self.read_rs()? as i16),
            1 => Ok(self.read_rc()? as i16),
            2 => Ok(0),
            _ => Ok(256),
        }
    }

    /// `BL` — BITLONG (ODA spec §2.3):
    /// `00` = 32-bit RL, `01` = 8-bit RC, `10` = 0, `11` = reserved (mapped
    /// to 256 for compatibility with real files).
    pub fn read_bl(&mut self) -> Result<i32, BitError> {
        match self.read_bb()? {
            0 => Ok(self.read_rl()? as i32),
            1 => Ok(self.read_rc()? as i32),
            2 => Ok(0),
            _ => Ok(256),
        }
    }

    /// `BD` — BITDOUBLE (ODA spec §2.5):
    /// `00` = raw double, `01` = 1.0, `10` = 0.0, `11` = reserved (error).
    pub fn read_bd(&mut self) -> Result<f64, BitError> {
        match self.read_bb()? {
            0 => self.read_rd(),
            1 => Ok(1.0),
            2 => Ok(0.0),
            _ => Err(BitError::ReservedCode("BD 11")),
        }
    }

    /// `DD` — BitDouble with Default (ODA spec §2.9):
    /// `00` = default, `01` = replace low 4 bytes (LE order), `10` = replace
    /// 6 bytes in order `[4,5,0,1,2,3]`, `11` = raw double.
    pub fn read_dd(&mut self, default: f64) -> Result<f64, BitError> {
        let code = self.read_bb()?;
        if code == 0 {
            return Ok(default);
        }
        if code == 3 {
            return self.read_rd();
        }
        let mut bits = default.to_bits();
        if code == 2 {
            // ODA spec §2.9: patch bytes 5 and 6 first, then bytes 0-3.
            const ORDER: [u32; 6] = [4, 5, 0, 1, 2, 3];
            for &index in &ORDER {
                let shift = 8 * index;
                let byte = self.read_rc()? as u64;
                bits = (bits & !(0xffu64 << shift)) | (byte << shift);
            }
        } else {
            for index in 0..4u32 {
                let shift = 8 * index;
                let byte = self.read_rc()? as u64;
                bits = (bits & !(0xffu64 << shift)) | (byte << shift);
            }
        }
        Ok(f64::from_bits(bits))
    }

    /// `BT` — BitThickness (ODA spec §2.10): for R2000+ a flag bit
    /// (`1` = 0.0, `0` = BD), before R2000 a plain BD.
    pub fn read_bt(&mut self) -> Result<f64, BitError> {
        if self.version >= DwgVersion::R2000 {
            if self.next_bit()? != 0 {
                Ok(0.0)
            } else {
                self.read_bd()
            }
        } else {
            self.read_bd()
        }
    }

    /// `MC` — signed modular char, max 5 bytes (ODA spec §2.6).
    pub fn read_mc(&mut self) -> Result<i64, BitError> {
        let mut value: u64 = 0;
        let mut negative = false;
        let mut shift = 0u32;
        for _ in 0..5 {
            let mut byte = self.read_rc()?;
            if byte & 0x80 == 0 {
                if byte & 0x40 != 0 {
                    negative = true;
                    byte &= 0xbf;
                }
                value |= (byte as u64) << shift;
                if value > i32::MAX as u64 {
                    return Err(BitError::ReservedCode("MC overflow"));
                }
                return Ok(if negative {
                    -(value as i64)
                } else {
                    value as i64
                });
            }
            byte &= 0x7f;
            value |= (byte as u64) << shift;
            shift += 7;
        }
        Err(BitError::ReservedCode("MC too long"))
    }

    /// `UMC` — unsigned modular char, max 10 bytes (ODA spec §2.6).
    pub fn read_umc(&mut self) -> Result<u64, BitError> {
        let mut result: u64 = 0;
        for shift in (0..64u32).step_by(7) {
            let before = self.bit_pos;
            let byte = self.read_rc()?;
            if self.bit_pos == before || (shift == 63 && byte > 1) {
                break;
            }
            result |= ((byte & 0x7f) as u64) << shift;
            if byte & 0x80 == 0 {
                return Ok(result);
            }
        }
        Err(BitError::ReservedCode("UMC invalid"))
    }

    /// `MS` — MODULAR SHORT (ODA spec §2.7), max 2 words.
    pub fn read_ms(&mut self) -> Result<i32, BitError> {
        let mut result: i32 = 0;
        for shift in [0u32, 15] {
            let mut word = self.read_rs()?;
            if word & 0x8000 == 0 {
                result |= (word as i32) << shift;
                return Ok(result);
            }
            word &= 0x7fff;
            result |= (word as i32) << shift;
        }
        Err(BitError::ReservedCode("MS invalid"))
    }

    /// `H` — HANDLE REFERENCE (ODA spec §2.13). The reference code is the high
    /// nibble of the first byte and the byte count is the low nibble, so the
    /// `_ref_type` parameter is accepted for API stability but the stream value
    /// is authoritative.
    pub fn read_h(&mut self, _ref_type: u8) -> Result<Handle, BitError> {
        let code_byte = self.read_rc()?;
        let size = code_byte & 0xf;
        let code = (code_byte >> 4) & 0xf;
        if size > 8 || code > 14 {
            return Err(BitError::InvalidHandle);
        }
        let mut value: u64 = 0;
        for _ in 0..size {
            value = (value << 8) | self.read_rc()? as u64;
        }
        Ok(Handle { code, value, size })
    }

    /// Read a handle and return `None` when the raw value is 0, so BRMR can
    /// distinguish "absent" from "explicitly 0".
    pub fn read_opt_h(&mut self, ref_type: u8) -> Result<Option<Handle>, BitError> {
        let handle = self.read_h(ref_type)?;
        if handle.is_null() {
            Ok(None)
        } else {
            Ok(Some(handle))
        }
    }

    /// `TV` — text with BS length, pre-R2007 (ODA spec §2).
    pub fn read_tv(&mut self) -> Result<String, BitError> {
        let len = self.read_bs()?;
        if len < 0 {
            return Err(BitError::ReservedCode("negative TV length"));
        }
        let mut bytes = Vec::with_capacity(len as usize);
        for _ in 0..len {
            bytes.push(self.read_rc()?);
        }
        while bytes.last() == Some(&0) {
            bytes.pop();
        }
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    /// `TU` — text with BS length of UTF-16 code units, R2007+ (ODA spec §2).
    pub fn read_tu(&mut self) -> Result<String, BitError> {
        let len = self.read_bs()?;
        if len < 0 {
            return Err(BitError::ReservedCode("negative TU length"));
        }
        let mut units = Vec::with_capacity(len as usize);
        for _ in 0..len {
            units.push(self.read_rs()?);
        }
        while units.last() == Some(&0) {
            units.pop();
        }
        Ok(String::from_utf16_lossy(&units))
    }

    /// `T` — version-dependent text: TU for R2007+, TV before.
    pub fn read_t(&mut self) -> Result<String, BitError> {
        if self.version >= DwgVersion::R2007 {
            self.read_tu()
        } else {
            self.read_tv()
        }
    }

    /// `CMC` — CmColor (ODA spec §2.11). String fields are read from the same
    /// stream; use [`BitReader::read_cmc_with_strings`] when the file has a
    /// separate string stream (R2007+).
    pub fn read_cmc(&mut self) -> Result<CmColor, BitError> {
        let mut dummy = BitReader::new(&[], self.version, self.handle_size);
        self.read_cmc_inner(&mut dummy, false)
    }

    /// `CMC` with a separate string stream for the colour name/book name.
    pub fn read_cmc_with_strings(
        &mut self,
        str_reader: &mut BitReader<'_>,
    ) -> Result<CmColor, BitError> {
        self.read_cmc_inner(str_reader, true)
    }

    fn read_cmc_inner(
        &mut self,
        str_reader: &mut BitReader<'_>,
        separate_strings: bool,
    ) -> Result<CmColor, BitError> {
        let mut color = CmColor {
            index: self.read_bs()?,
            ..CmColor::default()
        };
        if self.version >= DwgVersion::R2004 {
            color.rgb = self.read_bl()? as u32;
            color.method = (color.rgb >> 24) as u8;
            color.flag = self.read_rc()?;
            if color.flag < 4 {
                if color.flag & 1 != 0 {
                    color.name = Some(if separate_strings {
                        str_reader.read_t()?
                    } else {
                        self.read_t()?
                    });
                }
                if color.flag & 2 != 0 {
                    color.book_name = Some(if separate_strings {
                        str_reader.read_t()?
                    } else {
                        self.read_t()?
                    });
                }
            } else {
                color.flag = 0;
            }
            if !(0xc0..=0xc8).contains(&color.method) {
                color.method = 0xc2;
                color.rgb = 0xc200_0000 | (color.rgb & 0x00ff_ffff);
            }
            // ODA spec §2.11 keeps a usable supplied index; otherwise derive
            // it from the method.
            if !(color.index > 0 && color.index < 256) {
                if color.method == 0xc0 {
                    color.index = 256;
                } else if color.method == 0xc1 {
                    color.index = 0;
                } else if color.method == 0xc3 && (color.rgb & 0x00ff_ff00) == 0 {
                    color.index = (color.rgb & 0xff) as i16;
                }
            }
        }
        Ok(color)
    }

    /// `BE` — Bit Extrusion (ODA spec §2.8).
    pub fn read_be(&mut self) -> Result<(f64, f64, f64), BitError> {
        if self.version >= DwgVersion::R2000 && self.next_bit()? != 0 {
            return Ok((0.0, 0.0, 1.0));
        }
        let x = self.read_bd()?;
        let y = self.read_bd()?;
        let mut z = self.read_bd()?;
        if x == 0.0 && y == 0.0 {
            z = if z <= 0.0 { -1.0 } else { 1.0 };
        }
        Ok((x, y, z))
    }

    /// `BLL` — BITLONGLONG (ODA spec §2.4).
    pub fn read_bll(&mut self) -> Result<u64, BitError> {
        let len = ((self.read_bb()? as u32) << 1) | self.next_bit()? as u32;
        match len {
            1 => Ok(self.read_rc()? as u64),
            2 => Ok(self.read_rs()? as u64),
            4 => Ok(self.read_rl()? as u64),
            n => {
                let mut result = 0u64;
                for i in 0..n.min(8) {
                    result |= (self.read_rc()? as u64) << (8 * i);
                }
                Ok(result)
            }
        }
    }

    /// `BOT` — object type for R2010+ (ODA spec §2.12).
    pub fn read_bot(&mut self) -> Result<u16, BitError> {
        match self.read_bb()? {
            0 => Ok(self.read_rc()? as u16),
            1 => Ok(self.read_rc()? as u16 + 0x1f0),
            _ => self.read_rs(),
        }
    }

    /// Read a fixed number of raw bytes.
    pub fn read_bytes(&mut self, n: usize) -> Result<Vec<u8>, BitError> {
        let mut out = Vec::with_capacity(n);
        for _ in 0..n {
            out.push(self.read_rc()?);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Test-only bit writer (MSB-first) mirroring the reader.
    struct BitWriter {
        bytes: Vec<u8>,
        bit: u8,
    }
    impl BitWriter {
        fn new() -> Self {
            BitWriter {
                bytes: Vec::new(),
                bit: 0,
            }
        }
        fn put_bit(&mut self, b: u8) {
            if self.bit == 0 {
                self.bytes.push(0);
            }
            let i = self.bytes.len() - 1;
            if b != 0 {
                self.bytes[i] |= 0x80 >> self.bit;
            }
            self.bit = (self.bit + 1) % 8;
        }
        fn bb(&mut self, v: u8) -> &mut Self {
            self.put_bit((v >> 1) & 1);
            self.put_bit(v & 1);
            self
        }
        fn rc(&mut self, v: u8) -> &mut Self {
            for i in (0..8).rev() {
                self.put_bit((v >> i) & 1);
            }
            self
        }
        fn bytes(&mut self, bs: &[u8]) -> &mut Self {
            for &b in bs {
                self.rc(b);
            }
            self
        }
        fn rd(&mut self, v: f64) -> &mut Self {
            self.bytes(&v.to_le_bytes())
        }
        fn finish(self) -> Vec<u8> {
            self.bytes
        }
    }

    fn reader(bytes: &[u8]) -> BitReader<'_> {
        BitReader::new(bytes, DwgVersion::R2000, 4)
    }

    #[test]
    fn b_and_bb_are_msb_first() {
        let mut r = reader(&[0b1011_0000]);
        assert!(r.read_b().unwrap());
        assert!(!r.read_b().unwrap());
        assert_eq!(r.read_bb().unwrap(), 0b11);
        assert_eq!(r.pos(), 4);
        assert_eq!(r.read_4bits().unwrap(), 0);
        assert_eq!(r.pos(), 8);
    }

    #[test]
    fn rc_rs_rl_rd_aligned_and_unaligned() {
        let mut r = reader(&[0x12, 0x34, 0x56, 0x78, 0x9a, 0xbc, 0xde, 0xf0]);
        assert_eq!(r.read_rs().unwrap(), 0x3412);
        assert_eq!(r.read_rl().unwrap(), 0xbc9a_7856);

        let mut r = reader(&[0b1000_0000, 0b1000_0000]);
        assert!(r.read_b().unwrap());
        assert_eq!(r.read_rc().unwrap(), 0b0000_0001);
        assert_eq!(r.pos(), 9);

        let bytes = 1.5f64.to_le_bytes();
        let mut r = reader(&bytes);
        assert_eq!(r.read_rd().unwrap(), 1.5);
    }

    #[test]
    fn bs_boundaries() {
        let mut w = BitWriter::new();
        w.bb(0).bytes(&[0x34, 0x12]);
        let bytes = w.finish();
        assert_eq!(reader(&bytes).read_bs().unwrap(), 0x1234);

        let mut w = BitWriter::new();
        w.bb(1).rc(0x7f);
        let bytes = w.finish();
        assert_eq!(reader(&bytes).read_bs().unwrap(), 0x7f);

        let mut w = BitWriter::new();
        w.bb(2);
        assert_eq!(reader(&w.finish()).read_bs().unwrap(), 0);
        let mut w = BitWriter::new();
        w.bb(3);
        assert_eq!(reader(&w.finish()).read_bs().unwrap(), 256);

        let mut w = BitWriter::new();
        w.bb(0).bytes(&[0xff, 0xff]);
        assert_eq!(reader(&w.finish()).read_bs().unwrap(), -1);
        let mut w = BitWriter::new();
        w.bb(0).bytes(&[0x00, 0xff]);
        assert_eq!(reader(&w.finish()).read_bs().unwrap(), -256);
    }

    #[test]
    fn bl_codes() {
        let mut w = BitWriter::new();
        w.bb(0).bytes(&0x1234_5678u32.to_le_bytes());
        assert_eq!(reader(&w.finish()).read_bl().unwrap(), 0x1234_5678);
        let mut w = BitWriter::new();
        w.bb(1).rc(42);
        assert_eq!(reader(&w.finish()).read_bl().unwrap(), 42);
        let mut w = BitWriter::new();
        w.bb(2);
        assert_eq!(reader(&w.finish()).read_bl().unwrap(), 0);
        let mut w = BitWriter::new();
        w.bb(3);
        assert_eq!(reader(&w.finish()).read_bl().unwrap(), 256);
    }

    #[test]
    fn bd_codes() {
        let mut w = BitWriter::new();
        w.bb(1);
        assert_eq!(reader(&w.finish()).read_bd().unwrap(), 1.0);
        let mut w = BitWriter::new();
        w.bb(2);
        assert_eq!(reader(&w.finish()).read_bd().unwrap(), 0.0);
        let mut w = BitWriter::new();
        w.bb(3);
        assert!(reader(&w.finish()).read_bd().is_err());
        let mut w = BitWriter::new();
        w.bb(0).rd(2.25);
        assert_eq!(reader(&w.finish()).read_bd().unwrap(), 2.25);
    }

    #[test]
    fn dd_codes() {
        let default = 1.0f64;
        let mut w = BitWriter::new();
        w.bb(0);
        assert_eq!(reader(&w.finish()).read_dd(default).unwrap(), default);

        let mut w = BitWriter::new();
        w.bb(3).rd(3.5);
        assert_eq!(reader(&w.finish()).read_dd(default).unwrap(), 3.5);

        let mut w = BitWriter::new();
        w.bb(1).bytes(&1.0f64.to_le_bytes()[..4]);
        assert_eq!(reader(&w.finish()).read_dd(1.0).unwrap(), 1.0);

        let default2 = 1.0f64;
        let target = f64::from_bits(default2.to_bits() ^ 0x0000_00aa_bbcc_ddee);
        let tb = target.to_le_bytes();
        let mut w = BitWriter::new();
        w.bb(2);
        for &o in &[4usize, 5, 0, 1, 2, 3] {
            w.rc(tb[o]);
        }
        assert_eq!(reader(&w.finish()).read_dd(default2).unwrap(), target);
    }

    #[test]
    fn bt_version_dependent() {
        let mut r = BitReader::new(&[0b1000_0000], DwgVersion::R2000, 4);
        assert_eq!(r.read_bt().unwrap(), 0.0);
        let mut r = BitReader::new(&[0b0010_0000], DwgVersion::R2000, 4);
        assert_eq!(r.read_bt().unwrap(), 1.0);
        let mut r = BitReader::new(&[0b0100_0000], DwgVersion::R14, 4);
        assert_eq!(r.read_bt().unwrap(), 1.0);
    }

    #[test]
    fn mc_positive_and_negative() {
        // 0x7f has the 0x40 sign bit set: -63 (ODA spec §2.6)
        let mut r = reader(&[0x7f]);
        assert_eq!(r.read_mc().unwrap(), -63);
        // 127 encodes as [0xff, 0x00]
        let mut r = reader(&[0xff, 0x00]);
        assert_eq!(r.read_mc().unwrap(), 127);
        let mut r = reader(&[0x41]);
        assert_eq!(r.read_mc().unwrap(), -1);
        let mut r = reader(&[0x80, 0x01]);
        assert_eq!(r.read_mc().unwrap(), 128);
        let mut r = reader(&[0x80, 0x80, 0x80, 0x80, 0x80]);
        assert!(r.read_mc().is_err());
    }

    #[test]
    fn umc_values() {
        let mut r = reader(&[0x7f]);
        assert_eq!(r.read_umc().unwrap(), 127);
        let mut r = reader(&[0x80, 0x01]);
        assert_eq!(r.read_umc().unwrap(), 128);
        let mut r = reader(&[0xff, 0x7f]);
        assert_eq!(r.read_umc().unwrap(), 0x3fff);
    }

    #[test]
    fn ms_values() {
        let mut r = reader(&[0x34, 0x12]);
        assert_eq!(r.read_ms().unwrap(), 0x1234);
        let mut r = reader(&[0x00, 0x80, 0x01, 0x00]);
        assert_eq!(r.read_ms().unwrap(), 1 << 15);
    }

    #[test]
    fn handle_code_and_bytes() {
        let mut r = reader(&[0x52, 0x12, 0x34]);
        let h = r.read_h(0).unwrap();
        assert_eq!(h.code, 5);
        assert_eq!(h.size, 2);
        assert_eq!(h.value, 0x1234);
        let mut r = reader(&[0x00]);
        assert_eq!(r.read_opt_h(0).unwrap(), None);
        let mut r = reader(&[0x09, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert!(r.read_h(0).is_err());
        let mut r = reader(&[0xf0]);
        assert!(r.read_h(0).is_err());
    }

    #[test]
    fn strings_tv_and_tu() {
        let mut w = BitWriter::new();
        w.bb(1).rc(3).bytes(b"abc");
        let bytes = w.finish();
        assert_eq!(reader(&bytes).read_tv().unwrap(), "abc");

        let mut w = BitWriter::new();
        w.bb(1).rc(2).bytes(&[b'h', 0x00, b'i', 0x00]);
        let bytes = w.finish();
        let mut r = BitReader::new(&bytes, DwgVersion::R2007, 4);
        assert_eq!(r.read_tu().unwrap(), "hi");
        let mut r = BitReader::new(&bytes, DwgVersion::R2007, 4);
        assert_eq!(r.read_t().unwrap(), "hi");
    }

    #[test]
    fn cmc_pre_r2004_and_truecolor() {
        let mut w = BitWriter::new();
        w.bb(1).rc(7);
        let bytes = w.finish();
        let mut r = reader(&bytes);
        let c = r.read_cmc().unwrap();
        assert_eq!(c.index, 7);
        assert_eq!(c.rgb, 0);

        let mut w = BitWriter::new();
        w.bb(1).rc(7);
        w.bb(0).bytes(&0xc2ff_0000u32.to_le_bytes());
        w.rc(0);
        let bytes = w.finish();
        let mut r = BitReader::new(&bytes, DwgVersion::R2004, 4);
        let c = r.read_cmc().unwrap();
        assert_eq!(c.index, 7);
        assert_eq!(c.method, 0xc2);
        assert_eq!(c.rgb(), 0xff0000);
        assert_eq!(c.flag, 0);
    }

    #[test]
    fn be_default_extrusion() {
        let mut r = reader(&[0b1000_0000]);
        assert_eq!(r.read_be().unwrap(), (0.0, 0.0, 1.0));
    }

    #[test]
    fn pos_tracks_every_bit() {
        let mut r = reader(&[0, 0, 0, 0]);
        assert_eq!(r.pos(), 0);
        r.read_b().unwrap();
        assert_eq!(r.pos(), 1);
        r.align_byte();
        assert_eq!(r.pos(), 8);
        r.read_rs().unwrap();
        assert_eq!(r.pos(), 24);
        assert_eq!(r.bits_left(), 8);
    }
}
