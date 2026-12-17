// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (C) 2026 Cognivyn Infrasys LLP and contributors
//
// Implemented from the ODA Open Design Specification for .dwg files (v5.x)
// and the Autodesk DXF Reference. See docs/provenance.md.

//! LZ77 decompression for DWG sections.
//!
//! Two distinct variants, implemented from the ODA Open Design Specification:
//!
//! - [`decompress_r18`] — R2004/R2006 sections ("R18" container), ODA spec
//!   §4.7 Compression.
//! - [`decompress_r21`] — R2007+ sections ("R21" container), ODA spec
//!   §5.10 Decompression.
//!
//! They are kept as two separate implementations because the opcode layouts
//! differ; each follows its own section of the specification.

#![forbid(unsafe_code)]

/// Errors returned by the LZ77 decompressors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lz77Error {
    /// Input ended before the stream was complete.
    UnexpectedEof,
    /// A length/offset would leave the declared output size.
    ValueOutOfBounds,
    /// An opcode byte is not valid in this stream.
    InvalidOpcode(u8),
    /// Output size is unreasonable (would exhaust memory).
    OutputTooLarge(usize),
}

impl std::fmt::Display for Lz77Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Lz77Error::UnexpectedEof => write!(f, "unexpected end of compressed stream"),
            Lz77Error::ValueOutOfBounds => write!(f, "decompression length/offset out of bounds"),
            Lz77Error::InvalidOpcode(op) => write!(f, "invalid LZ77 opcode 0x{op:02x}"),
            Lz77Error::OutputTooLarge(n) => write!(f, "declared output size too large: {n}"),
        }
    }
}

impl std::error::Error for Lz77Error {}

/// Refuse absurd declared sizes (1 GiB) before allocating.
const MAX_OUTPUT: usize = 1 << 30;

fn next_byte(src: &[u8], pos: &mut usize) -> Result<u8, Lz77Error> {
    let byte = *src.get(*pos).ok_or(Lz77Error::UnexpectedEof)?;
    *pos += 1;
    Ok(byte)
}

fn copy_literals(
    src: &[u8],
    pos: &mut usize,
    dst: &mut [u8],
    dst_pos: &mut usize,
    len: usize,
) -> Result<(), Lz77Error> {
    if len > dst.len() - *dst_pos {
        return Err(Lz77Error::ValueOutOfBounds);
    }
    if len > src.len() - *pos {
        return Err(Lz77Error::UnexpectedEof);
    }
    dst[*dst_pos..*dst_pos + len].copy_from_slice(&src[*pos..*pos + len]);
    *pos += len;
    *dst_pos += len;
    Ok(())
}

// ---------------------------------------------------------------------------
// R18 (R2004/R2006) — ODA spec §4.7 Compression
// ---------------------------------------------------------------------------

/// Literal run length (ODA spec §4.7).
fn r18_literal_length(src: &[u8], pos: &mut usize, opcode: u8) -> Result<usize, Lz77Error> {
    let mut low = (opcode & 0x0f) as usize;
    if low == 0 {
        let last: u8;
        loop {
            if *pos >= src.len() {
                last = 0;
                break;
            }
            let byte = src[*pos];
            *pos += 1;
            if byte == 0 {
                low += 0xff;
            } else {
                last = byte;
                break;
            }
        }
        low += 0x0f + last as usize;
    }
    Ok(low + 3)
}

/// Compressed byte count (ODA spec §4.7 "Long Compression Offset").
fn r18_compressed_count(
    src: &[u8],
    pos: &mut usize,
    opcode: u8,
    mask: u8,
) -> Result<usize, Lz77Error> {
    let mut count = (opcode & mask) as usize;
    if count == 0 {
        let last: u8;
        loop {
            if *pos >= src.len() {
                last = 0;
                break;
            }
            let byte = src[*pos];
            *pos += 1;
            if byte == 0 {
                count += 0xff;
            } else {
                last = byte;
                break;
            }
        }
        count += last as usize + mask as usize;
    }
    Ok(count + 2)
}

/// Two-byte offset (ODA spec §4.7). Returns the first byte, which becomes the
/// next opcode.
fn r18_two_byte_offset(
    src: &[u8],
    pos: &mut usize,
    add: i32,
    offset: &mut i32,
) -> Result<u8, Lz77Error> {
    let first = next_byte(src, pos)?;
    let second = next_byte(src, pos)?;
    *offset |= (first >> 2) as i32;
    *offset |= (second as i32) << 6;
    *offset += add;
    Ok(first)
}

