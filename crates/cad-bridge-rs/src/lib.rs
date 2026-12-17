// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (C) 2026 Cognivyn Infrasys LLP and contributors
//
// Implemented from the ODA Open Design Specification for .dwg files (v5.x)
// and the Autodesk DXF Reference. See docs/provenance.md.

//! Reed–Solomon error correction for DWG pages.
//!
//! Implements ODA Open Design Specification §5.13 (Reed-Solomon encoding):
//!
//! | Config | n | k | parity | primitive polynomial |
//! |---|---|---|---|---|
//! | [`RsConfig::System`] | 255 | 239 | 16 | `0x169` |
//! | [`RsConfig::Data`] | 255 | 251 | 4 | `0x11d` |
//!
//! Blocks are code words over GF(2⁸): the data bytes come first, followed by
//! the parity bytes. The parity is the remainder of `X^parity * data(X)`
//! divided by the generator `g(X) = ∏(X - α^(1+i))`, with byte `i` being the
//! coefficient of `X^i`.
//!
//! The decoder computes syndromes, runs Berlekamp–Massey to find the error
//! locator, locates errors with a Chien search and evaluates magnitudes with
//! Forney's formula. The encoder uses synthetic division.

#![forbid(unsafe_code)]

/// Code word length (n = 255).
pub const RS_N: usize = 255;
/// First root of the generator is `alpha^1`.
const FIRST_ROOT: usize = 1;
/// Maximum parity length.
const MAX_PARITY: usize = 16;

/// Reed–Solomon configuration, selecting the field polynomial and parity size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RsConfig {
    /// System pages and R2007+ file headers: (255,239), 16 parity bytes,
    /// primitive polynomial `0x169` (ODA spec §5.13).
    System,
    /// Data pages: (255,251), 4 parity bytes, primitive polynomial `0x11d`
    /// (ODA spec §5.13).
    Data,
}

impl RsConfig {
    /// Number of parity bytes (`n - k`).
    pub const fn parity(self) -> usize {
        match self {
            RsConfig::System => 16,
            RsConfig::Data => 4,
        }
    }

    /// Number of data bytes per code word (`k`).
    pub const fn data_len(self) -> usize {
        RS_N - self.parity()
    }

    /// Primitive polynomial of the field.
    pub const fn poly(self) -> u32 {
        match self {
            RsConfig::System => 0x169,
            RsConfig::Data => 0x11d,
        }
    }
}

/// Errors returned by the Reed–Solomon codec.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RsError {
    /// Input longer than one 255-byte code word.
    InputTooLong(usize),
    /// More errors than the code can correct (`parity/2 + 1` or more).
    Uncorrectable,
    /// The received word has non-zero syndromes and `fix` was not requested.
    ErrorsPresent,
}

impl std::fmt::Display for RsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RsError::InputTooLong(n) => {
                write!(f, "reed-solomon block longer than {RS_N} bytes: {n}")
            }
            RsError::Uncorrectable => write!(f, "reed-solomon block is uncorrectable"),
            RsError::ErrorsPresent => write!(f, "reed-solomon block has errors"),
        }
    }
}

impl std::error::Error for RsError {}

/// GF(2⁸) arithmetic and generator for one RS configuration.
struct Field {
    parity: usize,
    exp: [u8; 2 * RS_N],
    log: [u8; RS_N + 1],
    /// Generator polynomial, lowest degree first.
    generator: [u8; MAX_PARITY + 1],
}

impl Field {
    fn build(config: RsConfig) -> Self {
        let parity = config.parity();
        let mut f = Field {
            parity,
            exp: [0; 2 * RS_N],
            log: [0; RS_N + 1],
            generator: [0; MAX_PARITY + 1],
        };
        let poly = config.poly();
        let mut x: u32 = 1;
        for i in 0..RS_N {
            f.exp[i] = x as u8;
            f.log[x as usize] = i as u8;
            x <<= 1;
            if x & 0x100 != 0 {
                x ^= poly;
            }
        }
        for i in RS_N..2 * RS_N {
            f.exp[i] = f.exp[i - RS_N];
        }
        // g(X) = product over i of (X - alpha^(FIRST_ROOT + i)).
        f.generator[0] = 1;
        for i in 0..parity {
            let root = f.exp[(FIRST_ROOT + i) % RS_N];
            for j in (1..=i + 1).rev() {
                let term = f.mul(f.generator[j], root);
                f.generator[j] = f.generator[j - 1] ^ term;
            }
            f.generator[0] = f.mul(f.generator[0], root);
        }
        f
    }

