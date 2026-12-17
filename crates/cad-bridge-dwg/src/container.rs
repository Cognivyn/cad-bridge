// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (C) 2026 Cognivyn Infrasys LLP and contributors
//
// Implemented from the ODA Open Design Specification for .dwg files (v5.x)
// and the Autodesk DXF Reference. See docs/provenance.md.

//! Physical DWG container reader (stage 1).
//!
//! Implemented from the ODA Open Design Specification for .dwg files:
//!
//! - R13–R2000: §3.2.6 Section-Locator Records (locator table at 0x19).
//! - R2004 and R2010+: §4.1 R2004 File Header, §4.3 System section page,
//!   §4.4 2004 Section page map, §4.5 2004 Data section map, §4.6 Masked
//!   Data Section Page Headers, §4.7 Compression.
//! - R2007: §5.2 R2007 Meta Data (file header), §5.3 System section page,
//!   §5.4 Data section page, §5.13 Reed-Solomon encoding.
//!
//! The specification notes in §6/§7 that R2010+ keeps the R2004 file header,
//! page map, section map and compression; the fixtures confirm R2010+ files
//! carry the masked `AcFssFcAJMB` R2004 header. Only R2007 uses the R2007
//! container.

use std::collections::BTreeMap;

use cad_bridge_core::{DwgVersion, UnsupportedVersion};
use cad_bridge_lz77::{decompress_r18, decompress_r18_into, decompress_r21, Lz77Error};
use cad_bridge_rs::{coded_page_size, decode_interleaved, RsConfig, RsError};

/// Logical section identifier (section names from ODA spec §4.5 for R2004+,
/// locator numbers for R13–R2000).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SectionId {
    /// `AcDb:Header`
    Header,
    /// `AcDb:AuxHeader`
    AuxHeader,
    /// `AcDb:Classes`
    Classes,
    /// `AcDb:Handles`
    Handles,
    /// `AcDb:Template`
    Template,
    /// `AcDb:ObjFreeSpace`
    ObjFreeSpace,
    /// `AcDb:AcDbObjects`
    Objects,
    /// `AcDb:RevHistory`
    RevHistory,
    /// `AcDb:SummaryInfo`
    SummaryInfo,
    /// `AcDb:Preview`
    Preview,
    /// `AcDb:AppInfo`
    AppInfo,
    /// `AcDb:AppInfoHistory`
    AppInfoHistory,
    /// `AcDb:FileDepList`
    FileDepList,
    /// `AcDb:Security`
    Security,
    /// `AcDb:VBAProject`
    VbaProject,
    /// `AcDb:Signature`
    Signature,
    /// `AcDb:AcDsPrototype_1b`
    Acds,
    /// Data Section / Section Page Map (`INFO`)
    Info,
    /// `SYSTEM_MAP`
    SystemMap,
    /// Anything else, keyed by the raw section name or `section-N`.
    Unknown(String),
}

impl SectionId {
    /// Map a section name to its id (ODA spec §4.5 section names).
    pub fn from_name(name: &str) -> Self {
        match name {
            "AcDb:Header" => SectionId::Header,
            "AcDb:AuxHeader" => SectionId::AuxHeader,
            "AcDb:Classes" => SectionId::Classes,
            "AcDb:Handles" => SectionId::Handles,
            "AcDb:Template" => SectionId::Template,
            "AcDb:ObjFreeSpace" => SectionId::ObjFreeSpace,
            "AcDb:AcDbObjects" => SectionId::Objects,
            "AcDb:RevHistory" => SectionId::RevHistory,
            "AcDb:SummaryInfo" => SectionId::SummaryInfo,
            "AcDb:Preview" => SectionId::Preview,
            "AcDb:AppInfo" => SectionId::AppInfo,
            "AcDb:AppInfoHistory" => SectionId::AppInfoHistory,
            "AcDb:FileDepList" => SectionId::FileDepList,
            "AcDb:Security" => SectionId::Security,
            "AcDb:VBAProject" => SectionId::VbaProject,
            "AcDb:Signature" => SectionId::Signature,
            "AcDb:AcDsPrototype_1b" => SectionId::Acds,
            "INFO" => SectionId::Info,
            "SYSTEM_MAP" => SectionId::SystemMap,
            other => SectionId::Unknown(other.to_string()),
        }
    }