/// Decompress an R2004/R2006 section (ODA spec §4.7 Compression).
///
/// Returns a buffer of exactly `expected_len` bytes (the section's declared
/// uncompressed size), zero-padded past the last byte written.
///
/// Back-reference copies are byte-by-byte so overlapping runs
/// (`offset < length`) read newly written bytes — LZ77 run-length extension
/// (ODA spec §4.7 notes that length may be greater than the offset).
pub fn decompress_r18(src: &[u8], expected_len: usize) -> Result<Vec<u8>, Lz77Error> {
    if expected_len > MAX_OUTPUT {
        return Err(Lz77Error::OutputTooLarge(expected_len));
    }
    let mut dst = vec![0u8; expected_len];
    decompress_r18_into(src, &mut dst, 0)?;
    Ok(dst)
}

/// Like [`decompress_r18`], but writes into an existing section buffer starting
/// at `start` (later pages of a section can reference earlier bytes of the
/// same buffer). Returns the final write position.
pub fn decompress_r18_into(src: &[u8], dst: &mut [u8], start: usize) -> Result<usize, Lz77Error> {
    let expected_len = dst.len();
    if start > expected_len {
        return Err(Lz77Error::ValueOutOfBounds);
    }
    let mut dst_pos = start;
    let mut pos = 0usize;

    let mut opcode = next_byte(src, &mut pos)?;
    if (opcode & 0xf0) == 0 {
        let literal = r18_literal_length(src, &mut pos, opcode)?;
        if literal > expected_len - dst_pos {
            return Err(Lz77Error::ValueOutOfBounds);
        }
        copy_literals(src, &mut pos, dst, &mut dst_pos, literal)?;
        opcode = next_byte(src, &mut pos)?;
    }

    while pos < src.len() && dst_pos < expected_len && opcode != 0x11 {
        let compressed: i64;
        let mut offset: i32 = 0;
        if !(0x10..0x40).contains(&opcode) {
            // ODA spec §4.7: compressedBytes = (opcode >> 4) - 1.
            compressed = (opcode >> 4) as i64 - 1;
            let second = next_byte(src, &mut pos)?;
            offset = ((((opcode >> 2) & 3) as i32) | ((second as i32) << 2)) + 1;
        } else if opcode < 0x20 {
            compressed = r18_compressed_count(src, &mut pos, opcode, 7)? as i64;
            offset = ((opcode & 8) as i32) << 11;
            opcode = r18_two_byte_offset(src, &mut pos, 0x4000, &mut offset)?;
        } else {
            compressed = r18_compressed_count(src, &mut pos, opcode, 0x1f)? as i64;
            opcode = r18_two_byte_offset(src, &mut pos, 1, &mut offset)?;
        }
        if compressed < 0 {
            return Err(Lz77Error::ValueOutOfBounds);
        }
        let end = dst_pos as i64 + compressed;
        if end > expected_len as i64
            || (dst_pos as i64) < offset as i64
            || dst_pos - offset as usize >= expected_len
            || offset as usize > expected_len
        {
            return Err(Lz77Error::ValueOutOfBounds);
        }
        let end = end as usize;
        let back = offset as usize;
        // LZ77 run-length extension: read newly written bytes.
        for p in dst_pos..end {
            dst[p] = dst[p - back];
        }
        dst_pos = end;

        // Literal data following the back-reference.
        let mut literal = (opcode & 3) as usize;
        if literal == 0 {
            opcode = next_byte(src, &mut pos)?;
            if (opcode & 0xf0) == 0 {
                literal = r18_literal_length(src, &mut pos, opcode)?;
            }
        }
        if literal != 0 && dst_pos + literal <= expected_len {
            copy_literals(src, &mut pos, dst, &mut dst_pos, literal)?;
            opcode = next_byte(src, &mut pos)?;
        } else if literal != 0 {
            break;
        }
    }
    Ok(dst_pos)
}

// ---------------------------------------------------------------------------
// R21 (R2007+) — ODA spec §5.10 Decompression
// ---------------------------------------------------------------------------