    #[inline]
    fn mul(&self, a: u8, b: u8) -> u8 {
        if a == 0 || b == 0 {
            0
        } else {
            self.exp[self.log[a as usize] as usize + self.log[b as usize] as usize]
        }
    }

    #[inline]
    fn inv(&self, a: u8) -> u8 {
        self.exp[RS_N - self.log[a as usize] as usize]
    }

    /// Horner evaluation of a low-degree-first polynomial at `x`.
    fn eval(&self, coeffs: &[u8], x: u8) -> u8 {
        let mut acc = 0u8;
        for &c in coeffs.iter().rev() {
            acc = self.mul(acc, x) ^ c;
        }
        acc
    }

    /// Synthetic division: returns low-degree-first parity bytes.
    fn parity_for(&self, data: &[u8]) -> Vec<u8> {
        let np = self.parity;
        let mut rem = vec![0u8; np];
        let count = data.len().min(RS_N - np);
        for i in (0..count).rev() {
            let lead = rem[np - 1] ^ data[i];
            for j in (1..np).rev() {
                rem[j] = rem[j - 1] ^ self.mul(lead, self.generator[j]);
            }
            rem[0] = self.mul(lead, self.generator[0]);
        }
        rem
    }

    /// Decode one 255-byte code word in place. Returns the number of corrected
    /// byte errors.
    fn correct(&self, block: &mut [u8; RS_N]) -> Result<usize, RsError> {
        let np = self.parity;
        let max_errors = np / 2;

        // Syndromes: S_j = r(alpha^(FIRST_ROOT + j)).
        let mut syndromes = [0u8; MAX_PARITY];
        let mut clean = true;
        for (j, s) in syndromes.iter_mut().enumerate() {
            let root = self.exp[(FIRST_ROOT + j) % RS_N];
            let value = self.eval(block, root);
            *s = value;
            if value != 0 {
                clean = false;
            }
        }
        if clean {
            return Ok(0);
        }

        // Berlekamp–Massey: find the error-locator polynomial lambda(X).
        let mut lambda = [0u8; MAX_PARITY + 1];
        let mut previous = [0u8; MAX_PARITY + 1];
        lambda[0] = 1;
        previous[0] = 1;
        let mut last_discrepancy = 1u8;
        let mut errors = 0usize;
        let mut distance = 1usize;
        for r in 0..np {
            let mut discrepancy = syndromes[r];
            for i in 1..=errors {
                discrepancy ^= self.mul(lambda[i], syndromes[r - i]);
            }
            if discrepancy == 0 {
                distance += 1;
                continue;
            }
            let scale = self.mul(discrepancy, self.inv(last_discrepancy));
            let saved = lambda;
            for i in 0..=np {
                if i + distance <= np {
                    lambda[i + distance] ^= self.mul(scale, previous[i]);
                }
            }
            if 2 * errors <= r {
                previous = saved;
                last_discrepancy = discrepancy;
                errors = r + 1 - errors;
                distance = 1;
            } else {
                distance += 1;
            }
        }
        if errors > max_errors {
            return Err(RsError::Uncorrectable);
        }
        let degree = lambda.iter().rposition(|&c| c != 0).unwrap_or(0);
        if degree != errors {
            return Err(RsError::Uncorrectable);
        }

        // Chien search: positions p where lambda(alpha^-p) = 0.
        let mut positions = [0usize; MAX_PARITY];
        let mut located = 0usize;
        for p in 0..RS_N {
            let x = self.exp[(RS_N - p) % RS_N];
            if self.eval(&lambda[..=errors], x) == 0 {
                if located >= max_errors {
                    return Err(RsError::Uncorrectable);
                }
                positions[located] = p;
                located += 1;
            }
        }
        if located != errors {
            return Err(RsError::Uncorrectable);
        }

        // Error evaluator omega(X) = S(X) * lambda(X) mod X^parity.
        let mut omega = [0u8; MAX_PARITY];
        for i in 0..np {
            let mut acc = 0u8;
            for j in 0..=i.min(errors) {
                acc ^= self.mul(lambda[j], syndromes[i - j]);
            }
            omega[i] = acc;
        }

        // Forney's formula.
        let mut magnitudes = [0u8; MAX_PARITY];
        for i in 0..located {
            let p = positions[i];
            let x_inv = self.exp[(RS_N - p) % RS_N];
            let x_inv_sq = self.mul(x_inv, x_inv);
            let numerator_base = self.eval(&omega, x_inv);
            let mut denominator = 0u8;
            let mut power = 1u8;
            for j in (1..=errors).step_by(2) {
                denominator ^= self.mul(lambda[j], power);
                power = self.mul(power, x_inv_sq);
            }
            if denominator == 0 {
                return Err(RsError::Uncorrectable);
            }
            let numerator = self.mul(
                numerator_base,
                self.exp[((RS_N + 1 - FIRST_ROOT) * p) % RS_N],
            );
            magnitudes[i] = self.mul(numerator, self.inv(denominator));
        }
        for i in 0..located {
            block[positions[i]] ^= magnitudes[i];
        }

        // Verify: the corrected word must satisfy every syndrome.
        for j in 0..np {
            let root = self.exp[(FIRST_ROOT + j) % RS_N];
            if self.eval(block, root) != 0 {
                for i in 0..located {
                    block[positions[i]] ^= magnitudes[i];
                }
                return Err(RsError::Uncorrectable);
            }
        }
        Ok(located)
    }
}