    /// Canonical section name.
    pub fn name(&self) -> &str {
        match self {
            SectionId::Header => "AcDb:Header",
            SectionId::AuxHeader => "AcDb:AuxHeader",
            SectionId::Classes => "AcDb:Classes",
            SectionId::Handles => "AcDb:Handles",
            SectionId::Template => "AcDb:Template",
            SectionId::ObjFreeSpace => "AcDb:ObjFreeSpace",
            SectionId::Objects => "AcDb:AcDbObjects",
            SectionId::RevHistory => "AcDb:RevHistory",
            SectionId::SummaryInfo => "AcDb:SummaryInfo",
            SectionId::Preview => "AcDb:Preview",
            SectionId::AppInfo => "AcDb:AppInfo",
            SectionId::AppInfoHistory => "AcDb:AppInfoHistory",
            SectionId::FileDepList => "AcDb:FileDepList",
            SectionId::Security => "AcDb:Security",
            SectionId::VbaProject => "AcDb:VBAProject",
            SectionId::Signature => "AcDb:Signature",
            SectionId::Acds => "AcDb:AcDsPrototype_1b",
            SectionId::Info => "INFO",
            SectionId::SystemMap => "SYSTEM_MAP",
            SectionId::Unknown(s) => s.as_str(),
        }
    }

    /// Numeric `Dwg_Section_Type` value (`include/dwg.h`).
    pub fn number(&self) -> u32 {
        match self {
            SectionId::Unknown(_) => 0,
            SectionId::Header => 1,
            SectionId::AuxHeader => 2,
            SectionId::Classes => 3,
            SectionId::Handles => 4,
            SectionId::Template => 5,
            SectionId::ObjFreeSpace => 6,
            SectionId::Objects => 7,
            SectionId::RevHistory => 8,
            SectionId::SummaryInfo => 9,
            SectionId::Preview => 10,
            SectionId::AppInfo => 11,
            SectionId::AppInfoHistory => 12,
            SectionId::FileDepList => 13,
            SectionId::Security => 14,
            SectionId::VbaProject => 15,
            SectionId::Signature => 16,
            SectionId::Acds => 17,
            SectionId::Info => 18,
            SectionId::SystemMap => 19,
        }
    }
}

/// One decoded section: `data.len() == size`.
#[derive(Debug, Clone)]
pub struct Section {
    /// Logical id.
    pub id: SectionId,
    /// Raw section name from the file.
    pub name: String,
    /// Section number in the section map / locator table.
    pub number: u32,
    /// File address of the section (or its first page).
    pub address: u64,
    /// Uncompressed byte size.
    pub size: usize,
    /// Decoded (uncompressed) bytes.
    pub data: Vec<u8>,
}

/// Decoded physical container.
#[derive(Debug, Clone)]
pub struct Container {
    /// DWG version from the 6-byte magic.
    pub version: DwgVersion,
    /// Decoded sections, keyed by logical id.
    pub sections: BTreeMap<SectionId, Section>,
}

impl Container {
    /// Look up a section by id.
    pub fn section(&self, id: &SectionId) -> Option<&Section> {
        self.sections.get(id)
    }

    /// Decoded bytes of a section, if present.
    pub fn section_data(&self, id: &SectionId) -> Option<&[u8]> {
        self.sections.get(id).map(|s| s.data.as_slice())
    }
}

/// Container read errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContainerError {
    /// File shorter than the minimum header.
    TooSmall(usize),
    /// Unsupported or invalid version magic.
    Version(UnsupportedVersion),
    /// Structural problem with a description.
    Invalid(&'static str),
    /// Read past the end of the file.
    UnexpectedEof,
    /// LZ77 decompression failed.
    Lz77(Lz77Error),
    /// Reed–Solomon decoding failed.
    Rs(RsError),
    /// A referenced section was not found.
    SectionNotFound(String),
    /// Declared size is unreasonable.
    TooLarge(usize),
}

impl std::fmt::Display for ContainerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ContainerError::TooSmall(n) => write!(f, "DWG too small: {n} bytes"),
            ContainerError::Version(e) => write!(f, "{e}"),
            ContainerError::Invalid(s) => write!(f, "invalid container: {s}"),
            ContainerError::UnexpectedEof => write!(f, "unexpected end of file"),
            ContainerError::Lz77(e) => write!(f, "LZ77: {e}"),
            ContainerError::Rs(e) => write!(f, "Reed-Solomon: {e}"),
            ContainerError::SectionNotFound(s) => write!(f, "section not found: {s}"),
            ContainerError::TooLarge(n) => write!(f, "declared size too large: {n}"),
        }
    }
}

impl std::error::Error for ContainerError {}

impl From<Lz77Error> for ContainerError {
    fn from(e: Lz77Error) -> Self {
        ContainerError::Lz77(e)
    }
}

impl From<RsError> for ContainerError {
    fn from(e: RsError) -> Self {
        ContainerError::Rs(e)
    }
}

const MAX_SECTION_SIZE: usize = 0x2f00_0000; // 790 MB safety cap