/// Literal length (ODA spec §5.10.1, v5.1 p50).
fn r21_literal_length(src: &[u8], pos: &mut usize, opcode: u8) -> Result<usize, Lz77Error> {
    let mut length = opcode as usize + 8;
    if length == 0x17 {
        let n = next_byte(src, pos)? as usize;
        length += n;
        if n == 0xff {
            loop {
                if src.len() - *pos < 2 {
                    return Err(Lz77Error::UnexpectedEof);
                }
                let lo = next_byte(src, pos)? as usize;
                let hi = next_byte(src, pos)? as usize;
                let word = lo | (hi << 8);
                length += word;
                // The literal data follows in src; this also stops a 32-bit wrap.
                if length > src.len() - *pos {
                    return Err(Lz77Error::ValueOutOfBounds);
                }
                if word != 0xffff {
                    break;
                }
            }
        }
    }
    Ok(length)
}

/// Copy instruction (ODA spec §5.10, v5.1 p53). Updates `opcode`, `offset`
/// and `length`.
fn r21_instructions(
    src: &[u8],
    pos: &mut usize,
    opcode: &mut u8,
    offset: &mut u32,
    length: &mut u32,
) -> Result<(), Lz77Error> {
    macro_rules! need {
        ($n:expr) => {
            if src.len() - *pos < $n {
                return Err(Lz77Error::UnexpectedEof);
            }
        };
    }
    match *opcode >> 4 {
        0 => {
            *length = (*opcode & 0xf) as u32 + 0x13;
            need!(2);
            *offset = next_byte(src, pos)? as u32;
            *opcode = next_byte(src, pos)?;
            *length += ((*opcode >> 3) & 0x10) as u32;
            *offset += (((*opcode & 0x78) as u32) << 5) + 1;
        }
        1 => {
            *length = (*opcode & 0xf) as u32 + 3;
            need!(2);
            *offset = next_byte(src, pos)? as u32;
            *opcode = next_byte(src, pos)?;
            *offset += (((*opcode & 0xf8) as u32) << 5) + 1;
        }
        2 => {
            need!(2);
            *offset = next_byte(src, pos)? as u32;
            *offset |= ((next_byte(src, pos)? as u32) << 8) & 0xff00;
            *length = (*opcode & 7) as u32;
            if (*opcode & 8) == 0 {
                need!(1);
                *opcode = next_byte(src, pos)?;
                *length += (*opcode & 0xf8) as u32;
            } else {
                *offset += 1;
                need!(1);
                *length += (next_byte(src, pos)? as u32) << 3;
                need!(1);
                *opcode = next_byte(src, pos)?;
                *length += (((*opcode & 0xf8) as u32) << 8) + 0x100;
            }
        }
        _ => {
            *length = (*opcode >> 4) as u32;
            *offset = (*opcode & 15) as u32;
            need!(1);
            *opcode = next_byte(src, pos)?;
            *offset = ((((*opcode & 0xf8) as u32) << 1) + *offset) + 1;
        }
    }
    Ok(())
}

/// Byte-shuffling chunk copier (ODA spec §5.10.1, v5.0 page 30).
struct ChunkCopier<'a> {
    src: &'a [u8],
    out: &'a mut Vec<u8>,
}

impl ChunkCopier<'_> {
    fn one(&mut self, at: usize) {
        self.out.push(self.src[at]);
    }
    fn two(&mut self, at: usize) {
        self.out.push(self.src[at + 1]);
        self.out.push(self.src[at]);
    }
    fn three(&mut self, at: usize) {
        self.out.push(self.src[at + 2]);
        self.out.push(self.src[at + 1]);
        self.out.push(self.src[at]);
    }
    fn four(&mut self, at: usize) {
        self.out.extend_from_slice(&self.src[at..at + 4]);
    }
    fn eight(&mut self, at: usize) {
        self.out.extend_from_slice(&self.src[at..at + 8]);
    }
    fn sixteen(&mut self, at: usize) {
        self.out.extend_from_slice(&self.src[at + 8..at + 16]);
        self.out.extend_from_slice(&self.src[at..at + 8]);
    }
}