fn field(config: RsConfig) -> &'static Field {
    static SYSTEM: std::sync::OnceLock<Field> = std::sync::OnceLock::new();
    static DATA: std::sync::OnceLock<Field> = std::sync::OnceLock::new();
    match config {
        RsConfig::System => SYSTEM.get_or_init(|| Field::build(RsConfig::System)),
        RsConfig::Data => DATA.get_or_init(|| Field::build(RsConfig::Data)),
    }
}

/// Decode one Reed–Solomon block, returning only the data bytes (parity
/// dropped). `encoded` may be shorter than 255 bytes; missing bytes are
/// treated as zero.
pub fn rs_decode(encoded: &[u8], config: RsConfig) -> Result<Vec<u8>, RsError> {
    if encoded.len() > RS_N {
        return Err(RsError::InputTooLong(encoded.len()));
    }
    let mut block = [0u8; RS_N];
    block[..encoded.len()].copy_from_slice(encoded);
    field(config).correct(&mut block)?;
    Ok(block[..config.data_len()].to_vec())
}

/// Encode one block. `data` must be at most `k` bytes (`239` for `System`,
/// `251` for `Data`); shorter input is zero-padded to `k`. Returns the full
/// 255-byte code word (`data || parity`).
pub fn rs_encode(data: &[u8], config: RsConfig) -> Vec<u8> {
    let k = config.data_len();
    let count = data.len().min(k);
    let parity = field(config).parity_for(&data[..count]);
    let mut out = vec![0u8; RS_N];
    out[..count].copy_from_slice(&data[..count]);
    out[k..].copy_from_slice(&parity);
    out
}

/// De-interleave and decode `block_count` interleaved blocks (ODA spec
/// §5.13.2 Interleaved).
///
/// Block `i` occupies positions `i + j * block_count` of `src`. When full
/// 255-byte code words are present (`block_count * 255 <= src.len()`), each
/// block is corrected and its `k` data bytes are emitted; otherwise the blocks
/// are only de-interleaved (no parity present).
pub fn decode_interleaved(
    src: &[u8],
    block_count: usize,
    config: RsConfig,
) -> Result<Vec<u8>, RsError> {
    let data_size = config.data_len();
    if block_count * data_size > src.len() {
        return Err(RsError::InputTooLong(block_count * data_size));
    }
    let has_parity = block_count * RS_N <= src.len();
    let mut out = Vec::with_capacity(block_count * data_size);
    let f = field(config);
    for i in 0..block_count {
        if has_parity {
            let mut block = [0u8; RS_N];
            for (j, b) in block.iter_mut().enumerate() {
                *b = src[i + j * block_count];
            }
            f.correct(&mut block)?;
            out.extend_from_slice(&block[..data_size]);
        } else {
            for j in 0..data_size {
                out.push(src[i + j * block_count]);
            }
        }
    }
    Ok(out)
}