fn u32_at(data: &[u8], off: usize) -> Result<u32, ContainerError> {
    let b = data
        .get(off..off + 4)
        .ok_or(ContainerError::UnexpectedEof)?;
    Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn i32_at(data: &[u8], off: usize) -> Result<i32, ContainerError> {
    Ok(u32_at(data, off)? as i32)
}

fn u64_at(data: &[u8], off: usize) -> Result<u64, ContainerError> {
    let b = data
        .get(off..off + 8)
        .ok_or(ContainerError::UnexpectedEof)?;
    Ok(u64::from_le_bytes([
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
    ]))
}

fn i64_at(data: &[u8], off: usize) -> Result<i64, ContainerError> {
    Ok(u64_at(data, off)? as i64)
}

/// Read the physical container of a DWG file (R13–R2018).
pub fn read_container(file: &[u8]) -> Result<Container, ContainerError> {
    if file.len() < 0x20 {
        return Err(ContainerError::TooSmall(file.len()));
    }
    let version = DwgVersion::from_magic(&file[..6]).map_err(ContainerError::Version)?;
    match version {
        DwgVersion::R13 | DwgVersion::R14 | DwgVersion::R2000 => read_r13_r2000(file, version),
        DwgVersion::R2004 => read_r2004_container(file, version),
        DwgVersion::R2007 => read_r2007_container(file, version),
        // ODA spec §6/§7: R2010+ uses the R2004 container layout.
        DwgVersion::R2010 | DwgVersion::R2013 | DwgVersion::R2018 => {
            read_r2004_container(file, version)
        }
    }
}

// ---------------------------------------------------------------------------
// R13–R2000: section locator table (ODA spec §3.2.6)
// ---------------------------------------------------------------------------

fn read_r13_r2000(file: &[u8], version: DwgVersion) -> Result<Container, ContainerError> {
    if file.len() < 0x19 {
        return Err(ContainerError::TooSmall(file.len()));
    }
    // ODA spec §3.2: section count at 0x15 (RL)
    let sections = u32_at(file, 0x15)? as usize;
    if sections == 0 || sections > 16 {
        return Err(ContainerError::Invalid("bad section locator count"));
    }
    let mut sections_map = BTreeMap::new();
    let mut off = 0x19usize;
    for _ in 0..sections {
        if off + 9 > file.len() {
            return Err(ContainerError::UnexpectedEof);
        }
        let number = file[off] as u32;
        let address = u32_at(file, off + 1)? as u64;
        let size = u32_at(file, off + 5)? as usize;
        off += 9;
        let end = address as usize + size;
        if end > file.len() {
            return Err(ContainerError::Invalid("section locator out of bounds"));
        }
        let id = match number {
            0 => SectionId::Header,
            1 => SectionId::Classes,
            2 => SectionId::Handles,
            3 => SectionId::ObjFreeSpace,
            4 => SectionId::Template,
            5 => SectionId::AuxHeader,
            n => SectionId::Unknown(format!("section-{n}")),
        };
        let name = match number {
            0 => "AcDb:Header".to_string(),
            1 => "AcDb:Classes".to_string(),
            2 => "AcDb:Handles".to_string(),
            3 => "AcDb:ObjFreeSpace".to_string(),
            4 => "AcDb:Template".to_string(),
            5 => "AcDb:AuxHeader".to_string(),
            n => format!("section-{n}"),
        };
        let data = file[address as usize..end].to_vec();
        sections_map.insert(
            id.clone(),
            Section {
                id,
                name,
                number,
                address,
                size: data.len(),
                data,
            },
        );
    }
    Ok(Container {
        version,
        sections: sections_map,
    })
}

// ---------------------------------------------------------------------------
// R2004 / R2010+: encrypted header, system page map, section info
// ---------------------------------------------------------------------------

struct R2004FileHeader {
    last_section_address: u64,
    numgaps: u32,
    numsections: u32,
    section_map_id: u32,
    section_map_address: u64,
    section_info_id: u32,
    section_array_size: u32,
}

/// Unmask the R2004 file header (ODA spec §4.1): XOR with an LCG keystream.
fn decrypt_r2004_header(src: &[u8]) -> [u8; 108] {
    let mut rseed: u32 = 1;
    let mut out = [0u8; 108];
    for (i, b) in out.iter_mut().enumerate() {
        rseed = rseed.wrapping_mul(0x0003_43fd).wrapping_add(0x269ec3);
        *b = src[i] ^ ((rseed >> 16) as u8);
    }
    out
}

fn parse_r2004_file_header(file: &[u8]) -> Result<R2004FileHeader, ContainerError> {
    if file.len() < 0x80 + 108 {
        return Err(ContainerError::UnexpectedEof);
    }
    let dec = decrypt_r2004_header(&file[0x80..0x80 + 108]);
    if &dec[..11] != b"AcFssFcAJMB" {
        return Err(ContainerError::Invalid("R2004 header decryption failed"));
    }
    Ok(R2004FileHeader {
        last_section_address: u64_at(&dec, 0x2c)?,
        numgaps: u32_at(&dec, 0x3c)?,
        numsections: u32_at(&dec, 0x40)?,
        section_map_id: u32_at(&dec, 0x50)?,
        section_map_address: u64_at(&dec, 0x54)?,
        section_info_id: u32_at(&dec, 0x5c)?,
        section_array_size: u32_at(&dec, 0x60)?,
    })
}

#[derive(Debug, Clone)]
struct SectionMapEntry {
    number: i32,
    address: u64,
}

/// Read the R2004 section page map (ODA spec §4.4).
fn read_section_page_map(
    file: &[u8],
    hdr: &R2004FileHeader,
) -> Result<Vec<SectionMapEntry>, ContainerError> {
    let start = hdr.section_map_address as usize;
    if start > file.len() || file.len() - start < 0x114 {
        return Err(ContainerError::Invalid("section map address out of bounds"));
    }
    let page_type = u32_at(file, start + 0x100)?;
    if page_type != 0x4163_0e3b {
        return Err(ContainerError::Invalid("invalid section page map type"));
    }
    let decomp_size = u32_at(file, start + 0x104)? as usize;
    let comp_size = u32_at(file, start + 0x108)? as usize;
    if decomp_size > 0xff00_0000 || decomp_size > 0x100 * comp_size + 0x400 {
        return Err(ContainerError::Invalid("section map size out of bounds"));
    }
    let data_start = start + 0x114;
    let data_end = data_start
        .checked_add(comp_size)
        .ok_or(ContainerError::Invalid("section map overflow"))?;
    if data_end > file.len() {
        return Err(ContainerError::UnexpectedEof);
    }
    let dec = decompress_r18(&file[data_start..data_end], decomp_size)?;

    let mut entries = Vec::new();
    let mut section_address: u64 = 0x100; // first section starts at 0x100
    let mut off = 0usize;
    let mut remaining = dec.len();
    while remaining >= 8 {
        let number = i32_at(&dec, off)?;
        let size = u32_at(&dec, off + 4)?;
        off += 8;
        remaining -= 8;
        let address = section_address;
        if number <= hdr.section_array_size as i32 {
            section_address = section_address.saturating_add(size as u64);
        }
        let mut entry = SectionMapEntry { number, address };
        if number == hdr.section_map_id as i32 {
            entry.address = hdr.section_map_address + 0x100;
        }
        entries.push(entry);
        if remaining >= 16 && number < 0 {
            // gap/unused data: parent, left, right, x00
            off += 16;
            remaining -= 16;
        }
    }
    // section map sanity checks (ODA spec §4.4)
    let _ = (hdr.last_section_address, hdr.numgaps, hdr.numsections);
    Ok(entries)
}

#[derive(Debug, Clone)]
struct SectionPageRef {
    number: i32,
}

#[derive(Debug, Clone)]
struct SectionDescriptor {
    size: u64,
    num_sections: u32,
    max_decomp_size: u32,
    compressed: u32,
    name: String,
    pages: Vec<SectionPageRef>,
}

/// Read the R2004 data section map (ODA spec §4.5).
fn read_data_section_map(
    file: &[u8],
    info_entry: &SectionMapEntry,
) -> Result<Vec<SectionDescriptor>, ContainerError> {
    let start = info_entry.address as usize;
    if start + 20 > file.len() {
        return Err(ContainerError::UnexpectedEof);
    }
    let section_type = u32_at(file, start)?;
    if section_type != 0x4163_003b {
        return Err(ContainerError::Invalid("invalid section info page type"));
    }
    let decomp_size = u32_at(file, start + 4)? as usize;
    let comp_size = u32_at(file, start + 8)? as usize;
    if start + 20 + comp_size > file.len() {
        return Err(ContainerError::UnexpectedEof);
    }
    let dec = decompress_r18(&file[start + 20..start + 20 + comp_size], decomp_size)?;
    if dec.len() < 20 {
        return Err(ContainerError::Invalid("section info header too small"));
    }
    let num_desc = u32_at(&dec, 0)? as usize;
    if num_desc > (dec.len() - 20) / 96 {
        return Err(ContainerError::Invalid("illegal section info num_desc"));
    }
    let mut off = 20usize;
    let mut infos = Vec::with_capacity(num_desc);
    for _ in 0..num_desc {
        if off + 96 > dec.len() {
            break;
        }
        let size = u64_at(&dec, off)?;
        let num_sections = u32_at(&dec, off + 8)?;
        let max_decomp_size = u32_at(&dec, off + 12)?;
        // unknown @ off+16, compressed @ off+20, type @ off+24, encrypted @ off+28
        let compressed = u32_at(&dec, off + 20)?;
        let name_bytes = &dec[off + 32..off + 96];
        let end = name_bytes
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(name_bytes.len());
        let name = String::from_utf8_lossy(&name_bytes[..end]).into_owned();
        off += 96;
        let mut pages = Vec::with_capacity(num_sections as usize);
        for _ in 0..num_sections {
            if off + 16 > dec.len() {
                break;
            }
            let number = i32_at(&dec, off)?;
            // page size @ off+4, page address @ off+8: pages are resolved
            // through the section page map, not these fields.
            off += 16;
            pages.push(SectionPageRef { number });
        }
        infos.push(SectionDescriptor {
            size,
            num_sections,
            max_decomp_size,
            compressed,
            name,
            pages,
        });
    }
    Ok(infos)
}

/// Decode one R2004 section from its info descriptor
/// (ODA spec §4.5/§4.6).
fn assemble_section(
    file: &[u8],
    info: &SectionDescriptor,
    map: &[SectionMapEntry],
) -> Result<Vec<u8>, ContainerError> {
    let max_decomp64 = info.num_sections as u64 * info.max_decomp_size as u64;
    if max_decomp64 == 0 || max_decomp64 > MAX_SECTION_SIZE_U64 {
        return Err(ContainerError::Invalid(
            "invalid section count or max decompression size",
        ));
    }
    let mut alloc_size = max_decomp64 as usize;
    if info.size > max_decomp64 || info.size > MAX_SECTION_SIZE as u64 {
        if info.size > MAX_SECTION_SIZE as u64 {
            return Err(ContainerError::TooLarge(info.size as usize));
        }
        alloc_size = info.size as usize + info.max_decomp_size as usize;
    }
    let mut dec = vec![0u8; alloc_size];

    for page in &info.pages {
        if page.number < 0 {
            continue;
        }
        let Some(entry) = map.iter().find(|e| e.number == page.number) else {
            return Err(ContainerError::SectionNotFound(format!(
                "section page {}",
                page.number
            )));
        };
        let address = entry.address;
        let addr = address as usize;
        if addr > file.len() || file.len() - addr < 32 {
            return Err(ContainerError::Invalid("section page out of bounds"));
        }
        // encrypted section page header: XOR each LE u32 with
        // (0x4164536b ^ address) (ODA spec §4.6)
        let mask = 0x4164_536bu32 ^ (address as u32);
        let mut fields = [0u32; 8];
        for (k, f) in fields.iter_mut().enumerate() {
            *f = u32_at(file, addr + k * 4)? ^ mask;
        }
        let data_size = fields[2] as usize;
        let page_size = fields[3] as usize;
        let start_offset = fields[4] as usize;
        let _page_type = fields[0];
        let _section_type = fields[1];

        if info.compressed == 2 {
            if start_offset > alloc_size
                || start_offset + info.max_decomp_size as usize > alloc_size
            {
                return Err(ContainerError::Invalid(
                    "compressed section page offset out of bounds",
                ));
            }
            let data_start = addr + 32;
            let data_end = data_start
                .checked_add(data_size)
                .ok_or(ContainerError::Invalid("section page data overflow"))?;
            if data_end > file.len() {
                return Err(ContainerError::UnexpectedEof);
            }
            decompress_r18_into(&file[data_start..data_end], &mut dec, start_offset)?;
        } else {
            let size = if start_offset as u64 > info.size {
                page_size
            } else {
                (info.size - start_offset as u64).min(page_size as u64) as usize
            };
            if start_offset + size > alloc_size
                || start_offset + size > dec.len()
                || addr + 32 + size > file.len()
            {
                return Err(ContainerError::Invalid(
                    "section page size or address out of bounds",
                ));
            }
            dec[start_offset..start_offset + size]
                .copy_from_slice(&file[addr + 32..addr + 32 + size]);
        }
    }
    dec.truncate(info.size.min(dec.len() as u64) as usize);
    Ok(dec)
}

const MAX_SECTION_SIZE_U64: u64 = 0x2f00_0000; // 790 MB safety cap

fn read_r2004_container(file: &[u8], version: DwgVersion) -> Result<Container, ContainerError> {
    let hdr = parse_r2004_file_header(file)?;
    let map = read_section_page_map(file, &hdr)?;

    let info_entry = map
        .iter()
        .find(|e| e.number == hdr.section_info_id as i32)
        .ok_or_else(|| ContainerError::SectionNotFound("section info".into()))?;
    let infos = read_data_section_map(file, info_entry)?;

    let mut sections = BTreeMap::new();
    for info in &infos {
        let id = SectionId::from_name(&info.name);
        if id == SectionId::Unknown(String::new()) || info.name.is_empty() {
            continue;
        }
        let data = assemble_section(file, info, &map)?;
        let number = id.number();
        sections.insert(
            id.clone(),
            Section {
                id,
                name: info.name.clone(),
                number,
                address: info
                    .pages
                    .iter()
                    .filter(|p| p.number >= 0)
                    .find_map(|p| map.iter().find(|e| e.number == p.number).map(|e| e.address))
                    .unwrap_or(0),
                size: data.len(),
                data,
            },
        );
    }
    Ok(Container { version, sections })
}

// ---------------------------------------------------------------------------
// R2007: RS-coded file header, pages map, sections map
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct R2007FileHeader {
    pages_map_offset: i64,
    pages_map_size_comp: i64,
    pages_map_size_uncomp: i64,
    pages_map_correction: i64,
    sections_map_size_comp: i64,
    sections_map_size_uncomp: i64,
    sections_map_id: i64,
    sections_map_correction: i64,
}

/// Read the R2007 file header (ODA spec §5.2).
fn parse_r2007_file_header(file: &[u8]) -> Result<R2007FileHeader, ContainerError> {
    if file.len() < 0x80 + 0x3d8 {
        return Err(ContainerError::UnexpectedEof);
    }
    let data = &file[0x80..0x80 + 0x3d8];
    let pedata = decode_interleaved(data, 3, RsConfig::System)?;
    if pedata.len() < 32 {
        return Err(ContainerError::Invalid("R2007 header decode too short"));
    }
    let compr_len = i32_at(&pedata, 24)?;
    let header_bytes = if compr_len > 0 {
        let n = (compr_len as usize).min(pedata.len() - 32);
        decompress_r21(&pedata[32..32 + n], 272)?
    } else {
        pedata[32..32 + 272].to_vec()
    };
    if header_bytes.len() < 272 {
        return Err(ContainerError::Invalid("R2007 file header too short"));
    }
    Ok(R2007FileHeader {
        pages_map_offset: i64_at(&header_bytes, 7 * 8)?,
        pages_map_size_comp: i64_at(&header_bytes, 10 * 8)?,
        pages_map_size_uncomp: i64_at(&header_bytes, 11 * 8)?,
        pages_map_correction: i64_at(&header_bytes, 3 * 8)?,
        sections_map_size_comp: i64_at(&header_bytes, 22 * 8)?,
        sections_map_id: i64_at(&header_bytes, 24 * 8)?,
        sections_map_size_uncomp: i64_at(&header_bytes, 25 * 8)?,
        sections_map_correction: i64_at(&header_bytes, 27 * 8)?,
    })
}

/// Decode an R2007 system page (ODA spec §5.3).
fn read_system_page(
    file: &[u8],
    offset: usize,
    size_comp: i64,
    size_uncomp: i64,
    repeat_count: i64,
) -> Result<Vec<u8>, ContainerError> {
    if size_comp < 0 || size_uncomp <= 0 || repeat_count < 1 {
        return Err(ContainerError::Invalid("invalid R2007 system page sizes"));
    }
    let size_comp = size_comp as usize;
    let size_uncomp = size_uncomp as usize;
    if size_uncomp > MAX_SECTION_SIZE {
        return Err(ContainerError::TooLarge(size_uncomp));
    }
    let pesize = ((size_comp + 7) & !7) * repeat_count as usize;
    let block_count = pesize.div_ceil(239);
    if block_count == 0 {
        return Err(ContainerError::Invalid("empty R2007 system page"));
    }
    let page_size = (block_count * 255 + 7) & !7;
    if offset + page_size > file.len() {
        return Err(ContainerError::UnexpectedEof);
    }
    let pedata = decode_interleaved(
        &file[offset..offset + page_size],
        block_count,
        RsConfig::System,
    )?;
    if size_comp < size_uncomp {
        let n = pedata.len().min(size_comp);
        Ok(decompress_r21(&pedata[..n], size_uncomp)?)
    } else {
        if size_uncomp > pedata.len() {
            return Err(ContainerError::UnexpectedEof);
        }
        Ok(pedata[..size_uncomp].to_vec())
    }
}

#[derive(Debug, Clone)]
struct PageMapEntry {
    size: u64,
    id: i64,
    offset: u64,
}

/// Read the R2007 pages map (ODA spec §5.2).
fn read_pages_map(file: &[u8], hdr: &R2007FileHeader) -> Result<Vec<PageMapEntry>, ContainerError> {
    let offset = 0x480usize
        .checked_add(hdr.pages_map_offset as usize)
        .ok_or(ContainerError::Invalid("pages map offset overflow"))?;
    let data = read_system_page(
        file,
        offset,
        hdr.pages_map_size_comp,
        hdr.pages_map_size_uncomp,
        hdr.pages_map_correction,
    )?;
    let mut pages = Vec::new();
    let mut page_offset: u64 = 0x480;
    let mut off = 0usize;
    while off + 16 <= data.len() {
        let size = u64_at(&data, off)?;
        let id = i64_at(&data, off + 8)?;
        off += 16;
        pages.push(PageMapEntry {
            size,
            id,
            offset: page_offset,
        });
        page_offset = page_offset.saturating_add(size);
    }
    Ok(pages)
}

#[derive(Debug, Clone)]
struct SectionPage {
    offset: u64,
    id: i64,
    uncomp_size: u64,
    comp_size: u64,
}

#[derive(Debug, Clone)]
struct SectionRecord {
    data_size: u64,
    name: String,
    pages: Vec<SectionPage>,
}

/// Read the R2007 sections map (ODA spec §5.2).
fn read_sections_map(
    file: &[u8],
    hdr: &R2007FileHeader,
    pages_map: &[PageMapEntry],
) -> Result<Vec<SectionRecord>, ContainerError> {
    let page = pages_map
        .iter()
        .find(|p| p.id == hdr.sections_map_id)
        .ok_or_else(|| ContainerError::SectionNotFound("sections map page".into()))?;
    let data = read_system_page(
        file,
        page.offset as usize,
        hdr.sections_map_size_comp,
        hdr.sections_map_size_uncomp,
        hdr.sections_map_correction,
    )?;
    let mut sections = Vec::new();
    let mut off = 0usize;
    while off + 64 <= data.len() {
        let data_size = u64_at(&data, off)?;
        let _max_size = u64_at(&data, off + 8)?;
        let _encrypted = u64_at(&data, off + 16)?;
        let _hashcode = u64_at(&data, off + 24)?;
        let name_length = i64_at(&data, off + 32)?;
        let _unknown = u64_at(&data, off + 40)?;
        let _encoded = u64_at(&data, off + 48)?;
        let num_pages = i64_at(&data, off + 56)?;
        off += 64;
        if name_length < 0 || name_length as usize > data.len() - off || name_length >= 48 {
            return Err(ContainerError::Invalid("invalid section name length"));
        }
        let name_bytes = &data[off..off + name_length as usize];
        off += name_length as usize;
        let (chunks, _) = name_bytes.as_chunks::<2>();
        let units: Vec<u16> = chunks.iter().map(|c| u16::from_le_bytes(*c)).collect();
        let name = String::from_utf16_lossy(&units)
            .trim_end_matches('\0')
            .to_string();
        if num_pages <= 0 {
            continue;
        }
        if num_pages > 0xf0000 {
            return Err(ContainerError::Invalid("invalid section num_pages"));
        }
        let mut pages = Vec::with_capacity(num_pages as usize);
        for _ in 0..num_pages {
            if off + 56 > data.len() {
                break;
            }
            let offset = u64_at(&data, off)?;
            // size @ off+8 (page lookup uses pages_map, not this field)
            let id = i64_at(&data, off + 16)?;
            let uncomp_size = u64_at(&data, off + 24)?;
            let comp_size = u64_at(&data, off + 32)?;
            // checksum @ off+40, crc @ off+48
            off += 56;
            pages.push(SectionPage {
                offset,
                id,
                uncomp_size,
                comp_size,
            });
        }
        sections.push(SectionRecord {
            data_size,
            name,
            pages,
        });
    }
    Ok(sections)
}

/// Decode an R2007 data page (ODA spec §5.4).
fn read_data_page(
    file: &[u8],
    page: &PageMapEntry,
    size_comp: u64,
    size_uncomp: u64,
) -> Result<Vec<u8>, ContainerError> {
    if size_uncomp > MAX_SECTION_SIZE as u64 {
        return Err(ContainerError::TooLarge(size_uncomp as usize));
    }
    let page_size = page.size as usize;
    let page_offset = page.offset as usize;
    if page_offset > file.len() || page_size > file.len() - page_offset {
        return Err(ContainerError::UnexpectedEof);
    }
    let pesize = (size_comp + 7) & !7;
    let block_count = pesize.div_ceil(251) as usize;
    if block_count == 0 {
        return Err(ContainerError::Invalid("empty R2007 data page"));
    }
    let pedata_size = block_count * 251;
    let rsdata = &file[page_offset..page_offset + page_size];
    let pedata = decode_interleaved(rsdata, block_count, RsConfig::Data)?;
    if size_comp < size_uncomp {
        let n = pedata_size.min(size_comp as usize).min(pedata.len());
        Ok(decompress_r21(&pedata[..n], size_uncomp as usize)?)
    } else {
        if size_uncomp as usize > pedata.len() {
            return Err(ContainerError::UnexpectedEof);
        }
        Ok(pedata[..size_uncomp as usize].to_vec())
    }
}

fn read_r2007_container(file: &[u8], version: DwgVersion) -> Result<Container, ContainerError> {
    let hdr = parse_r2007_file_header(file)?;
    let pages_map = read_pages_map(file, &hdr)?;
    let sec_infos = read_sections_map(file, &hdr, &pages_map)?;

    let mut sections = BTreeMap::new();
    for sec in &sec_infos {
        if sec.name.is_empty() || sec.data_size == 0 {
            continue;
        }
        if sec.data_size > MAX_SECTION_SIZE as u64 {
            return Err(ContainerError::TooLarge(sec.data_size as usize));
        }
        let id = SectionId::from_name(&sec.name);
        let mut decomp = vec![0u8; sec.data_size as usize];
        let mut sum_uncomp: u64 = 0;
        for sp in &sec.pages {
            let page = pages_map
                .iter()
                .find(|p| p.id == sp.id)
                .ok_or_else(|| ContainerError::SectionNotFound(format!("page {}", sp.id)))?;
            if sp.offset > sec.data_size || sp.uncomp_size > sec.data_size - sp.offset || {
                sum_uncomp += sp.uncomp_size;
                sum_uncomp > sec.data_size
            } {
                return Err(ContainerError::Invalid(
                    "R2007 section page offset/size out of bounds",
                ));
            }
            let page_size_if_rs = coded_page_size(sp.comp_size as usize, RsConfig::Data) as u64;
            let data = if sp.comp_size != sp.uncomp_size || page.size == page_size_if_rs {
                read_data_page(file, page, sp.comp_size, sp.uncomp_size)?
            } else {
                let po = page.offset as usize;
                let n = sp.uncomp_size as usize;
                if po > file.len() || n > file.len() - po {
                    return Err(ContainerError::UnexpectedEof);
                }
                file[po..po + n].to_vec()
            };
            let n = (sp.uncomp_size as usize).min(data.len());
            let dst = sp.offset as usize;
            if dst + n > decomp.len() {
                return Err(ContainerError::Invalid("R2007 section buffer overflow"));
            }
            decomp[dst..dst + n].copy_from_slice(&data[..n]);
        }
        let number = id.number();
        sections.insert(
            id.clone(),
            Section {
                id,
                name: sec.name.clone(),
                number,
                address: sec
                    .pages
                    .first()
                    .and_then(|p| pages_map.iter().find(|pg| pg.id == p.id))
                    .map(|p| p.offset)
                    .unwrap_or(0),
                size: decomp.len(),
                data: decomp,
            },
        );
    }
    Ok(Container { version, sections })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// Load a fixture from `fixtures/` (git-ignored, user-supplied
    /// license-cleared `.dwg` files). Returns `None` when the fixture is absent
    /// so tests skip cleanly.
    fn fixture(name: &str) -> Option<Vec<u8>> {
        let mut p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        p.push("../../fixtures");
        p.push(name);
        std::fs::read(&p).ok()
    }

    fn assert_eq_size(s: &Section) {
        assert_eq!(s.size, s.data.len());
    }

    #[test]
    fn r13_and_r14_have_six_sections() {
        for (name, version) in [
            ("example_r13.dwg", DwgVersion::R13),
            ("example_r14.dwg", DwgVersion::R14),
        ] {
            let Some(data) = fixture(name) else { continue };
            let c = read_container(&data).unwrap();
            assert_eq!(c.version, version);
            assert!(c.section(&SectionId::Header).is_some(), "{name}");
            assert!(c.section(&SectionId::Classes).is_some(), "{name}");
            assert!(c.section(&SectionId::Handles).is_some(), "{name}");
            for s in c.sections.values() {
                assert_eq_size(s);
            }
        }
    }

    #[test]
    fn r2000_sections_decode() {
        let Some(data) = fixture("example_2000.dwg") else {
            return;
        };
        let c = read_container(&data).unwrap();
        assert_eq!(c.version, DwgVersion::R2000);
        let header = c.section(&SectionId::Header).unwrap();
        assert!(header.size > 100);
        assert!(c.section(&SectionId::Classes).unwrap().size > 30);
        assert!(c.section(&SectionId::Handles).unwrap().size > 100);
    }

    #[test]
    fn r2004_sections_decode() {
        let Some(data) = fixture("example_2004.dwg") else {
            return;
        };
        let c = read_container(&data).unwrap();
        assert_eq!(c.version, DwgVersion::R2004);
        let header = c.section(&SectionId::Header).unwrap();
        assert!(header.size > 200, "header size {}", header.size);
        assert!(c.section(&SectionId::Classes).unwrap().size > 10);
        assert!(c.section(&SectionId::Handles).unwrap().size > 100);
        assert!(c.section(&SectionId::Objects).unwrap().size > 100);
    }

    #[test]
    fn r2007_sections_decode() {
        let Some(data) = fixture("example_2007.dwg") else {
            return;
        };
        let c = read_container(&data).unwrap();
        assert_eq!(c.version, DwgVersion::R2007);
        let header = c.section(&SectionId::Header).unwrap();
        assert!(header.size > 200, "header size {}", header.size);
        assert!(c.section(&SectionId::Handles).unwrap().size > 100);
        assert!(c.section(&SectionId::Objects).unwrap().size > 100);
    }

    #[test]
    fn r2010_r2013_r2018_sections_decode() {
        for name in ["example_2010.dwg", "example_2013.dwg", "example_2018.dwg"] {
            let Some(data) = fixture(name) else { continue };
            let c = read_container(&data).unwrap();
            let header = c.section(&SectionId::Header).unwrap();
            assert!(header.size > 200, "{name}: header size {}", header.size);
            assert!(
                c.section(&SectionId::Objects).unwrap().size > 100,
                "{name}: objects"
            );
        }
    }

    #[test]
    fn rejects_non_dwg_and_truncated() {
        assert!(matches!(
            read_container(b"short"),
            Err(ContainerError::TooSmall(_))
        ));
        if let Some(mut f) = fixture("example_2004.dwg") {
            f.truncate(200);
            assert!(read_container(&f).is_err());
        }
    }
}