/// Copy a literal run with the ODA spec §5.10.1 shuffling for lengths < 32.
fn copy_literal_run(dst: &mut [u8], dst_pos: &mut usize, src: &[u8], length: usize) {
    let mut out: Vec<u8> = Vec::with_capacity(length);
    let mut cur = src;
    let mut remaining = length;
    while remaining >= 32 {
        let mut copier = ChunkCopier {
            src: cur,
            out: &mut out,
        };
        copier.sixteen(16);
        copier.sixteen(0);
        cur = &cur[32..];
        remaining -= 32;
    }
    copy_short_run(&mut out, cur, remaining);
    debug_assert_eq!(out.len(), length);
    dst[*dst_pos..*dst_pos + length].copy_from_slice(&out);
    *dst_pos += length;
}

/// The per-length copy table of ODA spec §5.10.1 (lengths 0..=31).
fn copy_short_run(out: &mut Vec<u8>, src: &[u8], length: usize) {
    let mut c = ChunkCopier { src, out };
    match length {
        0 => {}
        1 => c.one(0),
        2 => c.two(0),
        3 => c.three(0),
        4 => c.four(0),
        5 => {
            c.one(4);
            c.four(0);
        }
        6 => {
            c.one(5);
            c.four(1);
            c.one(0);
        }
        7 => {
            c.two(5);
            c.four(1);
            c.one(0);
        }
        8 => c.eight(0),
        9 => {
            c.one(8);
            c.eight(0);
        }
        10 => {
            c.one(9);
            c.eight(1);
            c.one(0);
        }
        11 => {
            c.two(9);
            c.eight(1);
            c.one(0);
        }
        12 => {
            c.four(8);
            c.eight(0);
        }
        13 => {
            c.one(12);
            c.four(8);
            c.eight(0);
        }
        14 => {
            c.one(13);
            c.four(9);
            c.eight(1);
            c.one(0);
        }
        15 => {
            c.two(13);
            c.four(9);
            c.eight(1);
            c.one(0);
        }
        16 => c.sixteen(0),
        17 => {
            c.eight(9);
            c.one(8);
            c.eight(0);
        }
        18 => {
            c.one(17);
            c.sixteen(1);
            c.one(0);
        }
        19 => {
            c.three(16);
            c.sixteen(0);
        }
        20 => {
            c.four(16);
            c.sixteen(0);
        }
        21 => {
            c.one(20);
            c.four(16);
            c.sixteen(0);
        }
        22 => {
            c.two(20);
            c.four(16);
            c.sixteen(0);
        }
        23 => {
            c.three(20);
            c.four(16);
            c.sixteen(0);
        }
        24 => {
            c.eight(16);
            c.sixteen(0);
        }
        25 => {
            c.eight(17);
            c.one(16);
            c.sixteen(0);
        }
        26 => {
            c.one(25);
            c.eight(17);
            c.one(16);
            c.sixteen(0);
        }
        27 => {
            c.two(25);
            c.eight(17);
            c.one(16);
            c.sixteen(0);
        }
        28 => {
            c.four(24);
            c.eight(16);
            c.sixteen(0);
        }
        29 => {
            c.one(28);
            c.four(24);
            c.eight(16);
            c.sixteen(0);
        }
        30 => {
            c.two(28);
            c.four(24);
            c.eight(16);
            c.sixteen(0);
        }
        31 => {
            c.one(30);
            c.four(26);
            c.eight(18);
            c.sixteen(2);
            c.two(0);
        }
        _ => unreachable!("copy_short_run length < 32"),
    }
}