/// Total number of RS-coded bytes on disk for a page of `size_comp`
/// compressed bytes with data block size `config.data_len()`.
pub fn coded_page_size(size_comp: usize, config: RsConfig) -> usize {
    let pesize = (size_comp + 7) & !7;
    let k = config.data_len();
    let block_count = pesize.div_ceil(k);
    (block_count * RS_N + 31) & !31
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inject(data: &[u8], positions: &[usize], config: RsConfig) -> Vec<u8> {
        let mut cw = rs_encode(data, config);
        for (n, &p) in positions.iter().enumerate() {
            cw[p] ^= (0x5a + n as u8) | 1;
        }
        cw
    }

    #[test]
    fn config_constants_match_spec() {
        assert_eq!(RsConfig::System.parity(), 16);
        assert_eq!(RsConfig::System.data_len(), 239);
        assert_eq!(RsConfig::System.poly(), 0x169);
        assert_eq!(RsConfig::Data.parity(), 4);
        assert_eq!(RsConfig::Data.data_len(), 251);
        assert_eq!(RsConfig::Data.poly(), 0x11d);
    }

    #[test]
    fn roundtrip_system_and_data() {
        for config in [RsConfig::System, RsConfig::Data] {
            let k = config.data_len();
            let data: Vec<u8> = (0..k).map(|i| (i * 37 % 251) as u8).collect();
            let cw = rs_encode(&data, config);
            assert_eq!(cw.len(), RS_N);
            let dec = rs_decode(&cw, config).unwrap();
            assert_eq!(dec, data);
        }
    }

    #[test]
    fn corrects_up_to_parity_over_2_errors() {
        for config in [RsConfig::System, RsConfig::Data] {
            let t = config.parity() / 2;
            let data: Vec<u8> = (0..config.data_len())
                .map(|i| ((i * 13 + 7) % 256) as u8)
                .collect();
            let positions: Vec<usize> = (0..t).map(|i| i * 17 + 3).collect();
            let cw = inject(&data, &positions, config);
            assert_eq!(rs_decode(&cw, config).unwrap(), data, "config {config:?}");
            let positions: Vec<usize> = (0..=t).map(|i| i * 17 + 3).collect();
            let cw = inject(&data, &positions, config);
            match rs_decode(&cw, config) {
                Err(RsError::Uncorrectable) => {}
                other => panic!("expected Uncorrectable, got {other:?}"),
            }
        }
    }

    #[test]
    fn data_block_tolerates_two_errors() {
        let data: Vec<u8> = (0..251).map(|i| (i as u8).wrapping_mul(3)).collect();
        let cw = inject(&data, &[0, 250], RsConfig::Data);
        assert_eq!(rs_decode(&cw, RsConfig::Data).unwrap(), data);
    }

    #[test]
    fn decode_interleaved_matches_spec_layout() {
        // ODA spec §5.13.2 — block i occupies positions i + j * block_count.
        let block_count = 3;
        let config = RsConfig::System;
        let blocks: Vec<Vec<u8>> = (0..block_count)
            .map(|b| {
                (0..config.data_len())
                    .map(|i| ((i * 7 + b * 41) % 256) as u8)
                    .collect()
            })
            .collect();
        let words: Vec<Vec<u8>> = blocks.iter().map(|d| rs_encode(d, config)).collect();
        let mut src = vec![0u8; block_count * RS_N];
        for i in 0..block_count {
            for j in 0..RS_N {
                src[i + j * block_count] = words[i][j];
            }
        }
        src[1 + 10 * block_count] ^= 0xff;
        let out = decode_interleaved(&src, block_count, config).unwrap();
        let expected: Vec<u8> = blocks.concat();
        assert_eq!(out, expected);
    }

    #[test]
    fn rejects_oversized_input() {
        assert_eq_input_too_long();
    }

    fn assert_eq_input_too_long() {
        assert_eq!(
            rs_decode(&vec![0u8; 256], RsConfig::System),
            Err(RsError::InputTooLong(256))
        );
    }
}