/// Decompress an R2007+ section (ODA spec §5.10 Decompression).
///
/// Returns a buffer of exactly `expected_len` bytes, zero-padded past the last
/// byte written.
pub fn decompress_r21(src: &[u8], expected_len: usize) -> Result<Vec<u8>, Lz77Error> {
    if expected_len > MAX_OUTPUT {
        return Err(Lz77Error::OutputTooLarge(expected_len));
    }
    if expected_len == 0 || src.len() < 2 {
        return Err(Lz77Error::UnexpectedEof);
    }
    let mut dst = vec![0u8; expected_len];
    let mut dst_pos = 0usize;
    let mut pos = 0usize;
    let mut length = 0usize;
    let mut offset = 0u32;

    let mut opcode = next_byte(src, &mut pos)?;
    if (opcode & 0xf0) == 0x20 {
        if src.len() - pos < 3 {
            return Err(Lz77Error::UnexpectedEof);
        }
        pos += 2;
        length = (next_byte(src, &mut pos)? & 0x07) as usize;
        if length == 0 {
            return Err(Lz77Error::ValueOutOfBounds);
        }
    }

    while pos < src.len() {
        if length == 0 {
            length = r21_literal_length(src, &mut pos, opcode)?;
        }
        if length > expected_len - dst_pos || length > src.len() - pos {
            return Err(Lz77Error::ValueOutOfBounds);
        }
        copy_literal_run(&mut dst, &mut dst_pos, &src[pos..], length);
        pos += length;
        if pos >= src.len() {
            return Ok(dst);
        }
        opcode = next_byte(src, &mut pos)?;
        let mut off = offset;
        let mut len = 0u32;
        r21_instructions(src, &mut pos, &mut opcode, &mut off, &mut len)?;
        offset = off;
        length = len as usize;

        loop {
            if length > expected_len - dst_pos {
                return Err(Lz77Error::ValueOutOfBounds);
            }
            if offset as usize > dst_pos {
                return Err(Lz77Error::ValueOutOfBounds);
            }
            let back = offset as usize;
            // Byte-by-byte copy: overlapping runs read newly written bytes.
            for _ in 0..length {
                dst[dst_pos] = dst[dst_pos - back];
                dst_pos += 1;
            }
            length = (opcode & 7) as usize;
            if length != 0 || pos >= src.len() {
                break;
            }
            opcode = next_byte(src, &mut pos)?;
            if (opcode >> 4) == 0 {
                break;
            }
            if (opcode >> 4) == 0x0f {
                opcode &= 0xf;
            }
            let mut off = offset;
            let mut len = 0u32;
            r21_instructions(src, &mut pos, &mut opcode, &mut off, &mut len)?;
            offset = off;
            length = len as usize;
        }
    }
    Ok(dst)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn r18_literal_and_rle_overlap() {
        // opcode 0x01: 4 literals "ABCD"; 0x70 0x00: compressed=6, offset=1;
        // 0x11 terminator.
        let stream = [0x01, b'A', b'B', b'C', b'D', 0x70, 0x00, 0x11];
        let out = decompress_r18(&stream, 10).unwrap();
        assert_eq!(&out, b"ABCDDDDDDD");
    }

    #[test]
    fn r18_extended_literal_length() {
        // opcode 0x00 reads one byte (0x02): length = 0x0f + 2 + 3 = 20.
        let mut stream = vec![0x00, 0x02];
        stream.extend_from_slice(&[b'x'; 20]);
        stream.push(0x11);
        let out = decompress_r18(&stream, 20).unwrap();
        assert_eq!(&out, &vec![b'x'; 20][..]);
    }

    #[test]
    fn r18_rejects_bad_offset() {
        let stream = [0x01, b'A', b'B', b'C', b'D', 0x70, 0x10, 0x11];
        assert_eq!(
            decompress_r18(&stream, 10),
            Err(Lz77Error::ValueOutOfBounds)
        );
    }

    #[test]
    fn r21_literal_and_rle_overlap() {
        // opcode 0x00: 8 literals; 0x40 0x00: length 4, offset 1.
        let stream = [
            0x00, b'A', b'B', b'C', b'D', b'E', b'F', b'G', b'H', 0x40, 0x00,
        ];
        let out = decompress_r21(&stream, 12).unwrap();
        assert_eq!(&out, b"ABCDEFGHHHHH");
    }

    #[test]
    fn r21_shuffled_literal_length_16() {
        // opcode 0x08: length 16; the 16-byte copy swaps the two 8-byte halves.
        let mut stream = vec![0x08];
        stream.extend(0..16u8);
        let out = decompress_r21(&stream, 16).unwrap();
        let expected: Vec<u8> = (8..16u8).chain(0..8u8).collect();
        assert_eq!(out, expected);
    }

    #[test]
    fn r21_long_overlapping_run() {
        let mut stream = vec![0x00];
        stream.extend_from_slice(&[b'A'; 8]);
        // Case 2 with bit 8 clear: offset = LE 16-bit from the two bytes
        // (0x0001 = 1), length = lenbits + (next & 0xf8).
        // opcode 0x27 -> lenbits 7; next 0x58 -> 88 -> length 95.
        stream.extend([0x27, 0x01, 0x00, 0x58]);
        let out = decompress_r21(&stream, 103).unwrap();
        assert!(out.iter().all(|&b| b == b'A'));
    }
}
